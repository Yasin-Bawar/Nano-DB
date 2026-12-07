//! Supabase Realtime listener.
//!
//! After every upload the online database broadcasts a small message (no
//! data, just "something changed") on the shop's channel. Each computer keeps
//! a websocket open to that channel while it is online and synchronizes as
//! soon as a message arrives, so changes from other computers show up within
//! seconds. Without a connection nothing breaks: the regular synchronization
//! every minute still runs, and the computer keeps working offline.
//!
//! Protocol: Phoenix channels (`vsn=1.0.0`, JSON frames) as spoken by
//! Supabase Realtime: join `realtime:<topic>`, heartbeat every 25 seconds.

use std::io::ErrorKind;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tungstenite::client::IntoClientRequest;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

use crate::sync::Endpoint;

const HEARTBEAT: Duration = Duration::from_secs(25);
/// No frame (not even a heartbeat reply) for this long: the connection is dead.
const SILENCE: Duration = Duration::from_secs(70);
const READ_TICK: Duration = Duration::from_millis(500);

/// What the listener connects to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub websocket_url: String,
    pub api_key: String,
    /// Channel name without the `realtime:` prefix.
    pub channel: String,
}

impl Target {
    /// The shop channel `nano-<topic>` of a Supabase project. `None` for
    /// endpoints that are not a project URL (a path after the host).
    pub fn for_shop(ep: &Endpoint, topic: &str) -> Option<Target> {
        let (scheme, rest) = if let Some(r) = ep.url.strip_prefix("https://") {
            ("wss", r)
        } else if let Some(r) = ep.url.strip_prefix("http://") {
            ("ws", r)
        } else {
            return None;
        };
        let host = rest.trim_end_matches('/');
        if host.is_empty() || host.contains('/') || topic.is_empty() {
            return None;
        }
        Some(Target {
            websocket_url: format!("{scheme}://{host}/realtime/v1/websocket?apikey={}&vsn=1.0.0", urlencode(&ep.api_key)),
            api_key: ep.api_key.clone(),
            channel: format!("nano-{topic}"),
        })
    }
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// A background listener. Dropping it closes the connection.
pub struct Listener {
    target: Target,
    stop: Arc<AtomicBool>,
    connected: Arc<AtomicBool>,
}

impl Listener {
    /// Start listening. `on_change` runs (on the listener thread) for every
    /// broadcast and after each (re)connection, when changes may have been
    /// missed.
    pub fn start(target: Target, on_change: impl Fn() + Send + 'static) -> Listener {
        let stop = Arc::new(AtomicBool::new(false));
        let connected = Arc::new(AtomicBool::new(false));
        let (t, s, c) = (target.clone(), stop.clone(), connected.clone());
        let _ = std::thread::Builder::new().name("nano-realtime".into()).spawn(move || {
            let mut backoff = Duration::from_secs(2);
            while !s.load(Ordering::SeqCst) {
                let started = Instant::now();
                match session(&t, &s, &c, &on_change) {
                    Ok(()) => {}
                    Err(e) => log::info!("realtime: {e}"),
                }
                c.store(false, Ordering::SeqCst);
                if started.elapsed() > Duration::from_secs(120) {
                    backoff = Duration::from_secs(2);
                }
                // Sleep in small steps so a stop request is noticed quickly.
                let until = Instant::now() + backoff;
                while Instant::now() < until && !s.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(200));
                }
                backoff = (backoff * 2).min(Duration::from_secs(60));
            }
        });
        Listener { target, stop, connected }
    }

    pub fn target(&self) -> &Target {
        &self.target
    }

    /// Joined the channel and receiving.
    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::SeqCst)
    }

    /// Shared flag that follows the connection state.
    pub fn connected_flag(&self) -> Arc<AtomicBool> {
        self.connected.clone()
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

fn connect(t: &Target) -> Result<Socket, String> {
    let request = t.websocket_url.as_str().into_client_request().map_err(|e| e.to_string())?;
    let uri = request.uri().clone();
    let host = uri.host().ok_or("no host")?.to_string();
    let port = uri.port_u16().unwrap_or(if uri.scheme_str() == Some("wss") { 443 } else { 80 });
    let addr = (host.as_str(), port).to_socket_addrs().map_err(|e| e.to_string())?.next().ok_or("no address")?;
    let tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(10)).map_err(|e| e.to_string())?;
    tcp.set_read_timeout(Some(Duration::from_secs(15))).map_err(|e| e.to_string())?;
    tcp.set_write_timeout(Some(Duration::from_secs(15))).map_err(|e| e.to_string())?;
    let (ws, _) = tungstenite::client_tls(request, tcp).map_err(|e| e.to_string())?;
    // From now on reads return regularly so heartbeats and stop requests
    // are handled.
    match ws.get_ref() {
        MaybeTlsStream::Plain(s) => s.set_read_timeout(Some(READ_TICK)),
        MaybeTlsStream::Rustls(s) => s.get_ref().set_read_timeout(Some(READ_TICK)),
        _ => Ok(()),
    }
    .map_err(|e| e.to_string())?;
    Ok(ws)
}

