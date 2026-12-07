//! Development only: serve the NANO core over HTTP on 127.0.0.1 so the user
//! interface can be developed and tested in a normal browser
//! (`npm run dev:browser`). The desktop application never uses this; it calls
//! the core directly through Tauri.
//!
//!     cargo run -p nano-core --example dev_bridge -- <data-dir>

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;

use nano_core::keystore::FileStore;
use nano_core::sync::supabase_factory;
use nano_core::Api;
use serde_json::{json, Value};

fn handle(api: &Api, mut stream: TcpStream) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut len = 0usize;
    loop {
        let mut h = String::new();
        reader.read_line(&mut h)?;
        if h == "\r\n" || h.is_empty() {
            break;
        }
        if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
            len = v.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body)?;
    let (status, out) = if line.starts_with("POST /rpc") {
        let req: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        let token = req["token"].as_str();
        let method = req["method"].as_str().unwrap_or_default();
        match api.call(token, method, req["params"].clone()) {
            Ok(v) => ("200 OK", json!({ "ok": v })),
            Err(e) => ("200 OK", json!({ "err": e })),
        }
    } else {
        ("404 Not Found", json!({}))
    };
    let body = out.to_string();
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
}

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "./nano-dev-data".into()));
    std::fs::create_dir_all(&dir).unwrap();
    let secrets = Arc::new(FileStore { dir: dir.join("secrets") });
    let api = Arc::new(Api::open(&dir, secrets, supabase_factory()).expect("open database"));
    let bg = api.clone();
    std::thread::spawn(move || nano_core::worker::run(move || Some(bg.clone()), |_, _| {}));
    let listener = TcpListener::bind("127.0.0.1:1421").unwrap();
    eprintln!("NANO dev bridge on http://127.0.0.1:1421 (data: {})", dir.display());
    for stream in listener.incoming().flatten() {
        if let Err(e) = handle(&api, stream) {
            eprintln!("bridge error: {e}");
        }
    }
}
