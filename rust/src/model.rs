use crate::tr;
use serde_json::Value;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
#[derive(Clone, Debug, Default)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub talking: bool,
    pub local: bool,
    pub muted: bool,
    pub output_muted: bool,
    pub away: bool,
    pub avatar: String,
}
#[derive(Default, Clone)]
pub struct Frame {
    pub status: String,
    pub rows: Vec<Row>,
    pub servers: Vec<(String, String)>,
    pub selected: String,
    pub port: Option<u16>,
    pub notices: Vec<(bool, String)>,
}
pub fn id(v: &Value) -> u64 {
    v.as_u64().or_else(|| v.as_str()?.parse().ok()).unwrap_or(0)
}
fn flag(v: &Value) -> bool {
    v == true || v == "true" || id(v) == 1
}
fn clean(v: &Value) -> String {
    v.as_str()
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(128)
        .collect()
}
fn avatar(server: &str, uid: &str, hash: &Value) -> String {
    if hash.as_str().unwrap_or("").is_empty() || uid.is_empty() || server.is_empty() {
        return String::new();
    }
    let Ok(bytes) = data_encoding::BASE64.decode(uid.as_bytes()) else {
        return String::new();
    };
    let name: String = bytes
        .iter()
        .flat_map(|b| [(97 + (b >> 4)) as char, (97 + (b & 15)) as char])
        .collect();
    let Some(root) = std::env::var_os("LOCALAPPDATA") else {
        return String::new();
    };
    std::path::PathBuf::from(root)
        .join("TeamSpeak/Cache/Default")
        .join(data_encoding::HEXLOWER.encode(server.as_bytes()))
        .join("clients")
        .join(format!("avatar_{name}"))
        .to_string_lossy()
        .into_owned()
}
#[derive(Default)]
struct Server {
    sid: u64,
    me: u64,
    uid: String,
    name: String,
    users: HashMap<u64, (u64, Row)>,
}
impl Server {
    fn channel(&self) -> u64 {
        self.users.get(&self.me).map(|p| p.0).unwrap_or(0)
    }
    fn insert(&mut self, cid: u64, ch: u64, p: &Value) {
        let uid = clean(&p["uniqueIdentifier"]);
        let name = clean(&p["nickname"]);
        self.users.insert(
            cid,
            (
                ch,
                Row {
                    id: format!("{}:{cid}", self.sid),
                    name: if name.is_empty() {
                        tr("Lang_Notify_MemberFallback").replace("{0}", &cid.to_string())
                    } else {
                        name
                    },
                    local: cid == self.me,
                    talking: flag(&p["flagTalking"]),
                    muted: flag(&p["inputMuted"]),
                    output_muted: flag(&p["outputMuted"]),
                    away: flag(&p["away"]),
                    avatar: avatar(&self.uid, &uid, &p["flagAvatar"]),
                },
            ),
        );
    }
}
#[derive(Default)]
pub struct Room {
    servers: Vec<Server>,
    pub wanted: String,
    recent: HashMap<(u64, u64), (Instant, Option<bool>, Option<u64>)>,
    notes: Vec<(bool, String)>,
}
impl Room {
    pub fn empty(&self) -> bool {
        self.active().is_none_or(|i| self.servers[i].channel() == 0)
    }
    fn active(&self) -> Option<usize> {
        self.servers
            .iter()
            .position(|s| s.uid == self.wanted)
            .or_else(|| self.servers.iter().position(|s| s.channel() != 0))
            .or_else(|| (!self.servers.is_empty()).then_some(0))
    }
    pub fn snapshot(&mut self, p: &Value) -> Option<()> {
        let cons = p["connections"].as_array()?;
        let mut servers = Vec::new();
        self.recent
            .retain(|_, v| v.0.elapsed() < Duration::from_secs(1));
        for c in cons {
            let sid = id(&c["id"]);
            let me = id(&c["clientId"]);
            if sid == 0 || me == 0 {
                return None;
            }
            let mut uid = clean(&c["properties"]["uniqueIdentifier"]);
            if uid.is_empty() {
                uid = format!("connection:{sid}")
            }
            let mut name = clean(&c["properties"]["name"]);
            if name.is_empty() {
                name = format!("Server {sid}")
            }
            let mut s = Server {
                sid,
                me,
                uid,
                name,
                ..Default::default()
            };
            for client in c["clientInfos"].as_array()? {
                let cid = id(&client["id"]);
                if cid == 0 {
                    continue;
                }
                s.insert(cid, id(&client["channelId"]), &client["properties"]);
                if let Some((_, talk, moved)) = self.recent.get(&(sid, cid)) {
                    let (ch, u) = s.users.get_mut(&cid)?;
                    if let Some(t) = talk {
                        u.talking = *t
                    }
                    if let Some(m) = moved {
                        *ch = *m
                    }
                }
            }
            if let Some(prev) = self
                .servers
                .iter()
                .find(|v| v.sid == s.sid && v.uid == s.uid)
            {
                for (&(server, cid), (_, _, movement)) in &self.recent {
                    if server != s.sid {
                        continue;
                    }
                    match movement {
                        Some(0) => {
                            s.users.remove(&cid);
                        }
                        Some(ch) => {
                            if let Some((_, r)) = prev.users.get(&cid) {
                                s.users.entry(cid).or_insert((*ch, r.clone()));
                            }
                        }
                        _ => (),
                    }
                }
                if self.active().is_some_and(|i| self.servers[i].sid == sid) {
                    for (a, b, key) in [
                        (&s.users, &prev.users, "Lang_Notify_ServerJoined"),
                        (&prev.users, &s.users, "Lang_Notify_ServerLeft"),
                    ] {
                        for (&cid, (_, row)) in a {
                            if cid != me && !b.contains_key(&cid) {
                                self.notes.push((true, tr(key).replace("{0}", &row.name)))
                            }
                        }
                    }
                }
            }
            servers.push(s)
        }
        if servers.is_empty() {
            self.recent.clear()
        }
        self.servers = servers;
        Some(())
    }
    pub fn frame(&mut self, port: u16) -> Frame {
        let mut f = Frame {
            status: tr("Lang_Status_Waiting"),
            servers: self
                .servers
                .iter()
                .map(|s| (s.uid.clone(), s.name.clone()))
                .collect(),
            port: Some(port),
            notices: std::mem::take(&mut self.notes),
            ..Default::default()
        };
        if let Some(i) = self.active() {
            let s = &self.servers[i];
            f.selected = s.uid.clone();
            let ch = s.channel();
            if ch != 0 {
                f.status = tr("Lang_Port_Connected").replace("{0}", &port.to_string());
                f.rows = s
                    .users
                    .values()
                    .filter(|u| u.0 == ch)
                    .map(|u| u.1.clone())
                    .collect()
            }
        }
        f
    }
    // true requests one coalesced roster sync
    pub fn event(&mut self, v: &Value) -> bool {
        let p = &v["payload"];
        let cid = id(&p["clientId"]);
        let mut sid = id(&p["connectionId"]);
        if sid == 0 {
            sid = id(&v["connectionId"])
        }
        let kind = v["type"].as_str().unwrap_or("");
        if kind == "connectStatusChanged" {
            if id(&p["status"]) == 0 {
                self.servers.retain(|s| s.sid != sid);
                self.recent.retain(|k, _| k.0 != sid)
            }
            return id(&p["status"]) == 4;
        }
        if cid == 0 {
            return false;
        }
        let mut candidates = self.servers.iter().enumerate().filter(|(_, s)| {
            if sid != 0 {
                s.sid == sid
            } else {
                self.servers.len() == 1 || s.users.contains_key(&cid)
            }
        });
        let Some((i, _)) = candidates.next() else {
            return true;
        };
        if candidates.next().is_some() {
            return true;
        }
        let active = self.active() == Some(i);
        let s = &mut self.servers[i];
        let ch = s.channel();
        self.recent
            .retain(|_, v| v.0.elapsed() < Duration::from_secs(1));
        let entry = self
            .recent
            .entry((s.sid, cid))
            .or_insert((Instant::now(), None, None));
        match kind {
            "talkStatusChanged" => {
                let t = id(&p["status"]) == 1;
                entry.0 = Instant::now();
                entry.1 = Some(t);
                if let Some(u) = s.users.get_mut(&cid) {
                    u.1.talking = t
                } else {
                    return true;
                }
            }
            "clientPropertiesUpdated" => {
                let props = if p["properties"].is_object() {
                    &p["properties"]
                } else {
                    &p["clientProperties"]
                };
                let Some((_, r)) = s.users.get_mut(&cid) else {
                    return true;
                };
                for (k, b) in [
                    ("inputMuted", &mut r.muted),
                    ("outputMuted", &mut r.output_muted),
                    ("away", &mut r.away),
                ] {
                    if !props[k].is_null() {
                        *b = flag(&props[k])
                    }
                }
                if props["nickname"].is_string() {
                    r.name = clean(&props["nickname"])
                }
                return !props["flagAvatar"].is_null();
            }
            "clientMoved" => {
                let to = id(&p["newChannelId"]);
                let old = s
                    .users
                    .get(&cid)
                    .map(|v| v.0)
                    .unwrap_or_else(|| id(&p["oldChannelId"]));
                if old == to {
                    return false;
                }
                entry.0 = Instant::now();
                entry.2 = Some(to);
                entry.1 = Some(false);
                let new = !s.users.contains_key(&cid);
                if new {
                    let mut props = if p["properties"].is_object() {
                        p["properties"].clone()
                    } else {
                        p["clientInfo"]["properties"].clone()
                    };
                    if !props.is_object() {
                        props = serde_json::json!({})
                    }
                    for k in ["nickname", "clientName"] {
                        if p[k].is_string() {
                            props["nickname"] = p[k].clone()
                        }
                    }
                    s.insert(cid, to, &props)
                }
                let Some((channel, r)) = s.users.get_mut(&cid) else {
                    return true;
                };
                *channel = to;
                r.talking = false;
                if active && cid != s.me {
                    for (ok, server, key) in [
                        (old == 0, true, "ServerJoined"),
                        (to == 0, true, "ServerLeft"),
                        (old != 0 && ch != 0 && ch == to, false, "ChannelJoined"),
                        (to != 0 && ch != 0 && ch == old, false, "ChannelLeft"),
                    ] {
                        if ok {
                            self.notes.push((
                                server,
                                tr(&format!("Lang_Notify_{key}")).replace("{0}", &r.name),
                            ))
                        }
                    }
                }
                if to == 0 {
                    s.users.remove(&cid);
                }
                return new || cid == s.me;
            }
            _ => (),
        }
        false
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn roster() {
        let mut r = Room::default();
        assert!(r.snapshot(&json!({})).is_none());
        let data = json!({"connections":[{"id":7,"clientId":1,"clientInfos":[{"id":1,"channelId":"23","properties":{"nickname":"我"}},{"id":2,"channelId":24,"properties":{"nickname":"Nova"}}]}]});
        r.snapshot(&data).unwrap();
        assert_eq!(r.frame(7).rows.len(), 1);
        r.event(&json!({"type":"clientMoved","payload":{"clientId":1,"newChannelId":"24"}}));
        r.event(&json!({"type":"talkStatusChanged","payload":{"connectionId":7,"clientId":2,"status":1}}));
        r.snapshot(&data).unwrap();
        assert_eq!(r.frame(7).rows.len(), 2);
        assert_eq!(r.frame(7).rows.iter().filter(|u| u.local).count(), 1);
        assert!(r.frame(7).rows.iter().any(|u| u.local && u.name == "我"));
        assert!(r.frame(7).rows.iter().any(|u| u.talking));
        r.event(&json!({"type":"connectStatusChanged","payload":{"connectionId":7,"status":0}}));
        assert!(r.frame(7).rows.is_empty())
    }
}
