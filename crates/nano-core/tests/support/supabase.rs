//! A throwaway Supabase stand-in for tests: a fresh PostgreSQL database with
//! `supabase/migrations` applied, and a tiny HTTP server that answers
//! `POST /rest/v1/rpc/<function>` the way the Supabase Data API (PostgREST)
//! does: as the `anon` role, with the request headers in `request.headers`,
//! and with `PTxxx` errors turned into HTTP status `xxx`.
//!
//! Needs `NANO_TEST_DATABASE_URL`, a PostgreSQL URL whose user may create
//! databases and is a member of the roles `anon` and `authenticated`.
#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use postgres::{Client, NoTls};
use serde_json::{json, Map, Value};

pub const SIGNUP_CODE: &str = "test-signup-code-1234";

pub struct Supabase {
    /// Project URL, as the app is configured with it.
    pub url: String,
    pub db_url: String,
    admin_url: String,
    db_name: String,
    stop: Arc<AtomicBool>,
}

impl Supabase {
    pub fn start() -> Option<Supabase> {
        let admin_url = std::env::var("NANO_TEST_DATABASE_URL").ok()?;
        let db_name = format!("nano_e2e_{}", uuid::Uuid::new_v4().simple());
        let mut admin = Client::connect(&admin_url, NoTls).expect("connect NANO_TEST_DATABASE_URL");
        admin.batch_execute(&format!("CREATE DATABASE {db_name}")).expect("create test database");
        let db_url = match admin_url.rfind('/') {
            Some(i) if !admin_url[..i].ends_with('/') => format!("{}/{db_name}", &admin_url[..i]),
            _ => format!("{}/{db_name}", admin_url.trim_end_matches('/')),
        };
        let mut db = Client::connect(&db_url, NoTls).unwrap();
        // Stand-in for Supabase Realtime: record what would be broadcast.
        db.batch_execute(
            "CREATE SCHEMA realtime;
             CREATE TABLE realtime.sent (topic text, event text, payload jsonb, private boolean);
             CREATE FUNCTION realtime.send(payload jsonb, event text, topic text, private boolean DEFAULT true) RETURNS void
             LANGUAGE sql AS $$ INSERT INTO realtime.sent VALUES (topic, event, payload, private) $$;",
        )
        .unwrap();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../supabase/migrations");
        let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "sql")).collect();
        files.sort();
        for f in files {
            let sql = std::fs::read_to_string(&f).unwrap();
            db.batch_execute(&sql).unwrap_or_else(|e| panic!("{}: {e:?}", f.display()));
        }
        db.query_one("SELECT nano.set_signup_code($1)", &[&SIGNUP_CODE]).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let (db_url2, stop2) = (db_url.clone(), stop.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stop2.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let db_url = db_url2.clone();
                std::thread::spawn(move || {
                    let _ = serve(stream, &db_url);
                });
            }
        });
        Some(Supabase { url, db_url, admin_url, db_name, stop })
    }

    /// Run SQL as the database owner (what the operator does in the SQL editor).
    pub fn sql(&self, sql: &str) {
        Client::connect(&self.db_url, NoTls).unwrap().batch_execute(sql).unwrap();
    }

    pub fn query_i64(&self, sql: &str) -> i64 {
        Client::connect(&self.db_url, NoTls).unwrap().query_one(sql, &[]).unwrap().get(0)
    }

    pub fn query_text(&self, sql: &str) -> String {
        Client::connect(&self.db_url, NoTls).unwrap().query_one(sql, &[]).unwrap().get(0)
    }

    /// Call a public function over HTTP like the app does; returns (status, body).
    pub fn rpc(&self, function: &str, token: Option<&str>, body: Value) -> (u16, Value) {
        let client = reqwest::blocking::Client::new();
        let mut rb = client.post(format!("{}/rest/v1/rpc/{function}", self.url)).header("apikey", "sb_publishable_test").json(&json!({ "body": body }));
        if let Some(t) = token {
            rb = rb.header("x-nano-device-token", t);
        }
        let res = rb.send().unwrap();
        let status = res.status().as_u16();
        (status, res.json().unwrap_or(Value::Null))
    }
}

impl Drop for Supabase {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.url.trim_start_matches("http://"));
        if let Ok(mut admin) = Client::connect(&self.admin_url, NoTls) {
            let _ = admin.batch_execute(&format!("DROP DATABASE IF EXISTS {} WITH (FORCE)", self.db_name));
        }
    }
}

