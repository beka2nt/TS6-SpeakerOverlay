#![windows_subsystem = "windows"]
mod audio;
mod config;
mod discovery;
mod live;
mod logs;
mod model;
mod overlay;
mod settings;
mod shell;
mod update;
use config::tr;
use logs::log;
use model::{Frame, Row};
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::HashMap,
    mem::zeroed,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{
        mpsc::{self, Receiver, Sender},
        OnceLock,
    },
    thread,
    time::{Duration, Instant},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{
            HiDpi::*,
            Input::KeyboardAndMouse::*,
            Shell::{NIM_ADD, NIM_DELETE, NIM_MODIFY},
            WindowsAndMessaging::*,
        },
    },
};
const UPDATE: u32 = WM_APP + 1;
const TRAY: u32 = WM_APP + 2;
const CHECK: u32 = WM_APP + 3;
const SHOW: u32 = WM_APP + 4;
const CLASS: *const u16 = w!("TS6RustOverlay");
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn dir() -> PathBuf {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        let mut root = PathBuf::from(
            std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| std::env::temp_dir().into()),
        );
        root.push(if sandbox() {
            "TS6-SpeakerOverlay-Rust-Test"
        } else {
            "TS6-SpeakerOverlay-Rust"
        });
        let _ = std::fs::create_dir_all(&root);
        root
    })
    .clone()
}
fn sandbox() -> bool {
    static TEST: OnceLock<bool> = OnceLock::new();
    *TEST.get_or_init(|| cfg!(test) || std::env::args().any(|a| a == "--sandbox"))
}
#[derive(Default)]
struct App {
    h: HWND,
    cfg: Value,
    frame: Frame,
    worker: Option<(Sender<live::Control>, Receiver<Frame>)>,
    hidden: bool,
    demo: bool,
    step: usize,
    linger: HashMap<String, Instant>,
    recent: HashMap<String, Instant>,
    notes: Vec<(Instant, String)>,
    download: String,
    update: String,
    checking: Option<Receiver<(String, String)>>,
    hot: bool,
    taskbar: u32,
    ignore_click: bool,
    waiting: bool,
    dirty: bool,
}
thread_local! {static APP:RefCell<App>=RefCell::default();}
fn app<T>(f: impl FnOnce(&mut App) -> T) -> T {
    APP.with_borrow_mut(f)
}
fn hwnd() -> HWND {
    app(|s| s.h)
}
fn demo() -> bool {
    app(|s| s.demo)
}
fn hidden() -> bool {
    app(|s| s.hidden)
}
fn demo_label() -> String {
    let code = get("Language");
    [
        "演示模式",
        "Demo mode",
        "Demomodus",
        "Mode démo",
        "Demostración",
        "데모 모드",
        "Демонстрация",
    ][config::LANGS.iter().position(|s| code == *s).unwrap_or(0)]
    .into()
}
fn view(s: &App) -> (Vec<Row>, usize) {
    let mut list: Vec<_> = s
        .frame
        .rows
        .iter()
        .filter(|u| s.cfg["ShowOnlyTalking"] != true || u.talking || s.linger.contains_key(&u.id))
        .cloned()
        .collect();
    let cap = s.cfg["MaxVisibleUsers"].as_u64().unwrap_or(0) as usize;
    let more = if cap == 0 {
        0
    } else {
        list.len().saturating_sub(cap)
    };
    list.sort_by_cached_key(|u| u.name.to_lowercase());
    let priority = s.cfg["PrioritizeSpeakers"] == true;
    if priority {
        list.sort_by_key(|u| std::cmp::Reverse((u.talking, s.recent.get(&u.id).copied())));
    }
    if more > 0 {
        if !priority {
            list.sort_by_key(|u| !u.talking)
        }
        list.truncate(cap);
        if !priority {
            list.sort_by_cached_key(|u| u.name.to_lowercase())
        }
    }
    (list, more)
}
fn rows() -> Vec<Row> {
    app(|s| view(s).0)
}
fn notices() -> Vec<(String, f32)> {
    app(|s| {
        s.notes
            .iter()
            .map(|item| {
                let age = item.0.elapsed().as_secs_f32();
                (
                    item.1.clone(),
                    (age / 0.18).min((3. - age) / 0.22).clamp(0., 1.),
                )
            })
            .collect()
    })
}
fn level(id: &str, talking: bool) -> f32 {
    app(|s| {
        if talking {
            s.recent
                .get(id)
                .map_or(1., |t| (t.elapsed().as_secs_f32() / 0.12).min(1.))
        } else {
            s.linger
                .get(id)
                .map_or(0., |t| (1. - t.elapsed().as_secs_f32() / 0.26).max(0.))
        }
    })
}
fn animate() -> bool {
    app(|s| {
        !s.hidden
            && (!s.notes.is_empty()
                || !s.linger.is_empty()
                || s.frame.rows.iter().any(|r| r.talking))
    })
}
fn get(k: &str) -> Value {
    app(|s| match k {
        "Status" => json!(s.frame.status),
        "Servers" => json!(s.frame.servers),
        "CurrentPort" => json!(s.frame.port),
        "HasUsers" => json!(!s.frame.rows.is_empty()),
        "More" => json!(view(s).1),
        "UpdateStatus" => json!(if s.update.is_empty() {
            tr("Lang_Update_NotChecked").replace("{0}", update::VERSION)
        } else {
            s.update.clone()
        }),
        "Download" => json!(!s.download.is_empty()),
        "HotkeyStatus" => json!(tr(if s.hot {
            "Lang_Hotkeys_Active"
        } else {
            "Lang_Hotkeys_Conflict"
        })),
        _ => s.cfg[k].clone(),
    })
}
fn save() {
    let h = hwnd();
    app(|s| s.dirty = true);
    unsafe {
        SetTimer(h, 5, 300, None);
    }
}
fn flush() {
    app(|s| {
        if s.dirty {
            if config::save(&s.cfg).is_err() {
                log("ERROR saving config")
            } else {
                s.dirty = false
            }
        }
    })
}
fn place(x: i32, y: i32) {
    app(|s| {
        s.cfg["WindowLeft"] = json!(x);
        s.cfg["WindowTop"] = json!(y);
        s.cfg["PositionPreset"] = json!(-1)
    });
    save();
    unsafe { settings::refresh() }
}
fn redraw() {
    unsafe {
        if !hidden() {
            overlay::layout(hwnd())
        }
        if animate() {
            SetTimer(hwnd(), 8, 42, None);
        } else {
            KillTimer(hwnd(), 8);
            audio::tick();
        }
        settings::refresh()
    }
}
fn set(k: &str, v: Value) {
    let Some(v) = config::valid(k, &v) else {
        return;
    };
    let old = get(k);
    if old == v && k != "PositionPreset" {
        return;
    }
    app(|s| s.cfg[k] = v.clone());
    let h = hwnd();
    unsafe {
        match k {
            "Theme" => settings::sync_theme(),
            "AutoStart" | "AutoOpenWithTeamSpeak" => {
                if !sandbox()
                    && !shell::startup(
                        get("AutoStart") == true,
                        get("AutoOpenWithTeamSpeak") == true,
                    )
                {
                    app(|s| s.cfg[k] = old);
                    log("ERROR startup registration");
                    MessageBoxW(
                        settings::hwnd(),
                        wide(&tr("Lang_AutoOpen_Error")).as_ptr(),
                        w!("TS6"),
                        MB_OK,
                    );
                    return;
                }
            }
            "EnableGlobalHotkeys" => {
                let ok = shell::hotkeys(h, v == true);
                app(|s| s.hot = ok);
            }
            "IsLocked" => {
                shell::lock(h);
                shell::tray(h, NIM_MODIFY);
            }
            "RemoteAppPort" | "AutoDetectRemoteAppPort" => start(false),
            "SelectedServerUniqueIdentifier" => app(|s| {
                if let Some((tx, _)) = &s.worker {
                    let _ = tx.send(live::Control::Select(v.as_str().unwrap_or("").into()));
                }
            }),
            "PositionPreset" => {
                if let Some((x, y)) = [
                    (0, 0),
                    (1, 0),
                    (2, 0),
                    (0, 1),
                    (2, 1),
                    (0, 2),
                    (1, 2),
                    (2, 2),
                ]
                .get(v.as_u64().unwrap_or(99) as usize)
                {
                    app(|s| {
                        s.cfg["UserListAlignment"] = json!(y);
                        s.cfg["UserListHorizontalAlignment"] = json!(x)
                    })
                }
            }
            "Language" => {
                let before = app(|s| s.frame.status.clone());
                let code = v.as_str().unwrap_or("zh-CN");
                let translated = config::translate(&before, old.as_str().unwrap_or("zh-CN"), code);
                config::language(code);
                app(|s| {
                    s.frame.status = translated;
                    s.update.clear();
                    s.download.clear()
                });
                shell::tray(h, NIM_MODIFY);
            }
            "EnableNotifications" if v == false => app(|s| s.notes.clear()),
            _ => (),
        }
    }
    save();
    redraw()
}
fn ingest(mut f: Frame) {
    let mut persist = false;
    let mut notify = false;
    app(|s| {
        if let Some(p) = f.port {
            if s.cfg["RemoteAppPort"] != p {
                s.cfg["RemoteAppPort"] = json!(p);
                persist = true
            }
        }
        if !f.selected.is_empty() && s.cfg["SelectedServerUniqueIdentifier"] == "" {
            s.cfg["SelectedServerUniqueIdentifier"] = json!(f.selected);
            persist = true
        }
        if s.frame.selected != f.selected {
            s.linger.clear();
            s.recent.clear();
            s.notes.clear()
        }
        let now = Instant::now();
        for old in &s.frame.rows {
            if old.talking && f.rows.iter().any(|r| r.id == old.id && !r.talking) {
                s.linger.insert(old.id.clone(), now);
            }
        }
        s.linger
            .retain(|id, _| f.rows.iter().any(|r| &r.id == id && !r.talking));
        s.recent.retain(|id, _| f.rows.iter().any(|r| &r.id == id));
        for r in &f.rows {
            if r.talking && !s.frame.rows.iter().any(|old| old.id == r.id && old.talking) {
                s.recent.insert(r.id.clone(), now);
            }
        }
        for (server, n) in f.notices.drain(..) {
            if s.cfg["EnableNotifications"] == true
                && s.cfg[if server {
                    "EnableServerNotifications"
                } else {
                    "EnableChannelNotifications"
                }] == true
            {
                if s.notes.len() >= 4 {
                    s.notes.remove(0);
                }
                s.notes.push((now, n));
                notify = true;
            }
        }
        if f.port != s.frame.port {
            if let Some(p) = f.port {
                log(&format!("Remote Apps connected on port {p}"))
            } else {
                log("Remote Apps disconnected")
            }
        }
        s.frame = f;
    });
    if app(|s| !s.linger.is_empty()) {
        unsafe {
            SetTimer(hwnd(), 7, 50, None);
        }
    }
    if persist {
        save()
    }
    if notify {
        unsafe {
            SetTimer(hwnd(), 4, 150, None);
        }
    }
}
fn simulate() {
    let step = app(|s| {
        s.step += 1;
        s.step
    });
    ingest(Frame {
        status: demo_label(),
        rows: ["Nova", "林间晚风", "Mira"]
            .iter()
            .enumerate()
            .map(|(i, n)| Row {
                id: i.to_string(),
                name: n.to_string(),
                talking: i == (step - 1) % 2,
                muted: i == 2,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    })
}
unsafe fn start(is_demo: bool) {
    let h = hwnd();
    KillTimer(h, 1);
    if let Some((tx, _)) = app(|s| s.worker.take()) {
        live::cancel(&tx)
    }
    app(|s| {
        s.demo = is_demo;
        s.linger.clear();
        s.notes.clear();
        s.recent.clear()
    });
    if is_demo {
        simulate();
        SetTimer(h, 1, 2400, None);
    } else {
        let port = get("RemoteAppPort").as_u64().unwrap_or(5899) as u16;
        let auto = get("AutoDetectRemoteAppPort") == true;
        let server = get("SelectedServerUniqueIdentifier")
            .as_str()
            .unwrap_or("")
            .to_owned();
        let (tx, rx) = mpsc::channel();
        let (send, recv) = mpsc::sync_channel(32);
        app(|s| {
            s.worker = Some((tx, recv));
            s.frame = Frame {
                status: tr("Lang_Port_Searching"),
                ..Default::default()
            }
        });
        let handle = h as usize;
        let gen = live::invalidate();
        thread::spawn(move || {
            live::run(port, auto, server, gen, rx, |frame| {
                if send.send(frame).is_ok() {
                    PostMessageW(handle as HWND, UPDATE, 0, 0);
                }
            })
        });
    }
    redraw()
}
fn action(name: &str) {
    unsafe {
        let h = hwnd();
        match name {
            "settings" => {
                shell::fonts();
                settings::open()
            }
            "logs" => logs::open(),
            "folder" => shell::open(&logs::folder().to_string_lossy()),
            "download" => shell::open(&app(|s| s.download.clone())),
            "check" if app(|s| s.checking.is_none()) => {
                let (tx, rx) = mpsc::channel();
                app(|s| {
                    s.checking = Some(rx);
                    s.update = tr("Lang_Update_Checking");
                    s.download.clear()
                });
                let handle = h as usize;
                thread::spawn(move || {
                    let _ = tx.send(update::check());
                    PostMessageW(handle as HWND, CHECK, 0, 0);
                });
                settings::refresh();
            }
            "reset" => {
                if MessageBoxW(
                    settings::hwnd(),
                    wide(&tr("Lang_Reset_Confirm_Message")).as_ptr(),
                    wide(&tr("Lang_Reset_Confirm_Title")).as_ptr(),
                    MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                ) == IDYES
                {
                    let old = app(|s| s.cfg.clone());
                    let mut cfg = config::defaults();
                    for k in ["Language", "WindowLeft", "WindowTop"] {
                        cfg[k] = old[k].clone()
                    }
                    if !sandbox() && !shell::startup(false, false) {
                        return;
                    }
                    app(|s| s.cfg = cfg);
                    settings::sync_theme();
                    shell::hotkeys(h, false);
                    shell::lock(h);
                    shell::tray(h, NIM_MODIFY);
                    save();
                    start(demo())
                }
            }
            "roster" if !demo() && get("CurrentPort").is_number() => app(|s| {
                if let Some((tx, _)) = &s.worker {
                    let _ = tx.send(live::Control::Refresh);
                    s.frame.status = tr("Lang_Status_Refreshing");
                }
            }),
            "roster" | "refresh" => start(false),
            "demo" => start(!demo()),
            "lock" => set("IsLocked", json!(get("IsLocked") != true)),
            "visible" => {
                let hide = app(|s| {
                    s.waiting = false;
                    s.hidden = !s.hidden;
                    s.hidden
                });
                redraw();
                ShowWindow(h, if hide { SW_HIDE } else { SW_SHOWNOACTIVATE });
                shell::tray(h, NIM_MODIFY);
            }
            _ => (),
        }
    }
}
unsafe extern "system" fn wnd(h: HWND, m: u32, a: usize, b: isize) -> isize {
    if a == 0 && matches!(m, WM_MEASUREITEM | WM_DRAWITEM) && shell::draw_menu(h, m, b) {
        return 1;
    }
    if let Some(x) = overlay::message(h, m, a, b) {
        return x;
    }
    match m {
        WM_RBUTTONUP => shell::menu(h),
        WM_LBUTTONDBLCLK => action("settings"),
        WM_KEYDOWN if a == 76 && GetKeyState(VK_CONTROL as i32) < 0 => action("lock"),
        WM_HOTKEY => action(if a == 1 { "lock" } else { "visible" }),
        TRAY => match b as u32 {
            WM_LBUTTONDOWN => app(|s| s.ignore_click = false),
            WM_LBUTTONUP => {
                if !app(|s| std::mem::take(&mut s.ignore_click)) {
                    SetTimer(h, 2, GetDoubleClickTime(), None);
                }
            }
            WM_LBUTTONDBLCLK => {
                KillTimer(h, 2);
                app(|s| s.ignore_click = true);
                action("settings")
            }
            WM_RBUTTONUP => shell::menu(h),
            _ => (),
        },
        WM_TIMER => match a {
            1 if demo() => {
                simulate();
                redraw()
            }
            2 => {
                KillTimer(h, 2);
                action("lock")
            }
            3 => {
                if app(|s| s.waiting) && shell::ts_running() {
                    action("visible")
                }
                if !hidden() {
                    SetWindowPos(
                        h,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                    );
                }
            }
            4 => {
                let (changed, empty) = app(|s| {
                    let n = s.notes.len();
                    s.notes.retain(|n| n.0.elapsed() < Duration::from_secs(3));
                    (n != s.notes.len(), s.notes.is_empty())
                });
                if empty {
                    KillTimer(h, 4);
                }
                if changed {
                    redraw()
                }
            }
            5 => {
                KillTimer(h, 5);
                flush()
            }
            8 => {
                audio::tick();
                if animate() {
                    if app(|s| !s.notes.is_empty() || !s.linger.is_empty()) || !overlay::pulse(h) {
                        overlay::layout(h)
                    }
                } else {
                    KillTimer(h, 8);
                }
            }
            7 => {
                let (expired, empty) = app(|s| {
                    let n = s.linger.len();
                    s.linger
                        .retain(|_, t| t.elapsed() < Duration::from_millis(260));
                    (n != s.linger.len(), s.linger.is_empty())
                });
                if empty {
                    KillTimer(h, 7);
                }
                if expired {
                    redraw()
                }
            }
            6 => {
                KillTimer(h, 6);
                if get("CheckUpdatesOnStartup") == true {
                    action("check")
                }
            }
            _ => (),
        },
        SHOW => {
            if hidden() {
                action("visible")
            }
        }
        UPDATE => {
            let mut dirty = false;
            for _ in 0..32 {
                let Some(f) = app(|s| s.worker.as_ref()?.1.try_recv().ok()) else {
                    break;
                };
                ingest(f);
                dirty = true
            }
            if dirty {
                redraw()
            }
        }
        CHECK => {
            app(|s| {
                if let Some(Ok((msg, url))) = s.checking.take().map(|rx| rx.try_recv()) {
                    s.update = msg;
                    s.download = url;
                }
            });
            settings::refresh();
        }
        WM_ENDSESSION if a != 0 => flush(),
        WM_SETTINGCHANGE | WM_THEMECHANGED => settings::sync_theme(),
        WM_DESTROY => {
            if let Some((tx, _)) = app(|s| s.worker.take()) {
                live::cancel(&tx)
            }
            flush();
            shell::tray(h, NIM_DELETE);
            shell::hotkeys(h, false);
            PostQuitMessage(0)
        }
        _ if m >= 0xc000 && m == app(|s| s.taskbar) => {
            shell::tray(h, NIM_ADD);
        }
        _ => return DefWindowProcW(h, m, a, b),
    }
    0
}
fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let args: Vec<_> = std::env::args().collect();
        let has = |s: &str| args.iter().any(|v| v == s);
        let wait = has("--wait-for-teamspeak");
        let _mutex = CreateMutexW(
            null(),
            0,
            if sandbox() {
                w!("Local\\TS6RustOverlayTest")
            } else {
                w!("Local\\TS6RustOverlay")
            },
        );
        let title = if sandbox() {
            w!("TS6 Speaker Overlay 2.0.1 test")
        } else {
            w!("TS6 Speaker Overlay 2.0.1")
        };
        if !_mutex.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            let other = FindWindowW(CLASS, title);
            if !other.is_null() && !wait {
                PostMessageW(other, SHOW, 0, 0);
            }
            return;
        }
        let mut cfg = if sandbox() {
            config::defaults()
        } else {
            config::load()
        };
        config::language(cfg["Language"].as_str().unwrap_or("zh-CN"));
        if let Some(p) = args
            .windows(2)
            .find(|a| a[0] == "--port")
            .and_then(|a| a[1].parse::<u16>().ok())
            .filter(|p| *p != 0)
        {
            cfg["RemoteAppPort"] = json!(p);
            cfg["AutoDetectRemoteAppPort"] = json!(false);
        }
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            hInstance: instance,
            lpszClassName: CLASS,
            lpfnWndProc: Some(wnd),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            style: CS_DBLCLKS,
            hIcon: LoadIconW(instance, 1 as _),
            ..zeroed()
        };
        if RegisterClassW(&wc) == 0 {
            return;
        }
        let h = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            CLASS,
            title,
            WS_POPUP,
            50,
            50,
            320,
            600,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if h.is_null() {
            return;
        }
        let waiting = wait && !shell::ts_running();
        let taskbar = RegisterWindowMessageW(w!("TaskbarCreated"));
        app(|s| {
            s.cfg = cfg;
            s.h = h;
            s.taskbar = taskbar;
            s.waiting = waiting;
            s.hidden = waiting
        });
        let first = (!sandbox() || has("--test-first-run"))
            && !wait
            && !dir().join("settings.json").exists();
        settings::sync_theme();
        shell::lock(h);
        start(has("--demo"));
        if !waiting {
            ShowWindow(h, SW_SHOWNOACTIVATE);
        }
        if !shell::tray(h, NIM_ADD) {
            set("IsLocked", json!(false));
            if hidden() {
                action("visible")
            }
        }
        let hot = shell::hotkeys(h, get("EnableGlobalHotkeys") == true);
        app(|s| s.hot = hot);
        SetTimer(h, 3, 1500, None);
        if !sandbox() && !demo() {
            SetTimer(h, 6, 800, None);
        }
        log("Starting TS6 Speaker Overlay 2.0.1");
        if first {
            shell::fonts();
            settings::intro();
            if !settings::hwnd().is_null() {
                save();
                flush();
            }
        } else if has("--settings") {
            action("settings")
        }
        let mut msg = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN
                && msg.wParam == VK_ESCAPE as usize
                && logs::escape(msg.hwnd)
            {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
#[cfg(test)]
mod regression {
    use super::*;
    fn row(id: &str, talking: bool) -> Row {
        Row {
            id: id.into(),
            name: id.into(),
            talking,
            ..Default::default()
        }
    }
    fn fixture() -> App {
        let mut s = App {
            cfg: config::defaults(),
            ..Default::default()
        };
        s.frame.rows = vec![row("A", false), row("Z", true), row("B", false)];
        s
    }
    #[test]
    fn limit_keeps_speaker() {
        let mut s = fixture();
        s.cfg["MaxVisibleUsers"] = json!(2);
        let (r, n) = view(&s);
        assert_eq!(n, 1);
        assert_eq!(r[0].name, "A");
        assert_eq!(r[1].name, "Z");
    }
    #[test]
    fn recent_order() {
        let mut s = fixture();
        s.cfg["PrioritizeSpeakers"] = json!(true);
        s.recent.insert("B".into(), Instant::now());
        let (r, _) = view(&s);
        assert_eq!(r[0].name, "Z");
        assert_eq!(r[1].name, "B")
    }
    #[test]
    fn only_talking_lingers() {
        let mut s = fixture();
        s.cfg["ShowOnlyTalking"] = json!(true);
        assert_eq!(view(&s).0.len(), 1);
        s.linger.insert("A".into(), Instant::now());
        assert_eq!(view(&s).0.len(), 2)
    }
    fn snapshot() -> Value {
        json!({"connections":[{"id":6,"clientId":1,"properties":{"uniqueIdentifier":"one"},"clientInfos":[{"id":1,"channelId":10},{"id":2,"channelId":10}]},{"id":7,"clientId":1,"properties":{"uniqueIdentifier":"two"},"clientInfos":[{"id":1,"channelId":15},{"id":2,"channelId":15}]}]})
    }
    #[test]
    fn no_server_crosstalk() {
        let mut r = model::Room::default();
        r.snapshot(&snapshot()).unwrap();
        let mut t = json!({"type":"talkStatusChanged","payload":{"clientId":2,"status":1}});
        assert!(r.event(&t));
        assert!(!r.frame(9).rows.iter().any(|u| u.talking));
        t["connectionId"] = json!(7);
        r.event(&t);
        assert!(!r.frame(9).rows.iter().any(|u| u.talking));
        r.wanted = "two".into();
        assert!(r.frame(9).rows.iter().any(|u| u.talking))
    }
    #[test]
    fn membership_no_duplicate() {
        let mut r = model::Room::default();
        r.snapshot(&snapshot()).unwrap();
        r.event(&json!({"type":"clientMoved","payload":{"connectionId":6,"clientId":3,"clientName":"New","newChannelId":10,"oldChannelId":0}}));
        let f = r.frame(7);
        assert_eq!(f.rows.len(), 3);
        assert_eq!(f.notices.len(), 1);
        assert!(f.notices[0].0);
        r.snapshot(&snapshot()).unwrap();
        assert_eq!(r.frame(7).rows.len(), 3);
        r.event(&json!({"type":"clientMoved","payload":{"connectionId":6,"clientId":3,"newChannelId":11}}));
        let f = r.frame(7);
        assert_eq!(f.notices.len(), 1);
        assert!(!f.notices[0].0);
    }
    #[test]
    fn muted_away() {
        let mut r = model::Room::default();
        r.snapshot(&snapshot()).unwrap();
        r.event(&json!({"type":"clientPropertiesUpdated","payload":{"connectionId":6,"clientId":2,"properties":{"inputMuted":true,"outputMuted":1,"away":"true"}}}));
        assert!(r
            .frame(9)
            .rows
            .iter()
            .any(|u| u.muted && u.output_muted && u.away))
    }
    #[test]
    fn reject_partial() {
        let mut r = model::Room::default();
        r.snapshot(&snapshot()).unwrap();
        assert!(r.snapshot(&json!({"connections":[{"id":1}]})).is_none());
        assert_eq!(r.frame(9).servers.len(), 2);
    }
    #[test]
    fn notification_limit() {
        app(|s| s.cfg = config::defaults());
        ingest(Frame {
            notices: (0..8).map(|i| (true, i.to_string())).collect(),
            ..Default::default()
        });
        assert_eq!(notices().len(), 4);
        assert_eq!(notices()[0].0, "4");
        app(|s| s.cfg["EnableChannelNotifications"] = json!(false));
        ingest(Frame {
            notices: vec![(false, "hidden".into())],
            ..Default::default()
        });
        assert_eq!(notices()[3].0, "7")
    }
    #[test]
    fn settings_roundtrip() {
        let mut cfg = config::defaults();
        cfg["RemoteAppPort"] = json!(16200);
        cfg["Language"] = json!("de-DE");
        config::save(&cfg).unwrap();
        assert_eq!(config::load(), cfg)
    }
}
