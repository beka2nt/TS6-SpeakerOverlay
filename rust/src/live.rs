use crate::{
    discovery::{Discovery, Endpoint},
    log,
    model::{id, Frame, Room},
    tr,
};
use serde_json::{json, Value};
use std::{
    fs,
    io::ErrorKind,
    net::TcpStream,
    ptr::{null, null_mut},
    sync::{
        mpsc::{self, Receiver, Sender},
        Mutex,
    },
    time::{Duration, Instant},
};
use tungstenite::{client, Error, Message};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
static GENERATION: Mutex<u64> = Mutex::new(0);
pub fn invalidate() -> u64 {
    let mut n = GENERATION.lock().unwrap();
    *n += 1;
    *n
}
pub enum Control {
    Stop,
    Refresh,
    Select(String),
}
pub fn cancel(tx: &Sender<Control>) {
    invalidate();
    let _ = tx.send(Control::Stop);
}
fn dpapi(b: &[u8], seal: bool) -> Option<Vec<u8>> {
    unsafe {
        if b.is_empty() || b.len() > 65536 {
            return None;
        }
        let input = CRYPT_INTEGER_BLOB {
            cbData: b.len() as u32,
            pbData: b.as_ptr().cast_mut(),
        };
        let mut out = std::mem::zeroed();
        let ok = if seal {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 || out.pbData.is_null() {
            return None;
        }
        let buf = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let result = buf.to_vec();
        buf.fill(0);
        LocalFree(out.pbData.cast());
        Some(result)
    }
}
fn auth(key: &str) -> Message {
    Message::text(json!({"type":"auth","payload":{"identifier":"com.ts6.overlay.rust","version":env!("CARGO_PKG_VERSION"),"name":"TS6 Speaker Overlay Rust","description":"Local speaker overlay","content":{"apiKey":key}}}).to_string())
}
fn status(s: String) -> Frame {
    Frame {
        status: s,
        ..Default::default()
    }
}
enum End {
    Denied,
    Stop,
    Timeout,
}
struct Worker {
    gen: u64,
    rx: Receiver<Control>,
    server: String,
}
impl Worker {
    fn session(&mut self, ep: Endpoint, emit: &mut impl FnMut(Frame)) -> Result<End, ()> {
        let addr = ep.0;
        let sock = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(|_| ())?;
        sock.set_read_timeout(Some(Duration::from_secs(3)))
            .map_err(|_| ())?;
        sock.set_write_timeout(Some(Duration::from_secs(3)))
            .map_err(|_| ())?;
        let (mut ws, _) = client(format!("ws://{addr}/"), sock).map_err(|_| ())?;
        ws.get_ref()
            .set_read_timeout(Some(Duration::from_millis(300)))
            .map_err(|_| ())?;
        // Unverified manual endpoints never receive saved credentials.
        if !ep.owned() {
            return Err(());
        }
        let trusted = ep.1 != 0 && !crate::sandbox();
        let mut key = if trusted {
            fs::read(crate::dir().join("auth.dpapi"))
                .ok()
                .and_then(|b| dpapi(&b, false))
                .and_then(|b| String::from_utf8(b).ok())
                .unwrap_or_default()
        } else {
            String::new()
        };
        let mut room = Room::default();
        room.wanted = self.server.clone();
        let mut ping = Instant::now();
        let mut waiting = false;
        let mut refresh = Some(Instant::now());
        let mut deadline = None;
        let mut ready = false;
        // Remote Apps can send speech events before the first roster arrives.
        let mut pending = std::collections::VecDeque::<(Instant, Value)>::new();
        let mut recheck = 0;
        loop {
            if *GENERATION.lock().unwrap() != self.gen {
                return Ok(End::Stop);
            }
            while let Ok(cmd) = self.rx.try_recv() {
                match cmd {
                    Control::Stop => return Ok(End::Stop),
                    Control::Select(uid) => {
                        self.server = uid.clone();
                        room.wanted = uid;
                        if ready {
                            emit(room.frame(addr.port()))
                        }
                    }
                    Control::Refresh => {
                        refresh = Some(Instant::now());
                    }
                }
            }
            if waiting && ping.elapsed() > Duration::from_secs(10) {
                log("ERROR WebSocket heartbeat timeout (10s)");
                return Err(());
            }
            if !waiting && ping.elapsed() > Duration::from_secs(20) {
                ws.send(Message::Ping(Default::default()))
                    .map_err(|_| log("ERROR WebSocket heartbeat write failed"))?;
                waiting = true;
                ping = Instant::now()
            }
            let now = Instant::now();
            if deadline.is_some_and(|d| d <= now) {
                deadline = None;
                refresh = None;
                if recheck > 0 && room.empty() {
                    log("Joined server without roster, requesting fresh session");
                    return Ok(End::Timeout);
                }
                log("Roster refresh timed out, keeping active WebSocket");
                emit(room.frame(addr.port()));
            }
            if refresh.is_some_and(|d| d <= now) && deadline.is_none() {
                let guard = GENERATION.lock().unwrap();
                if *guard != self.gen {
                    return Ok(End::Stop);
                }
                ws.send(auth(&key))
                    .map_err(|_| log("ERROR WebSocket auth write failed"))?;
                drop(guard);
                refresh = None;
                if ready {
                    deadline = Some(now + Duration::from_secs(6))
                } else {
                    emit(status(tr("Lang_Port_Authorization")))
                }
            }
            let msg = match ws.read() {
                Ok(m) => m,
                Err(Error::Io(e))
                    if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    continue
                }
                Err(Error::Io(e)) => {
                    log(&format!("ERROR WebSocket read {:?}", e.kind()));
                    return Err(());
                }
                Err(_) => {
                    log("ERROR WebSocket transport closed or protocol error");
                    return Err(());
                }
            };
            let data = match msg {
                Message::Text(t) => t,
                Message::Pong(_) => {
                    waiting = false;
                    ping = Instant::now();
                    continue;
                }
                Message::Close(_) => {
                    log("WebSocket closed by peer");
                    return Err(());
                }
                _ => continue,
            };
            let Ok(v) = serde_json::from_str::<Value>(&data) else {
                continue;
            };
            match v["type"].as_str() {
                Some("auth") => {
                    if !v["status"]["code"].is_null()
                        && v["status"]["code"] != 0
                        && v["status"]["code"] != "0"
                    {
                        return Ok(End::Denied);
                    }
                    let p = &v["payload"];
                    if room.snapshot(p).is_none() {
                        log("ERROR incomplete authentication snapshot");
                        if ready {
                            continue;
                        }
                        return Err(());
                    }
                    while let Some((at, event)) = pending.pop_front() {
                        if at.elapsed() < Duration::from_secs(1) {
                            room.event(&event);
                        }
                    }
                    if let Some(new) = p["apiKey"]
                        .as_str()
                        .filter(|s| !s.is_empty() && s.len() <= 8192 && *s != key)
                    {
                        key = new.into();
                        if trusted {
                            if let Some(bytes) = dpapi(key.as_bytes(), true) {
                                let guard = GENERATION.lock().unwrap();
                                if *guard != self.gen {
                                    return Ok(End::Stop);
                                }
                                let tmp = crate::dir().join("auth.tmp");
                                if fs::write(&tmp, bytes)
                                    .and_then(|_| fs::rename(tmp, crate::dir().join("auth.dpapi")))
                                    .is_err()
                                {
                                    log("ERROR key storage failed")
                                }
                            }
                        }
                    }
                    ready = true;
                    deadline = None;
                    if recheck > 0 && room.empty() {
                        recheck -= 1;
                        refresh = Some(Instant::now() + Duration::from_secs(1))
                    } else {
                        recheck = 0
                    }
                }
                Some(
                    "connectStatusChanged"
                    | "talkStatusChanged"
                    | "clientMoved"
                    | "clientPropertiesUpdated",
                ) => {
                    if !ready {
                        if v["type"] == "talkStatusChanged" {
                            if pending.len() >= 64 {
                                pending.pop_front();
                            }
                            let p = &v["payload"];
                            pending.push_back((Instant::now(),json!({"type":"talkStatusChanged","connectionId":id(&v["connectionId"]),"payload":{"connectionId":id(&p["connectionId"]),"clientId":id(&p["clientId"]),"status":id(&p["status"])}})));
                        }
                        if v["type"] == "connectStatusChanged" && id(&v["payload"]["status"]) == 4 {
                            recheck = 3;
                        }
                        continue;
                    }
                    if room.event(&v) {
                        refresh.get_or_insert(Instant::now() + Duration::from_millis(320));
                    }
                    if v["type"] == "connectStatusChanged" && id(&v["payload"]["status"]) == 4 {
                        recheck = 3;
                        log("Server joined, refreshing roster")
                    }
                }
                _ => continue,
            }
            emit(room.frame(addr.port()))
        }
    }
}
pub fn run(
    mut port: u16,
    auto: bool,
    server: String,
    gen: u64,
    rx: Receiver<Control>,
    mut emit: impl FnMut(Frame),
) {
    let mut discovery = Discovery::default();
    let mut worker = Worker { gen, rx, server };
    loop {
        if *GENERATION.lock().unwrap() != gen {
            break;
        }
        let mut denied = false;
        let reason = match discovery.pick(port, auto) {
            Err(msg) => msg,
            Ok(ep) => {
                if *GENERATION.lock().unwrap() != gen {
                    break;
                }
                emit(status(tr("Lang_Port_Connecting")));
                match worker.session(ep, &mut |f| {
                    if let Some(p) = f.port {
                        port = p
                    }
                    emit(f)
                }) {
                    Ok(End::Stop) => break,
                    Ok(End::Denied) => {
                        denied = true;
                        log("ERROR authorization denied");
                        tr("Lang_Port_Authorization")
                    }
                    Ok(End::Timeout) => continue,
                    Err(()) => tr("Lang_Status_RemoteUnavailable"),
                }
            }
        };
        emit(status(reason));
        match worker
            .rx
            .recv_timeout(Duration::from_secs(if denied { 86400 } else { 5 }))
        {
            Ok(Control::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Ok(Control::Select(uid)) => worker.server = uid,
            Err(_) if denied => break,
            _ => (),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protected() {
        let dummy = b"synthetic-fixture";
        let secret = dpapi(dummy, true).unwrap();
        assert_ne!(secret, dummy);
        assert_eq!(dpapi(&secret, false).unwrap(), dummy);
    }
    #[test]
    fn loopback() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let ep = Endpoint(l.local_addr().unwrap(), 0);
        let server = std::thread::spawn(move || {
            let mut s = tungstenite::accept(l.accept().unwrap().0).unwrap();
            let v: Value = serde_json::from_str(s.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(v["payload"]["content"]["apiKey"], "");
            for v in [
                json!({"type":"talkStatusChanged","payload":{"connectionId":1,"clientId":2,"status":1}}),
                json!({"type":"auth","payload":{"connections":[{"id":1,"clientId":2,"clientInfos":[{"id":2,"channelId":7,"properties":{"nickname":"Echo"}}]}]}}),
                json!({"type":"auth","payload":{"apiKey":"incomplete"}}),
                json!({"type":"talkStatusChanged","payload":{"connectionId":1,"clientId":2,"status":0}}),
                json!({"type":"auth","status":{"code":403}}),
            ] {
                s.send(Message::text(v.to_string())).unwrap()
            }
        });
        let (_tx, rx) = mpsc::channel();
        let mut states = vec![];
        let mut worker = Worker {
            gen: invalidate(),
            rx,
            server: String::new(),
        };
        assert!(matches!(
            worker.session(ep, &mut |f| if let Some(u) = f.rows.first() {
                states.push(u.talking)
            }),
            Ok(End::Denied)
        ));
        server.join().unwrap();
        assert_eq!(states, [true, false]);
    }
}