fn serve(stream: TcpStream, db_url: &str) -> std::io::Result<()> {
    let mut head = [0u8; 32];
    let n = stream.peek(&mut head)?;
    if head[..n].starts_with(b"GET /realtime/") {
        return realtime(stream, db_url);
    }
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let (method, path) = (parts.next().unwrap_or("").to_string(), parts.next().unwrap_or("").to_string());
    let mut headers = Map::new();
    let mut len = 0usize;
    loop {
        let mut h = String::new();
        reader.read_line(&mut h)?;
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            let (k, v) = (k.trim().to_ascii_lowercase(), v.trim().to_string());
            if k == "content-length" {
                len = v.parse().unwrap_or(0);
            }
            headers.insert(k, Value::String(v));
        }
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body)?;
    headers.insert("x-forwarded-for".into(), json!("127.0.0.1"));
    let (status, out) = if method != "POST" { (405, json!({ "message": "method" })) } else { call(db_url, &path, &headers, &body) };
    let out = out.to_string();
    let mut stream = stream;
    write!(
        stream,
        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}",
        out.len()
    )?;
    stream.flush()
}

fn call(db_url: &str, path: &str, headers: &Map<String, Value>, body: &[u8]) -> (u16, Value) {
    let not_found = |f: &str| (404, json!({ "code": "PGRST202", "message": format!("Could not find the function public.{f}") }));
    let Some(function) = path.strip_prefix("/rest/v1/rpc/") else { return (404, json!({ "message": "not found" })) };
    if function.is_empty() || !function.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return not_found(function);
    }
    let arg = serde_json::from_slice::<Value>(body).ok().and_then(|v| v.get("body").cloned()).unwrap_or(json!({}));
    let mut client = Client::connect(db_url, NoTls).unwrap();
    let mut tx = client.transaction().unwrap();
    tx.batch_execute("SET LOCAL ROLE anon").unwrap();
    tx.execute("SELECT set_config('request.headers', $1, true)", &[&Value::Object(headers.clone()).to_string()]).unwrap();
    match tx.query_one(&format!("SELECT public.{function}(body => $1::text::jsonb)::text"), &[&arg.to_string()]) {
        Ok(row) => {
            let text: Option<String> = row.get(0);
            tx.commit().unwrap();
            (200, text.map(|t| serde_json::from_str(&t).unwrap()).unwrap_or(Value::Null))
        }
        Err(e) => {
            let Some(db) = e.as_db_error() else { return (500, json!({ "message": e.to_string() })) };
            let code = db.code().code();
            let status = match code {
                c if c.starts_with("PT") => c[2..].parse().unwrap_or(500),
                "42883" => return not_found(function),
                "42501" => 401,
                "P0001" => 400,
                c if c.starts_with("23") => 409,
                _ => 500,
            };
            (status, json!({ "code": code, "message": db.message(), "details": db.detail(), "hint": db.hint() }))
        }
    }
}

/// Stand-in for Supabase Realtime: a Phoenix channel that forwards what
/// `realtime.send` recorded for the joined topic as broadcasts.
fn realtime(stream: TcpStream, db_url: &str) -> std::io::Result<()> {
    use tungstenite::Message;
    let mut ws = tungstenite::accept(stream).map_err(|e| std::io::Error::other(e.to_string()))?;
    let join: Value = match ws.read() {
        Ok(Message::Text(t)) => serde_json::from_str(t.as_str()).unwrap_or(Value::Null),
        _ => return Ok(()),
    };
    let topic = join["topic"].as_str().unwrap_or_default().to_string();
    let channel = topic.trim_start_matches("realtime:").to_string();
    let reply = json!({ "topic": topic, "event": "phx_reply", "ref": join["ref"], "payload": { "status": "ok", "response": {} } });
    if ws.send(Message::text(reply.to_string())).is_err() {
        return Ok(());
    }
    ws.get_ref().set_read_timeout(Some(std::time::Duration::from_millis(100)))?;
    let mut db = Client::connect(db_url, NoTls).unwrap();
    let count = |db: &mut Client| -> i64 {
        db.query_one("SELECT count(*) FROM realtime.sent WHERE topic = $1 AND NOT private", &[&channel]).map(|r| r.get(0)).unwrap_or(0)
    };
    let mut seen = count(&mut db);
    loop {
        match ws.read() {
            Ok(Message::Close(_)) => return Ok(()),
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(_) => return Ok(()),
        }
        let now = count(&mut db);
        if now > seen {
            seen = now;
            let b = json!({ "topic": topic, "event": "broadcast", "ref": null,
                "payload": { "type": "broadcast", "event": "changes", "payload": {} } });
            if ws.send(Message::text(b.to_string())).is_err() {
                return Ok(());
            }
        }
    }
}
