use crate::{action, get, set, tr, wide};
use serde_json::json;
use std::{
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Diagnostics::ToolHelp::*, LibraryLoader::GetModuleHandleW, Registry::*},
        UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};
pub unsafe fn startup(enabled: bool, wait: bool) -> bool {
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = w!("TS6 Speaker Overlay Rust");
    if !enabled && !wait {
        return matches!(
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name),
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND
        );
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let cmd = wide(&format!(
        "\"{}\"{}",
        exe.display(),
        if wait { " --wait-for-teamspeak" } else { "" }
    ));
    RegSetKeyValueW(
        HKEY_CURRENT_USER,
        key,
        name,
        REG_SZ,
        cmd.as_ptr().cast(),
        (cmd.len() * 2) as u32,
    ) == 0
}
pub unsafe fn ts_running() -> bool {
    let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if snap == INVALID_HANDLE_VALUE {
        return false;
    }
    let mut p: PROCESSENTRY32W = zeroed();
    p.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    let mut ok = Process32FirstW(snap, &mut p);
    let mut found = false;
    while ok != 0 {
        let len = p.szExeFile.iter().position(|x| *x == 0).unwrap_or(260);
        if len == 13
            && String::from_utf16_lossy(&p.szExeFile[..len]).eq_ignore_ascii_case("TeamSpeak.exe")
        {
            found = true;
            break;
        }
        ok = Process32NextW(snap, &mut p);
    }
    CloseHandle(snap);
    found
}
pub unsafe fn fonts() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                for face in ["Regular", "Semibold"] {
                    let path = parent.join(format!("fonts/MiSans-{face}.ttf"));
                    AddFontResourceExW(wide(&path.to_string_lossy()).as_ptr(), FR_PRIVATE, null());
                }
            }
        }
    });
}
pub unsafe fn open(path: &str) {
    if path.is_empty() {
        return;
    }
    if (ShellExecuteW(
        null_mut(),
        w!("open"),
        wide(path).as_ptr(),
        null(),
        null(),
        SW_SHOWNORMAL,
    ) as isize)
        <= 32
    {
        crate::log("ERROR shell open failed");
    }
}
pub unsafe fn hotkeys(h: HWND, enabled: bool) -> bool {
    for id in 1..=2 {
        UnregisterHotKey(h, id);
    }
    if enabled {
        for (id, key) in [(1, b'L'), (2, b'H')] {
            if RegisterHotKey(h, id, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, key as u32) == 0 {
                UnregisterHotKey(h, 1);
                crate::log("ERROR hotkey registration conflict");
                return false;
            }
        }
    }
    true
}
pub unsafe fn lock(h: HWND) {
    let mask = WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
    let style = GetWindowLongW(h, GWL_EXSTYLE) as u32;
    SetWindowLongW(
        h,
        GWL_EXSTYLE,
        if get("IsLocked") == true {
            style | mask
        } else {
            style & !mask
        } as i32,
    );
    SetWindowPos(
        h,
        HWND_TOPMOST,
        0,
        0,
        0,
        0,
        SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
    );
}
pub unsafe fn tray(h: HWND, op: u32) -> bool {
    let mut n: NOTIFYICONDATAW = zeroed();
    n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = h;
    n.uID = 1;
    n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    n.uCallbackMessage = crate::TRAY;
    n.hIcon = LoadIconW(GetModuleHandleW(null()), 1 as *const u16);
    if n.hIcon.is_null() {
        n.hIcon = LoadIconW(null_mut(), IDI_APPLICATION)
    }
    let state = tr(if crate::hidden() {
        "Lang_Tray_StatusHidden"
    } else if get("IsLocked") == true {
        "Lang_Tray_StatusLocked"
    } else {
        "Lang_Tray_StatusUnlocked"
    });
    let tip = wide(&format!("TS6 Speaker Overlay 2.0.0 · {state}"));
    let len = tip.len().min(127);
    n.szTip[..len].copy_from_slice(&tip[..len]);
    Shell_NotifyIconW(op, &n) != 0
}
fn items() -> Vec<(usize, String)> {
    let locked = get("IsLocked") == true;
    vec![
        (9, "TS6 Speaker Overlay   ·   2.0.0".into()),
        (10, get("Status").as_str().unwrap_or("").to_owned()),
        (1, tr("Lang_Tray_Settings")),
        (
            4,
            tr(if crate::hidden() {
                "Lang_Tray_Show"
            } else {
                "Lang_Tray_Hide"
            }),
        ),
        (
            5,
            tr(if locked {
                "Lang_Tray_Unlock"
            } else {
                "Lang_Tray_Lock"
            }),
        ),
        (6, tr("Lang_ShowOnlyTalking")),
        (2, tr("Lang_Tray_Refresh")),
        (7, crate::demo_label()),
        (11, "Language / 语言".into()),
        (3, tr("Lang_Tray_OpenLogs")),
        (8, tr("Lang_Tray_Exit")),
    ]
}
pub unsafe fn draw_menu(h: HWND, m: u32, b: isize) -> bool {
    use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_SELECTED};
    if b == 0 {
        return false;
    }
    let scale = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(h) as f32 / 96.;
    let p = |x: i32| (x as f32 * scale).round() as i32;
    if m == WM_MEASUREITEM {
        let d = &mut *(b as *mut MEASUREITEMSTRUCT);
        d.itemWidth = p(266) as u32;
        d.itemHeight = p(match d.itemID {
            9 => 43,
            10 => 34,
            1 | 8 => 44,
            _ => 35,
        }) as u32;
        return true;
    }
    let d = &*(b as *const DRAWITEMSTRUCT);
    let dc = d.hDC;
    let r = d.rcItem;
    let id = d.itemID as usize;
    let hot = d.itemState & ODS_SELECTED != 0;
    let (_, title) = items().into_iter().find(|x| x.0 == id).unwrap_or_default();
    let fill = |r: &RECT, col: u32| {
        let brush = CreateSolidBrush(crate::settings::palette(col).swap_bytes() >> 8);
        FillRect(dc, r, brush);
        DeleteObject(brush);
    };
    fill(
        &r,
        if hot {
            0x384354
        } else if id >= 9 && id <= 10 {
            0x202633
        } else {
            0x252a35
        },
    );
    if id == 1 || id == 8 {
        fill(
            &RECT {
                bottom: r.top + 1,
                ..r
            },
            0x424957,
        )
    }
    SetBkMode(dc, TRANSPARENT as i32);
    let label = |face: &str, text: &str, x: i32, size: i32, color: u32| {
        let font = CreateFontW(
            -p(size),
            0,
            0,
            0,
            if id == 9 { 600 } else { 400 },
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide(face).as_ptr(),
        );
        let old = SelectObject(dc, font);
        SetTextColor(dc, crate::settings::palette(color).swap_bytes() >> 8);
        let mut bounds = RECT {
            left: r.left + p(x),
            right: r.right - p(10),
            ..r
        };
        DrawTextW(
            dc,
            wide(text).as_ptr(),
            -1,
            &mut bounds,
            DT_NOPREFIX | DT_END_ELLIPSIS | DT_SINGLELINE | DT_VCENTER,
        );
        SelectObject(dc, old);
        DeleteObject(font);
    };
    let icon = match id {
        1 => "\u{e713}",
        2 => "\u{e72c}",
        3 => "\u{e8b7}",
        4 => {
            if crate::hidden() {
                "\u{e7b3}"
            } else {
                "\u{ed1a}"
            }
        }
        5 => {
            if get("IsLocked") == true {
                "\u{e785}"
            } else {
                "\u{e72e}"
            }
        }
        6 => "\u{e720}",
        7 => "\u{e768}",
        8 => "\u{e7e8}",
        11 => "\u{e774}",
        _ => "\u{e915}",
    };
    let tint = match id {
        8 => 0xff9696,
        10 if get("CurrentPort").is_number() => 0x5fdfb8,
        10 => 0xffc674,
        _ => 0x6dcfff,
    };
    if id == 9 {
        DrawIconEx(
            dc,
            r.left + p(12),
            r.top + p(10),
            LoadIconW(GetModuleHandleW(null()), 1 as _),
            p(23),
            p(23),
            0,
            null_mut(),
            DI_NORMAL,
        );
    } else {
        label("Segoe MDL2 Assets", icon, 16, 15, tint)
    }
    label(
        "Microsoft YaHei UI",
        &title,
        45,
        if id == 10 { 12 } else { 14 },
        if matches!(id, 1 | 8 | 10) {
            tint
        } else {
            0xf1f4fa
        },
    );
    if (id == 6 && get("ShowOnlyTalking") == true) || (id == 7 && crate::demo()) {
        label("Segoe MDL2 Assets", "\u{e73e}", 241, 14, 0x62dcb8)
    }
    true
}
pub unsafe fn menu(h: HWND) {
    let m = CreatePopupMenu();
    let mut pt = zeroed();
    GetCursorPos(&mut pt);
    for (id, _) in items() {
        AppendMenuW(
            m,
            MF_OWNERDRAW | if id == 9 || id == 10 { MF_DISABLED } else { 0 },
            id,
            id as *const u16,
        );
    }
    SetForegroundWindow(h);
    let choice = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, h, null());
    DestroyMenu(m);
    PostMessageW(h, WM_NULL, 0, 0);
    match choice {
        1 | 11 => action("settings"),
        2 => action("refresh"),
        3 => action("folder"),
        4 => action("visible"),
        5 => action("lock"),
        6 => set("ShowOnlyTalking", json!(get("ShowOnlyTalking") != true)),
        7 => action("demo"),
        8 => {
            DestroyWindow(h);
        }
        _ => (),
    }
}
