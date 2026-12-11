//! kaito-core client: reads %APPDATA%\Kaito\core.json, talks the v1 envelope over a loopback WebSocket
//! (no Origin header: the core refuses browsers), retries every 2 s while the core is down.
use serde_json::{json, Value};
use std::{
    net::{SocketAddr, TcpStream},
    path::{Path, PathBuf},
    sync::{atomic::{AtomicBool, AtomicU64, Ordering}, mpsc, Arc},
    time::Duration,
};
use tungstenite::{Error as WsError, Message};

pub const OFFLINE_TEXT: &str = "Kaito core is not running";
const RETRY: Duration = Duration::from_secs(2);
const READ_TIMEOUT: Duration = Duration::from_millis(250);

#[derive(Clone, Debug, PartialEq)]
pub struct CoreInfo { pub port: u16, pub token: String, pub pid: u32 }

#[derive(Clone, Debug, PartialEq)]
pub enum CoreMsg {
    Online(bool),
    Reply { id: String, ok: bool, body: Value },
    Event { name: String, data: Value },
}

/// `%APPDATA%\Kaito\core.json`, the same variable kaito-core reads.
pub fn default_core_json() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default();
    base.join("Kaito").join("core.json")
}

/// None when the core has not written the file, or it is unreadable (treated as offline).
pub fn read_core_json(path: &Path) -> Option<CoreInfo> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    Some(CoreInfo {
        port: u16::try_from(v.get("port")?.as_u64()?).ok().filter(|p| *p != 0)?,
        token: v.get("token")?.as_str().filter(|t| !t.is_empty())?.to_string(),
        pid: u32::try_from(v.get("pid")?.as_u64()?).ok()?,
    })
}

pub fn envelope(kind: &str, id: &str, token: &str, data: &Value) -> String {
    json!({ "v": 1, "type": kind, "id": id, "token": token, "data": data }).to_string()
}

/// A message from the core, or None for anything that is not a v1 reply/event.
pub fn parse_incoming(text: &str) -> Option<CoreMsg> {
    let v: Value = serde_json::from_str(text).ok()?;
    if v.get("v")?.as_i64()? != 1 { return None; }
    match v.get("type")?.as_str()? {
        "reply" => Some(CoreMsg::Reply {
            id: v.get("id").and_then(Value::as_str).unwrap_or_default().to_string(),
            ok: v.get("ok")?.as_bool()?,
            body: if v["ok"] == true { v.get("data").cloned().unwrap_or(Value::Null) } else { v.get("error").cloned().unwrap_or(Value::Null) },
        }),
        "event" => Some(CoreMsg::Event { name: v.get("name")?.as_str()?.to_string(), data: v.get("data").cloned().unwrap_or(Value::Null) }),
        _ => None,
    }
}

pub struct CoreHandle {
    tx: mpsc::Sender<(String, String, Value)>,
    next: AtomicU64,
    pub ai_enabled: Arc<AtomicBool>,
}

impl CoreHandle {
    /// Queue a request; returns its id. Dropped while offline (the island shows the offline text instead).
    pub fn request(&self, kind: &str, data: Value) -> String {
        let id = format!("n{}", self.next.fetch_add(1, Ordering::Relaxed));
        let _ = self.tx.send((id.clone(), kind.to_string(), data));
        id
    }

    /// Keep `ai_enabled` in step with hello/setAi replies and settings.changed events.
    pub fn on_msg(&self, m: &CoreMsg) {
        let ai = match m {
            CoreMsg::Event { name, data } if name == "settings.changed" => data.get("ai"),
            CoreMsg::Reply { ok: true, body, .. } => body.get("ai"),
            _ => None,
        };
        if let Some(on) = ai.and_then(Value::as_bool) { self.ai_enabled.store(on, Ordering::Relaxed); }
    }
}

/// Start the client thread. `deliver` runs on that thread: hand the message to the UI thread from there.
pub fn start(core_json: PathBuf, deliver: impl Fn(CoreMsg) + Send + 'static) -> CoreHandle {
    let (tx, rx) = mpsc::channel::<(String, String, Value)>();
    std::thread::Builder::new().name("kaito-core-client".into()).spawn(move || {
        let mut online: Option<bool> = None;
        loop {
            if let Some(info) = read_core_json(&core_json) {
                if let Some(ws) = connect(info.port) {
                    online = Some(true);
                    deliver(CoreMsg::Online(true));
                    if !session(ws, &info.token, &rx, &deliver) { return; }
                }
            }
            if online != Some(false) { online = Some(false); deliver(CoreMsg::Online(false)); }
            // requests made while offline are stale by the time the core is back
            loop {
                match rx.try_recv() {
                    Ok(_) => {}
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => return,
                }
            }
            std::thread::sleep(RETRY);
        }
    }).expect("core client thread");
    CoreHandle { tx, next: AtomicU64::new(1), ai_enabled: Arc::new(AtomicBool::new(false)) }
}

