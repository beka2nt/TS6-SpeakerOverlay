//! Per-pixel alpha overlay. All native objects live on the UI thread.
use crate::{get, tr};
use std::{
    cell::{Cell, RefCell},
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Gdi::*, GdiPlus::*},
    UI::{HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
pub(crate) mod paint;
use paint::draw;
pub use paint::pulse;

fn num(key: &str, d: f32) -> f32 {
    get(key).as_f64().map(|v| v as f32).unwrap_or(d)
}
fn flag(key: &str) -> bool {
    get(key) == true
}
unsafe fn dpi(h: HWND) -> f32 {
    (GetDpiForWindow(h) as f32 / 96.).clamp(1., 5.)
}
unsafe fn area(p: POINT) -> RECT {
    let mut info: MONITORINFO = zeroed();
    info.cbSize = size_of::<MONITORINFO>() as _;
    if GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut info) != 0 {
        return info.rcWork;
    }
    RECT {
        left: 0,
        top: 0,
        right: GetSystemMetrics(SM_CXSCREEN).max(320),
        bottom: GetSystemMetrics(SM_CYSCREEN).max(600),
    }
}
fn preset(index: i32) -> Option<(i32, i32)> {
    [
        (0, 0),
        (1, 0),
        (2, 0),
        (0, 1),
        (2, 1),
        (0, 2),
        (1, 2),
        (2, 2),
    ]
    .get(index as usize)
    .copied()
}
fn anchor(first: i32, last: i32, size: i32, gap: i32, align: i32) -> i32 {
    match align {
        0 => first + gap,
        2 => last - gap - size,
        _ => first + (last - first - size) / 2,
    }
}
fn snap(v: i32, lo: i32, hi: i32, limit: i32) -> i32 {
    let target = if (v - lo).abs() <= (v - hi).abs() {
        lo
    } else {
        hi
    };
    if (v - target).abs() <= limit {
        target
    } else {
        v
    }
}
fn gap(scale: f32) -> i32 {
    (scale * num("ScreenEdgeGap", 16.).clamp(0., 80.)).round() as i32
}
#[derive(Clone, Copy)]
struct Drag {
    start: POINT,
    cursor: POINT,
    origin: POINT,
    shift: bool,
    axis: Option<bool>,
    started: bool,
}
impl Drag {
    fn step(&mut self, p: POINT, actual: POINT, shift: bool, limit: i32) -> POINT {
        if self.shift != shift {
            self.shift = shift;
            self.axis = None;
            self.cursor = p;
            self.origin = actual;
            return actual;
        }
        if !self.started {
            if ((p.x - self.start.x) as f32).hypot((p.y - self.start.y) as f32) < limit as f32 {
                return actual;
            }
            self.started = true;
        }
        let (mut dx, mut dy) = (p.x - self.cursor.x, p.y - self.cursor.y);
        if shift {
            if self.axis.is_none() && dx.abs().max(dy.abs()) < limit {
                return actual;
            }
            if *self.axis.get_or_insert(dx.abs() >= dy.abs()) {
                dy = 0
            } else {
                dx = 0
            }
        }
        POINT {
            x: self.origin.x + dx,
            y: self.origin.y + dy,
        }
    }
}
thread_local! {
 static DRAG:Cell<Option<Drag>>=const{Cell::new(None)};
 static BUSY:Cell<bool>=const{Cell::new(false)};
}
unsafe fn shift() -> bool {
    GetAsyncKeyState(VK_SHIFT as i32) < 0
}
unsafe fn tick(h: HWND) {
    let Some(mut drag) = DRAG.get() else { return };
    let mut p = zeroed();
    let mut r: RECT = zeroed();
    if GetCursorPos(&mut p) == 0 || GetWindowRect(h, &mut r) == 0 {
        return;
    }
    let scale = dpi(h);
    let actual = POINT {
        x: r.left,
        y: r.top,
    };
    let mut pos = drag.step(p, actual, shift(), (4. * scale).round() as _);
    DRAG.set(Some(drag));
    if pos.x == actual.x && pos.y == actual.y {
        return;
    }
    if get("SnapToScreenEdges") != false {
        let a = area(p);
        let margin = gap(scale);
        let limit = (12. * scale).round() as i32;
        if pos.x != actual.x {
            pos.x = snap(
                pos.x,
                a.left + margin,
                a.right - margin - (r.right - r.left),
                limit,
            )
        }
        if pos.y != actual.y {
            pos.y = snap(
                pos.y,
                a.top + margin,
                a.bottom - margin - (r.bottom - r.top),
                limit,
            )
        }
    }
    SetWindowPos(
        h,
        null_mut(),
        pos.x,
        pos.y,
        0,
        0,
        SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE,
    );
}
unsafe fn end(h: HWND) {
    let Some(drag) = DRAG.take() else { return };
    KillTimer(h, 101);
    if GetCapture() == h {
        ReleaseCapture();
    }
    let mut r = zeroed();
    if drag.started && GetWindowRect(h, &mut r) != 0 {
        crate::place(r.left, r.top)
    }
    layout(h);
}
pub unsafe fn message(h: HWND, msg: u32, a: usize, _b: isize) -> Option<isize> {
    match msg {
        WM_LBUTTONDOWN if !flag("IsLocked") => {
            let mut p = zeroed();
            let mut r = zeroed();
            if GetCursorPos(&mut p) != 0 && GetWindowRect(h, &mut r) != 0 {
                SetCapture(h);
                DRAG.set(Some(Drag {
                    start: p,
                    cursor: p,
                    origin: POINT {
                        x: r.left,
                        y: r.top,
                    },
                    shift: shift(),
                    axis: None,
                    started: false,
                }));
                SetTimer(h, 101, 16, None);
                layout(h)
            }
        }
        WM_TIMER if a == 101 => tick(h),
        WM_MOUSEMOVE if DRAG.get().is_some() => tick(h),
        WM_LBUTTONUP if DRAG.get().is_some() => {
            tick(h);
            end(h)
        }
        WM_CAPTURECHANGED | WM_CANCELMODE if DRAG.get().is_some() => end(h),
        WM_DPICHANGED | WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
            layout(h);
            return None;
        }
        WM_ERASEBKGND => return Some(1),
        WM_PAINT => {
            ValidateRect(h, null());
        }
        WM_DESTROY => {
            paint::shutdown();
            return None;
        }
        _ => return None,
    }
    Some(0)
}
pub unsafe fn layout(h: HWND) {
    if BUSY.replace(true) {
        return;
    }
    // Changing monitors can synchronously re-enter the window procedure.
    let before = dpi(h);
    render(h, before);
    let after = dpi(h);
    if before != after {
        render(h, after)
    }
    BUSY.set(false);
}
unsafe fn render(h: HWND, d: f32) {
    let mut point = POINT {
        x: num("WindowLeft", 50.).clamp(-100000., 100000.) as i32,
        y: num("WindowTop", 50.).clamp(-100000., 100000.) as i32,
    };
    let mut r = zeroed();
    if DRAG.get().is_some() && GetWindowRect(h, &mut r) != 0 {
        point = POINT {
            x: r.left,
            y: r.top,
        }
    }
    let work = area(point);
    let margin = gap(d);
    let aw = (work.right - work.left).max(1);
    let ah = (work.bottom - work.top).max(1);
    let s = (d * num("UiScale", 1.).clamp(0.5, 3.))
        .min(aw as f32 / 320.)
        .min(8.);
    let w = (320. * s).round().max(1.) as i32;
    let height = ((600. * s).round() as i32)
        .min((ah - 2 * margin).max(ah / 2))
        .max(1);
    if DRAG.get().is_none() {
        if let Some((ax, ay)) = preset(num("PositionPreset", -1.) as i32) {
            point.x = anchor(work.left, work.right, w, margin, ax);
            point.y = anchor(work.top, work.bottom, height, margin, ay);
        }
        let vx = (48. * d) as i32;
        point.x = point
            .x
            .clamp(work.left - w + vx.min(w), work.right - vx.min(w));
        point.y = point.y.clamp(
            work.top - height + vx.min(height),
            work.bottom - vx.min(height),
        );
    }
    draw(h, point, w, height, s);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presets_and_snap() {
        assert_eq!(preset(6), Some((1, 2)));
        assert_eq!(preset(-1), None);
        assert_eq!(anchor(-1920, 0, 320, 16, 2), -336);
        assert_eq!(snap(-324, -1904, -336, 12), -336);
        assert_eq!(snap(-323, -1904, -336, 12), -323);
    }
    #[test]
    fn shift_rebases_at_actual_position() {
        let p = |x, y| POINT { x, y };
        let mut drag = Drag {
            start: p(0, 0),
            cursor: p(0, 0),
            origin: p(10, 10),
            shift: true,
            axis: None,
            started: false,
        };
        assert_eq!(drag.step(p(3, 0), p(10, 10), true, 4).x, 10);
        assert_eq!(drag.step(p(8, 3), p(10, 10), true, 4).y, 10);
        assert_eq!(drag.step(p(8, 50), p(16, 10), false, 4).x, 16);
        assert_eq!(drag.step(p(9, 51), p(16, 10), false, 4).y, 11);
    }
}