fn send(ws: &mut Socket, v: Value) -> Result<(), String> {
    ws.send(Message::text(v.to_string())).map_err(|e| e.to_string())
}

fn session(t: &Target, stop: &AtomicBool, connected: &AtomicBool, on_change: &dyn Fn()) -> Result<(), String> {
    let mut ws = connect(t)?;
    let topic = format!("realtime:{}", t.channel);
    let mut payload = json!({ "config": {
        "broadcast": { "self": false, "ack": false },
        "presence": { "key": "" },
        "postgres_changes": [],
        "private": false
    }});
    // Legacy anon keys are JWTs and are also passed as the access token.
    if t.api_key.starts_with("eyJ") {
        payload["access_token"] = json!(t.api_key);
    }
    send(&mut ws, json!({ "topic": topic, "event": "phx_join", "payload": payload, "ref": "1", "join_ref": "1" }))?;
    let mut next_ref = 2u64;
    let mut last_heartbeat = Instant::now();
    let mut last_frame = Instant::now();
    loop {
        if stop.load(Ordering::SeqCst) {
            let _ = ws.close(None);
            return Ok(());
        }
        if last_heartbeat.elapsed() >= HEARTBEAT {
            send(&mut ws, json!({ "topic": "phoenix", "event": "heartbeat", "payload": {}, "ref": next_ref.to_string() }))?;
            next_ref += 1;
            last_heartbeat = Instant::now();
        }
        if last_frame.elapsed() >= SILENCE {
            return Err("no answer from the realtime server".into());
        }
        let msg = match ws.read() {
            Ok(m) => m,
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => continue,
            Err(e) => return Err(e.to_string()),
        };
        last_frame = Instant::now();
        let text = match msg {
            Message::Text(t) => t.to_string(),
            Message::Close(_) => return Err("closed by the server".into()),
            _ => continue,
        };
        let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
        let event = v["event"].as_str().unwrap_or_default();
        let for_us = v["topic"].as_str() == Some(topic.as_str());
        match event {
            "phx_reply" if for_us && v["ref"].as_str() == Some("1") => {
                if v["payload"]["status"].as_str() != Some("ok") {
                    return Err(format!("join refused: {}", v["payload"]));
                }
                connected.store(true, Ordering::SeqCst);
                // Anything sent while we were not listening is picked up now.
                on_change();
            }
            "broadcast" if for_us => on_change(),
            "phx_error" | "phx_close" if for_us => return Err(format!("channel {event}")),
            "system" if for_us && v["payload"]["status"].as_str() == Some("error") => {
                return Err(format!("realtime error: {}", v["payload"]));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn targets() {
        let ep = Endpoint { url: "https://abc.supabase.co".into(), api_key: "sb_publishable_x+y".into() };
        let t = Target::for_shop(&ep, "f00").unwrap();
        assert_eq!(t.websocket_url, "wss://abc.supabase.co/realtime/v1/websocket?apikey=sb_publishable_x%2By&vsn=1.0.0");
        assert_eq!(t.channel, "nano-f00");
        let ep = Endpoint { url: "http://127.0.0.1:5000/api".into(), api_key: "k".into() };
        assert!(Target::for_shop(&ep, "f00").is_none());
    }

    /// A minimal Phoenix server: accepts the join, then broadcasts twice.
    #[test]
    fn joins_and_reports_broadcasts() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (stream, _) = server.accept().unwrap();
            let mut ws = tungstenite::accept(stream).unwrap();
            let join: Value = serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(join["event"], "phx_join");
            assert_eq!(join["topic"], "realtime:nano-t1");
            assert_eq!(join["payload"]["config"]["private"], false);
            let reply = json!({ "topic": "realtime:nano-t1", "event": "phx_reply", "ref": "1", "payload": { "status": "ok", "response": {} } });
            ws.send(Message::text(reply.to_string())).unwrap();
            for _ in 0..2 {
                let b = json!({ "topic": "realtime:nano-t1", "event": "broadcast", "ref": null,
                    "payload": { "type": "broadcast", "event": "changes", "payload": { "at": "now" } } });
                ws.send(Message::text(b.to_string())).unwrap();
            }
            // A broadcast on another channel is ignored.
            let other = json!({ "topic": "realtime:nano-other", "event": "broadcast", "ref": null, "payload": {} });
            ws.send(Message::text(other.to_string())).unwrap();
            std::thread::sleep(Duration::from_secs(3));
        });
        let ep = Endpoint { url: format!("http://127.0.0.1:{port}"), api_key: "k".into() };
        let hits = Arc::new(AtomicUsize::new(0));
        let h = hits.clone();
        let listener = Listener::start(Target::for_shop(&ep, "t1").unwrap(), move || {
            h.fetch_add(1, Ordering::SeqCst);
        });
        let until = Instant::now() + Duration::from_secs(5);
        while hits.load(Ordering::SeqCst) < 3 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        // One after joining, one per broadcast.
        assert_eq!(hits.load(Ordering::SeqCst), 3);
        assert!(listener.is_connected());
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(hits.load(Ordering::SeqCst), 3);
    }
}
