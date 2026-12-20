use serde_json::{json, Value};
use std::{
    fs,
    sync::{OnceLock, RwLock},
};
pub const LANGS: [&str; 7] = [
    "zh-CN", "en-US", "de-DE", "fr-FR", "es-ES", "ko-KR", "ru-RU",
];
const RES: [&str; 7] = [
    include_str!("../lang/zh-CN.json"),
    include_str!("../lang/en-US.json"),
    include_str!("../lang/de-DE.json"),
    include_str!("../lang/fr-FR.json"),
    include_str!("../lang/es-ES.json"),
    include_str!("../lang/ko-KR.json"),
    include_str!("../lang/ru-RU.json"),
];
static STRINGS: OnceLock<RwLock<Value>> = OnceLock::new();
pub fn language(code: &str) {
    let i = LANGS.iter().position(|s| *s == code).unwrap_or(0);
    *STRINGS.get_or_init(Default::default).write().unwrap() =
        serde_json::from_str(RES[i]).expect("translation");
}
pub fn tr(key: &str) -> String {
    STRINGS.get_or_init(Default::default).read().unwrap()[key]
        .as_str()
        .unwrap_or(key)
        .into()
}
pub fn defaults() -> Value {
    json!({"WindowTop":50,"WindowLeft":50,"UserListAlignment":0,"UserListHorizontalAlignment":0,
 "PositionPreset":-1,"SnapToScreenEdges":true,"ScreenEdgeGap":16,"UiScale":1.0,"BackgroundOpacity":0.6,"BackgroundColor":"#10232B","KeepIdleVisible":true,
 "FontSize":14,"NameFontFamily":"Microsoft YaHei UI","ItemSpacing":4,"AvatarSize":20,"AvatarDisplayMode":0,
 "EnableNotifications":true,"EnableServerNotifications":true,"EnableChannelNotifications":true,
 "ShowOnlyTalking":false,"PrioritizeSpeakers":false,"HorizontalAvatarOnly":false,"MaxVisibleUsers":0,
 "EnableGlobalHotkeys":false,"IsLocked":false,"AutoStart":false,"AutoOpenWithTeamSpeak":false,
 "CheckUpdatesOnStartup":true,"TalkingColor":"#19B889","Theme":"system","Language":"zh-CN","SelectedServerUniqueIdentifier":"",
 "RemoteAppPort":5899,"AutoDetectRemoteAppPort":true})
}
pub fn valid(key: &str, v: &Value) -> Option<Value> {
    if let Some(s) = v.as_str() {
        return match key {
            "Theme" if matches!(s, "system" | "light" | "dark") => Some(v.clone()),
            "Language" if LANGS.contains(&s) => Some(v.clone()),
            "TalkingColor" | "BackgroundColor"
                if s.len() == 7
                    && s.starts_with('#')
                    && s[1..].bytes().all(|b| b.is_ascii_hexdigit()) =>
            {
                Some(v.clone())
            }
            "NameFontFamily" if !s.trim().is_empty() && s.len() < 512 => Some(v.clone()),
            "SelectedServerUniqueIdentifier" if s.len() <= 1024 => Some(v.clone()),
            _ => None,
        };
    }
    if v.is_boolean() && defaults()[key].is_boolean() {
        return Some(v.clone());
    }
    let n = v.as_f64()?;
    let (lo, hi) = match key {
        "UiScale" => return Some(json!(n.clamp(0.65, 1.5))),
        "BackgroundOpacity" => return Some(json!(n.clamp(0.0, 1.0))),
        "WindowTop" | "WindowLeft" => (-100000, 100000),
        "UserListAlignment" | "UserListHorizontalAlignment" => (0, 2),
        "PositionPreset" => (-1, 7),
        "ScreenEdgeGap" => (0, 80),
        "FontSize" => (10, 36),
        "ItemSpacing" => (0, 16),
        "AvatarSize" => (14, 38),
        "AvatarDisplayMode" => (0, 3),
        "MaxVisibleUsers" => (0, 30),
        "RemoteAppPort" if (1.0..=65535.0).contains(&n) && n.fract() == 0.0 => (1, 65535),
        _ => return None,
    };
    Some(json!((n.round() as i32).clamp(lo, hi)))
}
pub fn load() -> Value {
    let path = crate::dir().join("settings.json");
    let mut cfg = defaults();
    if let Ok(data) = fs::read(&path) {
        if let Ok(Value::Object(map)) = serde_json::from_slice(&data) {
            for (k, v) in map {
                if let Some(x) = valid(&k, &v) {
                    cfg[k] = x;
                }
            }
        } else {
            let _ = fs::copy(path, crate::dir().join("settings.invalid.json"));
            crate::log("ERROR invalid configuration");
        }
    }
    cfg
}
pub fn save(cfg: &Value) -> std::io::Result<()> {
    let root = crate::dir();
    let tmp = root.join("settings.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(cfg)?)?;
    fs::rename(tmp, root.join("settings.json"))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_options() {
        for (k, v) in defaults().as_object().unwrap() {
            assert_eq!(valid(k, v).as_ref(), Some(v), "{k}")
        }
    }
    #[test]
    fn ranges() {
        for v in [json!(0), json!(-1), json!(65536), json!(1.1), json!("1")] {
            assert!(valid("RemoteAppPort", &v).is_none())
        }
        assert_eq!(valid("FontSize", &json!(100)), Some(json!(36)));
        assert!(valid("TalkingColor", &json!("#你好")).is_none());
        assert!(valid("Language", &json!("fr-FR")).is_some());
        assert!(valid("AutoStart", &json!(1)).is_none());
    }
    #[test]
    fn languages() {
        let keys: Value = serde_json::from_str(RES[0]).unwrap();
        for s in RES {
            let map: Value = serde_json::from_str(s).unwrap();
            for key in keys.as_object().unwrap().keys() {
                assert!(!map[key].as_str().unwrap_or("").is_empty(), "{key}");
            }
        }
    }
}
pub fn translate(msg: &str, old: &str, new: &str) -> String {
    let dict = |code: &str| -> Value {
        serde_json::from_str(RES[LANGS.iter().position(|x| *x == code).unwrap_or(0)]).unwrap()
    };
    let a = dict(old);
    let b = dict(new);
    for (k, v) in a.as_object().unwrap() {
        if v == msg {
            return b[k].as_str().unwrap_or(msg).to_owned();
        }
    }
    msg.into()
}
pub fn background(rgb: &str, opacity: f32) -> u32 {
    let rgb = u32::from_str_radix(rgb.trim_start_matches('#'), 16).unwrap_or(0x10232b) & 0xffffff;
    ((opacity.clamp(0., 1.) * 255.).round() as u32) << 24 | rgb
}
pub fn foreground(bg: u32) -> u32 {
    let brightness = ((bg >> 16) & 255) * 299 + ((bg >> 8) & 255) * 587 + (bg & 255) * 114;
    if bg >> 24 > 145 && brightness > 155000 {
        0xff121821
    } else {
        0xffffffff
    }
}
#[cfg(test)]
mod appearance {
    use super::*;
    #[test]
    fn background_range() {
        assert_eq!(valid("BackgroundOpacity", &json!(0)), Some(json!(0.0)));
        assert_eq!(background("#AABBCC", 0.), 0xaabbcc);
        assert_eq!(background("#AABBCC", 1.), 0xffaabbcc);
        assert_eq!(foreground(0xffffffff), 0xff121821);
        assert_eq!(foreground(0x00ffffff), 0xffffffff);
        assert!(valid("BackgroundColor", &json!("orange")).is_none());
    }
}
