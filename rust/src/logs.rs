use crate::{dir, tr, wide};
use std::{
    cell::Cell,
    fs,
    io::Write,
    mem::zeroed,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::Mutex,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetLocalTime},
        UI::{Controls::*, WindowsAndMessaging::*},
    },
};
pub fn folder() -> PathBuf {
    let d = dir().join("logs");
    let _ = fs::create_dir_all(&d);
    d
}
fn files() -> Vec<PathBuf> {
    let mut files: Vec<_> = fs::read_dir(folder())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            e.file_type().is_ok_and(|t| t.is_file())
                && e.file_name()
                    .to_str()
                    .is_some_and(|s| s.starts_with("app-") && s.ends_with(".log"))
        })
        .map(|e| e.path())
        .collect();
    files.sort_unstable();
    files.reverse();
    files
}
pub fn log(msg: &str) {
    static LOCK: Mutex<()> = Mutex::new(());
    let _lock = LOCK.lock().unwrap();
    let mut t: SYSTEMTIME = unsafe { zeroed() };
    unsafe { GetLocalTime(&mut t) };
    let date = format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay);
    let root = folder();
    let text = if msg.to_lowercase().contains("apikey") {
        "[redacted]"
    } else {
        msg
    };
    for i in 0..1000 {
        let p = root.join(format!("app-{date}.{i:03}.log"));
        let meta = fs::metadata(&p);
        if meta.is_ok_and(|m| m.len() > 3 * 1024 * 1024) {
            continue;
        }
        let fresh = !p.exists();
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&p) {
            let _ = writeln!(
                f,
                "{date}T{:02}:{:02}:{:02}  {}",
                t.wHour,
                t.wMinute,
                t.wSecond,
                text.replace(['\r', '\n'], " ")
            );
            if fresh {
                for path in files().into_iter().skip(30) {
                    let _ = fs::remove_file(path);
                }
            }
        }
        break;
    }
}
thread_local! {static WIN:Cell<HWND>=const{Cell::new(null_mut())};}
pub unsafe fn escape(child: HWND) -> bool {
    let h = WIN.get();
    if !h.is_null() && (h == child || IsChild(h, child) != 0) {
        DestroyWindow(h);
        true
    } else {
        false
    }
}
unsafe fn fill(h: HWND) {
    let errors = SendMessageW(GetDlgItem(h, 2), BM_GETCHECK, 0, 0) != 0;
    let mut buf = [0u16; 256];
    let n = GetWindowTextW(GetDlgItem(h, 1), buf.as_mut_ptr(), 256);
    let q = String::from_utf16_lossy(&buf[..n as usize]).to_lowercase();
    let mut lines = vec![];
    for file in files().into_iter().take(5) {
        if let Ok(s) = fs::read_to_string(file) {
            for line in s.lines().rev() {
                if (!errors || line.contains("ERROR")) && line.to_lowercase().contains(&q) {
                    lines.push(line.to_owned())
                }
                if lines.len() >= 500 {
                    break;
                }
            }
        }
        if lines.len() >= 500 {
            break;
        }
    }
    let content = if lines.is_empty() {
        tr("Lang_LogViewer_Empty")
    } else {
        lines.join("\r\n")
    };
    SetWindowTextW(GetDlgItem(h, 5), wide(&content).as_ptr());
    SetWindowTextW(
        GetDlgItem(h, 6),
        wide(&tr("Lang_LogViewer_Count").replace("{0}", &lines.len().to_string())).as_ptr(),
    );
}
unsafe extern "system" fn proc(h: HWND, m: u32, a: usize, b: isize) -> isize {
    match m {
        WM_COMMAND => match a & 65535 {
            1 if a >> 16 == EN_CHANGE as usize => fill(h),
            2 | 3 => fill(h),
            4 => {
                let edit = GetDlgItem(h, 5);
                SendMessageW(edit, EM_SETSEL, 0, -1);
                SendMessageW(edit, WM_COPY, 0, 0);
                SetWindowTextW(
                    GetDlgItem(h, 4),
                    wide(&tr("Lang_LogViewer_Copied")).as_ptr(),
                );
                SetTimer(h, 1, 1200, None);
            }
            _ => (),
        },
        WM_TIMER => {
            KillTimer(h, 1);
            SetWindowTextW(GetDlgItem(h, 4), wide(&tr("Lang_LogViewer_Copy")).as_ptr());
        }
        WM_DESTROY => WIN.set(null_mut()),
        _ => return DefWindowProcW(h, m, a, b),
    }
    0
}
pub unsafe fn open() {
    if !WIN.get().is_null() {
        ShowWindow(WIN.get(), SW_RESTORE);
        SetForegroundWindow(WIN.get());
        return;
    }
    let inst = GetModuleHandleW(null());
    let class = w!("TS6RustLogs");
    let wc = WNDCLASSW {
        lpszClassName: class,
        lpfnWndProc: Some(proc),
        hInstance: inst,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: (COLOR_BTNFACE + 1) as _,
        ..zeroed()
    };
    RegisterClassW(&wc);
    let h = CreateWindowExW(
        0,
        class,
        wide(&tr("Lang_LogViewer_Title")).as_ptr(),
        WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        780,
        530,
        null_mut(),
        null_mut(),
        inst,
        null(),
    );
    if h.is_null() {
        return;
    }
    WIN.set(h);
    for (id, cls, key, x, y, w, ht, flags) in [
        (
            1,
            w!("EDIT"),
            "",
            15,
            15,
            265,
            30,
            WS_BORDER | ES_AUTOHSCROLL as u32,
        ),
        (
            2,
            w!("BUTTON"),
            "Lang_LogViewer_Errors",
            295,
            15,
            170,
            30,
            BS_AUTOCHECKBOX as u32,
        ),
        (
            3,
            w!("BUTTON"),
            "Lang_LogViewer_Refresh",
            475,
            15,
            130,
            30,
            0,
        ),
        (4, w!("BUTTON"), "Lang_LogViewer_Copy", 616, 15, 130, 30, 0),
        (
            5,
            w!("EDIT"),
            "",
            15,
            56,
            729,
            365,
            WS_BORDER | WS_VSCROLL | (ES_READONLY | ES_MULTILINE | ES_AUTOVSCROLL) as u32,
        ),
        (6, w!("STATIC"), "", 15, 437, 722, 28, 0),
    ] {
        let child = CreateWindowExW(
            0,
            cls,
            wide(&tr(key)).as_ptr(),
            WS_CHILD | WS_VISIBLE | flags,
            x,
            y,
            w,
            ht,
            h,
            id as _,
            inst,
            null(),
        );
        SendMessageW(
            child,
            WM_SETFONT,
            GetStockObject(DEFAULT_GUI_FONT) as usize,
            0,
        );
        if id == 1 {
            SendMessageW(
                child,
                EM_SETCUEBANNER,
                1,
                wide(&tr("Lang_LogViewer_Search")).as_ptr() as isize,
            );
        }
    }
    fill(h);
    ShowWindow(h, SW_SHOW);
}