type Ws = tungstenite::WebSocket<TcpStream>;

fn connect(port: u16) -> Option<Ws> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let tcp = TcpStream::connect_timeout(&addr, Duration::from_millis(500)).ok()?;
    tcp.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let (ws, _) = tungstenite::client(format!("ws://127.0.0.1:{port}/"), tcp).ok()?;
    ws.get_ref().set_read_timeout(Some(READ_TIMEOUT)).ok()?;
    Some(ws)
}

/// One connection: hello + tasks.list, then pump the queue and the socket. False when the handle is gone.
fn session(mut ws: Ws, token: &str, rx: &mpsc::Receiver<(String, String, Value)>, deliver: &impl Fn(CoreMsg)) -> bool {
    let first = [("h0", "hello"), ("l0", "tasks.list")];
    for (id, kind) in first {
        if ws.send(Message::Text(envelope(kind, id, token, &json!({})))).is_err() { return true; }
    }
    loop {
        loop {
            match rx.try_recv() {
                Ok((id, kind, data)) => if ws.send(Message::Text(envelope(&kind, &id, token, &data))).is_err() { return true; },
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => { let _ = ws.close(None); return false; }
            }
        }
        match ws.read() {
            Ok(Message::Text(t)) => if let Some(m) = parse_incoming(&t) { deliver(m) },
            Ok(Message::Close(_)) => return true,
            Ok(_) => {}
            Err(WsError::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(_) => return true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str, body: Option<&str>) -> PathBuf {
        let p = std::env::temp_dir().join(format!("kaito-core-test-{}-{name}.json", std::process::id()));
        match body { Some(b) => std::fs::write(&p, b).unwrap(), None => { let _ = std::fs::remove_file(&p); } }
        p
    }

    #[test]
    fn missing_core_json_is_offline() {
        assert_eq!(read_core_json(&tmp("missing", None)), None);
    }

    #[test]
    fn parse_core_json() {
        let p = tmp("ok", Some(r#"{"port":51234,"token":"abc_-1","pid":4242,"started":"2026-12-09T10:00:00+00:00"}"#));
        assert_eq!(read_core_json(&p), Some(CoreInfo { port: 51234, token: "abc_-1".into(), pid: 4242 }));
    }

    #[test]
    fn corrupt_core_json_is_none() {
        for (n, b) in [("trunc", r#"{"port":51"#), ("noport", r#"{"token":"a","pid":1}"#), ("zero", r#"{"port":0,"token":"a","pid":1}"#),
            ("big", r#"{"port":70000,"token":"a","pid":1}"#), ("notoken", r#"{"port":5,"token":"","pid":1}"#), ("arr", "[]")] {
            assert_eq!(read_core_json(&tmp(n, Some(b))), None, "{n}");
        }
    }

    #[test]
    fn envelope_has_v1_type_id_token() {
        let v: Value = serde_json::from_str(&envelope("tasks.add", "n7", "tok", &json!({"title": "a \"b\""}))).unwrap();
        assert_eq!(v, json!({"v": 1, "type": "tasks.add", "id": "n7", "token": "tok", "data": {"title": "a \"b\""}}));
    }

    #[test]
    fn settings_changed_updates_ai() {
        let (tx, _rx) = mpsc::channel();
        let h = CoreHandle { tx, next: AtomicU64::new(1), ai_enabled: Arc::new(AtomicBool::new(false)) };
        let ev = parse_incoming(r#"{"v":1,"type":"event","name":"settings.changed","data":{"ai":true}}"#).unwrap();
        h.on_msg(&ev);
        assert!(h.ai_enabled.load(Ordering::Relaxed));
        h.on_msg(&parse_incoming(r#"{"v":1,"type":"reply","id":"h0","ok":true,"data":{"ai":false,"version":"0.1"}}"#).unwrap());
        assert!(!h.ai_enabled.load(Ordering::Relaxed));
        h.on_msg(&parse_incoming(r#"{"v":1,"type":"reply","id":"x","ok":false,"error":"bad_token"}"#).unwrap());
        assert!(!h.ai_enabled.load(Ordering::Relaxed), "errors change nothing");
        assert_eq!(parse_incoming(r#"{"v":2,"type":"event","name":"x"}"#), None);
    }
}
