//! UI-thread only. Painting reads a snapshot of each preference; dispatch runs
//! after releasing the view borrow so nested native dialogs can pump messages.
use crate::{action, get, set, tr};
use serde_json::{json, Value};
use std::{
    cell::{Cell, RefCell},
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::Dialogs::*, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};
thread_local! {static START:Cell<Option<std::time::Instant>>=const{Cell::new(None)};}
pub(crate) unsafe fn vector(dc: HDC, f: impl FnOnce(*mut GpGraphics)) {
    crate::overlay::paint::init();
    let mut p = [POINT { x: 0, y: 0 }, POINT { x: 960, y: 720 }];
    LPtoDP(dc, p.as_mut_ptr(), 2);
    let save = SaveDC(dc);
    SetMapMode(dc, MM_TEXT);
    let mut g = null_mut();
    if GdipCreateFromHDC(dc, &mut g) == 0 {
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipScaleWorldTransform(
            g,
            p[1].x as f32 / 960.,
            p[1].y as f32 / 720.,
            MatrixOrderAppend,
        );
        f(g);
        GdipDeleteGraphics(g);
    }
    RestoreDC(dc, save);
}
unsafe fn symbol(dc: HDC, x: i32, y: i32, i: usize, c: u32) {
    vector(dc, |g| {
        let mut pen = null_mut();
        GdipCreatePen1(0xff000000 | palette(c), 1.65, UnitPixel, &mut pen);
        let at = |a: i32, b: i32| (x + a, y + b);
        let line = |ax, ay, bx, by| {
            let (a, b) = at(ax, ay);
            let (u, v) = at(bx, by);
            GdipDrawLineI(g, pen, a, b, u, v);
        };
        let ring = |a: i32, b: i32, d: i32| {
            GdipDrawEllipseI(g, pen, x + a, y + b, d, d);
        };
        match i {
            0 => {
                GdipDrawRectangleI(g, pen, x + 1, y + 3, 18, 14);
                for (j, h) in [(6, 4), (10, 8), (14, 6)] {
                    line(j, 10 - h / 2, j, 10 + h / 2)
                }
            }
            1 => {
                ring(1, 7, 8);
                ring(11, 5, 8);
                line(6, 11, 14, 9)
            }
            2 => {
                GdipDrawArcI(g, pen, x + 4, y + 2, 12, 12, 180., 180.);
                line(4, 8, 3, 15);
                line(16, 8, 17, 15);
                line(2, 15, 18, 15);
                line(8, 18, 12, 18)
            }
            3 => {
                for (a, b) in [(6, 5), (14, 10), (8, 15)] {
                    line(1, b, a - 2, b);
                    line(a + 2, b, 19, b);
                    ring(a - 2, b - 2, 4)
                }
            }
            _ => {
                ring(1, 1, 18);
                line(10, 9, 10, 15);
                line(10, 5, 10, 7)
            }
        }
        GdipDeletePen(pen);
    })
}
thread_local! {static LIGHT:Cell<bool>=const{Cell::new(false)};}
pub unsafe fn sync_theme() {
    use windows_sys::Win32::System::Registry::*;
    let mut n = 1u32;
    let mut size = 4;
    let light = match string("Theme").as_str() {
        "dark" => false,
        "light" => true,
        _ => {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                w!("AppsUseLightTheme"),
                RRF_RT_REG_DWORD,
                null_mut(),
                (&mut n as *mut u32).cast(),
                &mut size,
            );
            n != 0
        }
    };
    LIGHT.set(light);
    let win = hwnd();
    if !win.is_null() {
        let dark = (!light) as i32;
        windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(
            win,
            20,
            (&dark as *const i32).cast(),
            4,
        );
        refresh();
    }
}
pub fn palette(c: u32) -> u32 {
    if !LIGHT.get() {
        return c;
    }
    match c {
        INK | 0xf1f4fa => 0x192436,
        SOFT => 0x53647a,
        GREEN | 0x6dcfff | 0x62dcb8 => 0x006fa7,
        MINT | 0x242a35 => 0xeff3f8,
        LINE | 0x424957 => 0xd6deea,
        BACK | PANEL | 0x252a35 => 0xffffff,
        0x191e28 | 0x202633 => 0xf5f7fb,
        0x303744 | 0x354253 | 0x30465a | 0x384354 => 0xd6edff,
        0x151922 => 0xeaf0f6,
        0x102032 => WHITE,
        0x83d9ff => 0x075e91,
        0x343d4b => 0xdfe7f1,
        0x535d6d => 0xacbaca,
        0xff9696 => 0xb42d46,
        0x5fdfb8 => 0x087650,
        0xffc674 => 0x985700,
        0x503b25 => 0xffefca,
        0x10131a => 0xc7d2df,
        _ => c,
    }
}
const INK: u32 = 0xf1f3f8;
const SOFT: u32 = 0xaab3c5;
const GREEN: u32 = 0x5bc9fa;
const MINT: u32 = 0x292f3b;
const LINE: u32 = 0x383f4c;
const PANEL: u32 = 0x202531;
const BACK: u32 = 0x1c202a;
const WHITE: u32 = 0xffffff;
const LANG: [(&str, &str); 7] = [
    ("zh-CN", "简体中文"),
    ("en-US", "English"),
    ("ko-KR", "한국어"),
    ("de-DE", "Deutsch"),
    ("es-ES", "Español"),
    ("fr-FR", "Français"),
    ("ru-RU", "Русский"),
];
const NAV: [&str; 5] = [
    "Settings_Display",
    "Settings_Connection",
    "Settings_Notifications",
    "Settings_Application",
    "Settings_About",
];
fn l(s: &str) -> String {
    tr(&format!("Lang_{s}"))
}
fn string(k: &str) -> String {
    get(k).as_str().unwrap_or_default().to_owned()
}
fn number(k: &str) -> f64 {
    get(k).as_f64().unwrap_or_default()
}
fn yes(k: &str) -> bool {
    get(k) == true
}
fn color() -> u32 {
    u32::from_str_radix(string("TalkingColor").trim_start_matches('#'), 16).unwrap_or(0x19b889)
        & 0xffffff
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn bgr(c: u32) -> u32 {
    c.swap_bytes() >> 8
}
fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
fn inside(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}
type Key = &'static str;
#[derive(Clone)]
enum Cmd {
    Guide(usize),
    Page(usize),
    Advanced,
    Run(Key),
    Change(Key, Value),
    Popup(Key),
    More(i32),
    Close,
    Custom(Key),
    Apply,
    Slider(Key, i32, i32, i32, i32, i32, i32),
    Scroll(i32, i32),
}
#[derive(Default)]
struct View {
    guide: Option<usize>,
    page: usize,
    advanced: [bool; 5],
    offset: i32,
    limit: i32,
    mouse: (i32, i32),
    targets: Vec<(RECT, Cmd)>,
    drag: Option<Cmd>,
    popup: Key,
    start: i32,
    query: String,
    fonts: Vec<String>,
}
thread_local! {
static WINDOW:Cell<HWND>=const{Cell::new(null_mut())};
static STATE:RefCell<View>=RefCell::default();
}
pub fn hwnd() -> HWND {
    WINDOW.with(Cell::get)
}
fn view<T>(f: impl FnOnce(&mut View) -> T) -> T {
    STATE.with(|s| f(&mut s.borrow_mut()))
}
pub unsafe fn refresh() {
    if !hwnd().is_null() {
        InvalidateRect(hwnd(), null(), 0);
    }
}
unsafe fn metrics(h: HWND) -> (i32, i32) {
    let mut r = zeroed();
    GetClientRect(h, &mut r);
    (r.right.max(1), r.bottom.max(1))
}
unsafe fn font(face: &str, size: i32, weight: i32) -> HFONT {
    CreateFontW(
        -size,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        0,
        0,
        CLEARTYPE_QUALITY as u32,
        0,
        wide(face).as_ptr(),
    )
}
struct Canvas<'a> {
    dc: HDC,
    v: &'a mut View,
    face: Key,
    y: i32,
    w: i32,
}
impl Canvas<'_> {
    unsafe fn block(&self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) {
        let c = palette(c);
        if w <= 0 || h <= 0 {
            return;
        }
        if r > 0 {
            vector(self.dc, |g| {
                crate::overlay::paint::Canvas(g).round(x, y, w, h, r, 0xff000000 | c)
            });
            return;
        }
        let b = CreateSolidBrush(bgr(c));
        let old = SelectObject(self.dc, b);
        let pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
        RoundRect(self.dc, x, y, x + w + 1, y + h + 1, r * 2, r * 2);
        SelectObject(self.dc, pen);
        SelectObject(self.dc, old);
        DeleteObject(b);
    }
    unsafe fn text(
        &self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        s: &str,
        size: i32,
        col: u32,
        align: u32,
        face: &str,
    ) {
        let f = font(face, size, if size > 15 { 600 } else { 400 });
        let old = SelectObject(self.dc, f);
        SetTextColor(self.dc, bgr(palette(col)));
        let mut r = rect(x, y, w, h);
        let mode = if align == DT_WORDBREAK {
            DT_WORDBREAK
        } else {
            align | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS
        };
        DrawTextW(self.dc, wide(s).as_ptr(), -1, &mut r, mode | DT_NOPREFIX);
        SelectObject(self.dc, old);
        DeleteObject(f);
    }
    unsafe fn label(&self, x: i32, y: i32, w: i32, h: i32, s: &str, size: i32, col: u32) {
        self.text(x, y, w, h, s, size, col, 0, self.face)
    }
    unsafe fn center(&self, x: i32, y: i32, w: i32, h: i32, s: &str, col: u32) {
        self.text(x, y, w, h, s, 14, col, DT_CENTER, self.face)
    }
    fn hit(&mut self, x: i32, y: i32, w: i32, h: i32, cmd: Cmd) -> bool {
        let r = rect(x, y, w, h);
        self.v.targets.push((r, cmd));
        inside(&r, self.v.mouse.0, self.v.mouse.1)
    }
    unsafe fn button(&mut self, x: i32, y: i32, w: i32, h: i32, s: &str, primary: bool, cmd: Cmd) {
        let hot = self.hit(x, y, w, h, cmd);
        self.block(
            x,
            y,
            w,
            h,
            7,
            match (primary, hot) {
                (true, true) => 0x83d9ff,
                (true, false) => GREEN,
                (false, true) => 0x343d4b,
                _ => MINT,
            },
        );
        self.center(x + 4, y, w - 8, h, s, if primary { 0x102032 } else { INK });
    }
    unsafe fn title(&mut self, s: &str) {
        self.label(216, self.y, self.w, 32, &l(s), 17, INK);
        self.y += 38
    }
    unsafe fn hint(&mut self, s: &str) {
        let mut r = rect(216, self.y, self.w, 1);
        let f = font(self.face, 13, 400);
        let old = SelectObject(self.dc, f);
        DrawTextW(
            self.dc,
            wide(s).as_ptr(),
            -1,
            &mut r,
            DT_NOPREFIX | DT_WORDBREAK | DT_CALCRECT,
        );
        SelectObject(self.dc, old);
        DeleteObject(f);
        self.text(
            216,
            self.y,
            self.w,
            r.bottom - r.top + 3,
            s,
            13,
            SOFT,
            DT_WORDBREAK,
            self.face,
        );
        self.y = r.bottom + 14;
    }
    unsafe fn toggle(&mut self, k: Key, t: &str) {
        let on = yes(k);
        let y = self.y;
        let hot = self.hit(210, y, self.w + 12, 40, Cmd::Change(k, json!(!on)));
        if hot {
            self.block(210, y, self.w + 12, 40, 6, 0x242a35)
        }
        self.label(216, y, self.w - 56, 40, &l(t), 14, INK);
        let x = 216 + self.w - 40;
        self.block(x, y + 9, 40, 22, 11, if on { GREEN } else { 0x535d6d });
        self.block(x + if on { 21 } else { 3 }, y + 12, 16, 16, 8, WHITE);
        self.y += 42
    }
    unsafe fn slider(&mut self, k: Key, t: &str, min: i32, max: i32, step: i32, scale: i32) {
        let v = (number(k) * scale as f64).round() as i32;
        let s = if scale == 100 {
            format!("{v}%")
        } else if k == "MaxVisibleUsers" && v == 0 {
            l("MaxUsers_Unlimited")
        } else {
            v.to_string()
        };
        let y = self.y;
        self.label(216, y, self.w - 120, 28, &l(t), 14, INK);
        if k == "FontSize" {
            self.button(216 + self.w - 58, y, 58, 28, &s, false, Cmd::Popup(k))
        } else {
            self.text(216, y, self.w, 28, &s, 14, GREEN, DT_RIGHT, self.face)
        }
        let x = 223;
        let w = self.w - 14;
        let n = (v.clamp(min, max) - min) * w / (max - min);
        let hot = self.hit(
            x - 7,
            y + 29,
            w + 14,
            26,
            Cmd::Slider(k, min, max, step, scale, x, w),
        );
        self.block(x, y + 40, w, 4, 2, LINE);
        self.block(x, y + 40, n, 4, 2, GREEN);
        let r = if hot { 8 } else { 6 };
        self.block(x + n - r, y + 42 - r, r * 2, r * 2, r, GREEN);
        self.y += 64;
    }
    unsafe fn advance(&mut self) -> bool {
        let a = self.v.advanced[self.v.page];
        self.y += 10;
        self.button(
            216,
            self.y,
            self.w,
            40,
            &format!(
                "{}    {}",
                l("Settings_Advanced"),
                if a { "−" } else { "＋" }
            ),
            false,
            Cmd::Advanced,
        );
        self.y += 60;
        a
    }
    unsafe fn flags(&self, x: i32, y: i32, i: usize) {
        self.block(x - 1, y - 1, 26, 17, 2, LINE);
        let stripe = |n, c| self.block(x, y + n * 5, 24, 5, 0, c);
        match i {
            0 => {
                self.block(x, y, 24, 15, 0, 0xde2910);
                self.text(x + 1, y, 10, 11, "★", 9, 0xffde00, 0, "Segoe UI Symbol");
                for (a, b) in [(10, 1), (12, 3), (12, 6), (10, 8)] {
                    self.block(x + a, y + b, 1, 1, 0, 0xffde00)
                }
            }
            1 => {
                self.block(x, y, 24, 15, 0, WHITE);
                for n in 0..8 {
                    self.block(x, y + 2 * n, 24, 1, 0, 0xb22234)
                }
                self.block(x, y, 11, 8, 0, 0x3c3b6e);
                for j in 0..3 {
                    for k in 0..4 {
                        self.block(x + 1 + k * 2, y + 1 + j * 2, 1, 1, 0, WHITE)
                    }
                }
            }
            2 => {
                self.block(x, y, 24, 15, 0, WHITE);
                self.block(x + 8, y + 3, 8, 8, 4, 0xcd2e3a);
                self.block(x + 8, y + 7, 8, 5, 3, 0x0047a0);
                for j in [3, 18] {
                    for k in [3, 10] {
                        self.block(x + j, y + k, 3, 2, 0, 0)
                    }
                }
            }
            3 => {
                stripe(0, 0);
                stripe(1, 0xdd0000);
                stripe(2, 0xffce00)
            }
            4 => {
                self.block(x, y, 24, 15, 0, 0xaa151b);
                self.block(x, y + 4, 24, 7, 0, 0xf1bf00);
                self.block(x + 6, y + 5, 3, 5, 1, 0xb34931)
            }
            5 => {
                for (n, c) in [0x002395, WHITE, 0xed2939].into_iter().enumerate() {
                    self.block(x + 8 * n as i32, y, 8, 15, 0, c)
                }
            }
            _ => {
                stripe(0, WHITE);
                stripe(1, 0x0039a6);
                stripe(2, 0xd52b1e)
            }
        }
    }
    unsafe fn rail(&mut self) {
        self.block(0, 0, 188, 720, 0, 0x191e28);
        DrawIconEx(
            self.dc,
            19,
            25,
            LoadImageW(
                GetModuleHandleW(null()),
                1 as _,
                IMAGE_ICON,
                128,
                128,
                LR_SHARED,
            ),
            30,
            30,
            0,
            null_mut(),
            DI_NORMAL,
        );
        self.label(59, 16, 125, 28, "TS6", 19, INK);
        self.label(59, 41, 125, 20, "Speaker Overlay", 13, SOFT);
        for (i, t) in NAV.iter().enumerate() {
            let y = 96 + i as i32 * 52;
            let active = i == self.v.page;
            let hot = self.hit(10, y, 168, 44, Cmd::Page(i));
            if active || hot {
                self.block(10, y, 168, 44, 8, if active { 0x303744 } else { MINT })
            }
            if active {
                self.block(10, y + 11, 3, 22, 2, GREEN)
            }
            let c = if active { GREEN } else { INK };
            symbol(self.dc, 23, y + 12, i, if active { GREEN } else { SOFT });
            self.label(53, y, 122, 44, &l(t), 14, c)
        }
        self.label(18, 549, 155, 28, "Language / 语言", 13, SOFT);
        let i = LANG
            .iter()
            .position(|a| a.0 == string("Language"))
            .unwrap_or(1);
        self.block(15, 582, 158, 39, 6, MINT);
        self.flags(26, 594, i);
        self.label(59, 582, 94, 39, LANG[i].1, 14, INK);
        self.label(149, 582, 20, 39, "⌄", 16, GREEN);
        self.hit(15, 582, 158, 39, Cmd::Popup("Language"));
        self.label(
            19,
            649,
            155,
            35,
            concat!("v", env!("CARGO_PKG_VERSION")),
            13,
            SOFT,
        );
    }

    unsafe fn preview(&self) {
        self.block(707, 82, 1, 535, 0, LINE);
        self.label(730, 82, 210, 28, &l("LivePreview"), 14, SOFT);
        self.block(730, 120, 210, 204, 9, 0x394656);
        let s = number("UiScale");
        let size = (number("FontSize") * s) as i32;
        let mode = number("AvatarDisplayMode") as i32;
        let d = match mode {
            1 => (10. * s) as i32,
            2 => 0,
            _ => (number("AvatarSize") * s) as i32,
        };
        let h = size.max(d) + 14;
        let gap = (number("ItemSpacing") * s) as i32;
        let horiz = mode == 3 && yes("HorizontalAvatarOnly");
        let one = yes("ShowOnlyTalking") || number("MaxVisibleUsers") == 1.;
        let w = if mode == 3 {
            d + 16
        } else {
            (182. * s).clamp(130., 198.) as i32
        };
        let alpha = number("BackgroundOpacity");
        let blend = |a: f64, b: f64| (a + (b - a) * alpha) as u32;
        let argb = crate::config::background(&string("BackgroundColor"), alpha as f32);
        let bg = blend(57., ((argb >> 16) & 255) as f64) << 16
            | blend(70., ((argb >> 8) & 255) as f64) << 8
            | blend(86., (argb & 255) as f64);
        for i in 0..if one { 1 } else { 2 } {
            let x = 835 - w / 2
                + if horiz && !one {
                    (i * 2 - 1) * (w + gap) / 2
                } else {
                    0
                };
            let y = 222 - h / 2
                + if horiz || one {
                    0
                } else {
                    (i * 2 - 1) * (h + gap) / 2
                };
            let c = if i == 0 { color() } else { 0x91a2ad };
            if i == 0 {
                self.block(x - 2, y - 2, w + 4, h + 4, 11, c)
            }
            self.block(x, y, w, h, 9, bg);
            if d > 0 {
                let top = y + (h - d) / 2;
                self.block(x + 8, top, d, d, d / 2, c);
                if mode != 1 {
                    self.block(
                        x + 10,
                        top + 2,
                        d - 4,
                        d - 4,
                        d / 2,
                        if i == 0 { 0x42788b } else { 0x806895 },
                    );
                    self.text(
                        x + 8,
                        top,
                        d,
                        d,
                        if i == 0 { "N" } else { "M" },
                        (d / 2).max(8),
                        WHITE,
                        DT_CENTER,
                        "Segoe UI",
                    )
                }
            }
            if mode != 3 {
                self.text(
                    x + d + 15,
                    y,
                    w - d - 43,
                    h,
                    if i == 0 { "Nova" } else { "Mira" },
                    size,
                    crate::config::foreground(argb) & 0xffffff,
                    0,
                    string("NameFontFamily").split(',').next().unwrap_or(""),
                );
                if i == 0 {
                    for (j, b) in [9, 17, 12].into_iter().enumerate() {
                        self.block(x + w - 22 + j as i32 * 4, y + (h - b) / 2, 2, b, 1, c)
                    }
                } else {
                    self.text(
                        x + w - 28,
                        y,
                        26,
                        h,
                        "\u{ec54}",
                        15,
                        0xff9ca3,
                        DT_CENTER,
                        "Segoe MDL2 Assets",
                    )
                }
            }
        }
    }
    unsafe fn display(&mut self) {
        self.label(216, self.y, 460, 26, &l("AvatarMode"), 14, SOFT);
        self.y += 33;
        self.block(216, self.y, 463, 38, 7, 0x151922);
        for (i, (id, t)) in [
            (0, "Avatar"),
            (3, "AvatarOnly"),
            (1, "Indicator"),
            (2, "None"),
        ]
        .iter()
        .enumerate()
        {
            let x = 219 + i as i32 * 115;
            let active = get("AvatarDisplayMode") == *id;
            let hot = self.hit(
                x,
                self.y + 3,
                112,
                32,
                Cmd::Change("AvatarDisplayMode", json!(id)),
            );
            if active || hot {
                self.block(
                    x,
                    self.y + 3,
                    112,
                    32,
                    5,
                    if active { 0x354253 } else { MINT },
                );
            }
            self.center(
                x + 2,
                self.y + 3,
                108,
                32,
                &l(&format!("Mode_{t}")),
                if active { GREEN } else { INK },
            );
        }
        self.y += 50;
        if get("AvatarDisplayMode") == 3 {
            self.toggle("HorizontalAvatarOnly", "HorizontalAvatarOnly")
        }
        self.toggle("ShowOnlyTalking", "ShowOnlyTalking");
        if yes("ShowOnlyTalking") {
            self.toggle("KeepIdleVisible", "KeepIdleVisible");
            self.hint(&l(if yes("KeepIdleVisible") {
                "IdleHint"
            } else {
                "HideHint"
            }));
        }
        self.y += 8;
        self.slider("UiScale", "Scale", 65, 150, 5, 100);
        self.block(216, self.y, 463, 1, 0, LINE);
        self.y += 18;
        self.label(216, self.y, 155, 36, &l("BackgroundColor"), 14, INK);
        let chosen = string("BackgroundColor");
        for (i, rgb) in [0x10232b, 0x000000, 0x24262c, 0x24334e, 0x45375a, 0xf3f5fb]
            .into_iter()
            .enumerate()
        {
            let x = 381 + i as i32 * 35;
            let hex = format!("#{rgb:06X}");
            let active = chosen.eq_ignore_ascii_case(&hex);
            let hot = self.hit(
                x,
                self.y + 1,
                32,
                33,
                Cmd::Change("BackgroundColor", json!(hex)),
            );
            self.block(
                x + 1,
                self.y + 3,
                30,
                30,
                15,
                if active {
                    GREEN
                } else if hot {
                    INK
                } else {
                    LINE
                },
            );
            self.block(x + 3, self.y + 5, 26, 26, 13, BACK);
            self.block(x + 5, self.y + 7, 22, 22, 11, rgb);
        }
        self.button(
            595,
            self.y + 2,
            84,
            32,
            &chosen,
            false,
            Cmd::Custom("BackgroundColor"),
        );
        self.y += 48;
        self.slider("BackgroundOpacity", "Opacity", 0, 100, 5, 100);
        if !self.advance() {
            return;
        }
        self.toggle("PrioritizeSpeakers", "PrioritizeSpeakers");
        self.hint(&l("PrioritizeSpeakers_Description"));
        self.slider("MaxVisibleUsers", "MaxUsers", 0, 20, 1, 1);
        self.hint(&l("MaxUsers_Description"));
        self.title("TalkingColor");
        self.hint(&l("TalkingColor_Description"));
        for (i, c) in [0x19b889, 0x58beff, 0xb49aff, 0xffbf69, 0xff85a6, 0xf0f5ff]
            .into_iter()
            .enumerate()
        {
            let x = 216 + i as i32 * 43;
            self.block(x, self.y, 34, 34, 17, if color() == c { INK } else { LINE });
            self.block(x + 2, self.y + 2, 30, 30, 15, WHITE);
            self.block(x + 4, self.y + 4, 26, 26, 13, c);
            self.hit(
                x,
                self.y,
                34,
                34,
                Cmd::Change("TalkingColor", json!(format!("#{c:06X}"))),
            );
        }
        self.button(
            480,
            self.y,
            199,
            34,
            &l("TalkingColor_Custom"),
            false,
            Cmd::Custom("TalkingColor"),
        );
        self.y += 56;
        self.title("NameFont_Title");
        self.hint(&l("NameFont_Description"));
        self.label(216, self.y, 149, 36, &l("NameFont_Family"), 14, INK);
        self.button(
            365,
            self.y,
            314,
            36,
            &string("NameFontFamily"),
            false,
            Cmd::Popup("NameFontFamily"),
        );
        self.y += 48;
        self.slider("FontSize", "FontSize", 10, 36, 1, 1);
        self.slider("AvatarSize", "AvatarSize", 14, 38, 1, 1);

        self.title("Position_Alignment");
        for (i, t) in ["Top", "Center", "Bottom"].iter().enumerate() {
            self.button(
                216 + i as i32 * 157,
                self.y,
                149,
                36,
                &l(&format!("Position_{t}")),
                get("UserListAlignment") == i as i32,
                Cmd::Change("UserListAlignment", json!(i)),
            )
        }
        self.y += 50;
        for (i, label) in ["⇤", "↔", "⇥"].iter().enumerate() {
            self.button(
                216 + i as i32 * 157,
                self.y,
                149,
                36,
                label,
                get("UserListHorizontalAlignment") == i as i32,
                Cmd::Change("UserListHorizontalAlignment", json!(i)),
            )
        }
        self.y += 50;
        self.slider("ScreenEdgeGap", "Position_Gap", 0, 80, 1, 1);
        self.toggle("SnapToScreenEdges", "Position_Snap");
        self.slider("ItemSpacing", "Spacing", 0, 16, 1, 1);
        self.hint(&l("Position_DragHint"));
    }
    unsafe fn position_grid(&mut self) {
        self.label(730, 352, 202, 30, &l("Position_Quick"), 14, SOFT);
        self.block(730, 394, 210, 156, 9, 0x151922);
        for (i, j) in [0, 1, 2, 3, 5, 6, 7, 8].into_iter().enumerate() {
            let x = 738 + j % 3 * 66;
            let y = 401 + j / 3 * 48;
            let active = get("PositionPreset") == i as i32;
            let hot = self.hit(x, y, 62, 44, Cmd::Change("PositionPreset", json!(i)));
            self.block(
                x,
                y,
                62,
                44,
                5,
                if active {
                    0x30465a
                } else if hot {
                    LINE
                } else {
                    MINT
                },
            );
            self.text(
                x,
                y,
                62,
                44,
                ["↖", "↑", "↗", "←", "→", "↙", "↓", "↘"][i],
                19,
                if active { GREEN } else { INK },
                DT_CENTER,
                "Segoe UI Symbol",
            )
        }
        self.text(
            804,
            449,
            62,
            44,
            "\u{e7f4}",
            18,
            SOFT,
            DT_CENTER,
            "Segoe MDL2 Assets",
        );
        let idx = number("PositionPreset") as usize;
        if number("PositionPreset") >= 0. && idx < 8 {
            self.center(
                730,
                558,
                210,
                30,
                &l(&format!(
                    "Position_{}",
                    [
                        "TopLeft",
                        "TopCenter",
                        "TopRight",
                        "CenterLeft",
                        "CenterRight",
                        "BottomLeft",
                        "BottomCenter",
                        "BottomRight"
                    ][idx]
                )),
                GREEN,
            );
        }
    }
    unsafe fn pair(&mut self, a: &str, aa: Key, b: &str, bb: Key) {
        self.button(216, self.y, 310, 37, &l(a), false, Cmd::Run(aa));
        self.button(538, self.y, 310, 37, &l(b), false, Cmd::Run(bb));
        self.y += 56
    }
    unsafe fn page(&mut self) {
        match self.v.page {
            0 => self.display(),
            1 => {
                let status = string("Status");
                if status.contains("Windows") {
                    self.block(211, self.y - 3, self.w + 10, 57, 6, 0x503b25);
                    self.y += 6;
                    self.hint(&status);
                    self.y += 13
                } else {
                    self.hint(&status)
                }
                self.pair(
                    "Settings_Reconnect",
                    "refresh",
                    "Settings_RefreshRoster",
                    "roster",
                );
                self.title("ServerSource");
                let name = servers()
                    .into_iter()
                    .find(|s| s.0 == string("SelectedServerUniqueIdentifier"))
                    .or_else(|| servers().into_iter().next())
                    .map(|s| s.1)
                    .unwrap_or_else(|| l("ServerSource_Empty"));
                self.button(
                    216,
                    self.y,
                    self.w,
                    38,
                    &format!("{name}     ▾"),
                    false,
                    Cmd::Popup("Servers"),
                );
                self.y += 54;
                self.toggle("AutoDetectRemoteAppPort", "Port_Auto");
                self.hint(&l("Port_AutoDescription"));
                self.label(216, self.y, 375, 36, &l("RemoteAppPort"), 15, INK);
                let port = number("RemoteAppPort").to_string();
                if yes("AutoDetectRemoteAppPort") {
                    self.center(622, self.y, 227, 36, &port, SOFT)
                } else {
                    self.button(
                        622,
                        self.y,
                        227,
                        36,
                        &port,
                        false,
                        Cmd::Popup("RemoteAppPort"),
                    )
                }
                self.y += 42;
                self.hint(&l("RemoteAppPort_Description"));
                let active = get("CurrentPort")
                    .as_u64()
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "—".into());
                self.label(
                    216,
                    self.y,
                    390,
                    37,
                    &format!("{}    {active}", l("Port_Active")),
                    15,
                    INK,
                );
                self.button(
                    622,
                    self.y,
                    227,
                    37,
                    &l("Port_Detect"),
                    true,
                    Cmd::Run("refresh"),
                );
                self.y += 50;
            }
            2 => {
                self.hint(&l("Settings_NotificationsDescription"));
                self.toggle("EnableNotifications", "EnableNotify");
                self.toggle("EnableServerNotifications", "ServerNotifications");
                self.toggle("EnableChannelNotifications", "ChannelNotifications");
            }
            3 => {
                self.title("Theme");
                for (i, (value, key)) in [("light", "Day"), ("dark", "Night"), ("system", "System")]
                    .iter()
                    .enumerate()
                {
                    self.button(
                        216 + i as i32 * 214,
                        self.y,
                        204,
                        37,
                        &l(key),
                        string("Theme") == *value,
                        Cmd::Change("Theme", json!(value)),
                    );
                }
                self.y += 60;
                self.title("Settings_Startup");
                for k in ["AutoStart", "AutoOpenWithTeamSpeak"] {
                    self.toggle(k, k);
                    self.hint(&l(&format!("{k}_Description")))
                }
                self.title("Hotkeys_Title");
                self.toggle("EnableGlobalHotkeys", "Hotkeys_Enable");
                self.hint(&l("Hotkeys_Description"));
                if yes("EnableGlobalHotkeys") {
                    self.hint(&string("HotkeyStatus"))
                }
                if self.advance() {
                    self.title("Diagnostics");
                    self.hint(&l("Diagnostics_Description"));
                    self.pair("LogViewer_Open", "logs", "Tray_OpenLogs", "folder");
                    self.button(216, self.y, 310, 37, &l("Reset"), false, Cmd::Run("reset"));
                    self.y += 55;
                }
            }
            _ => {
                DrawIconEx(
                    self.dc,
                    216,
                    self.y,
                    LoadImageW(
                        GetModuleHandleW(null()),
                        1 as _,
                        IMAGE_ICON,
                        128,
                        128,
                        LR_SHARED,
                    ),
                    56,
                    56,
                    0,
                    null_mut(),
                    DI_NORMAL,
                );
                self.label(289, self.y, 530, 34, "TS6 Speaker Overlay", 22, INK);
                self.label(
                    289,
                    self.y + 33,
                    530,
                    23,
                    concat!("v", env!("CARGO_PKG_VERSION")),
                    14,
                    SOFT,
                );
                self.y += 78;
                self.hint(&l("MiSansCredit"));
                self.y += 16;
                self.button(216, self.y, 310, 40, &l("Guide"), true, Cmd::Guide(0));
                self.y += 65;
                self.title("Update_Title");
                self.hint(&l("Update_Description"));
                self.hint(&string("UpdateStatus"));
                self.button(
                    216,
                    self.y,
                    310,
                    38,
                    &l("Update_Check"),
                    true,
                    Cmd::Run("check"),
                );
                if yes("Download") {
                    self.button(
                        538,
                        self.y,
                        310,
                        38,
                        &l("Update_Download"),
                        false,
                        Cmd::Run("download"),
                    )
                }
                self.y += 54;
                self.toggle("CheckUpdatesOnStartup", "Update_AutoCheck");
            }
        }
    }
}
fn servers() -> Vec<(String, String)> {
    get("Servers")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| Some((s[0].as_str()?.to_string(), s[1].as_str()?.to_string())))
        .collect()
}
unsafe extern "system" fn enum_font(
    f: *const LOGFONTW,
    _: *const TEXTMETRICW,
    _: u32,
    data: isize,
) -> i32 {
    let name = (*f).lfFaceName;
    let s = String::from_utf16_lossy(name.split(|v| *v == 0).next().unwrap_or_default());
    if !s.starts_with('@') && !s.is_empty() {
        (*(data as *mut Vec<String>)).push(s)
    }
    1
}
unsafe fn fonts(h: HWND) -> Vec<String> {
    let mut list: Vec<String> = vec![];
    let dc = GetDC(h);
    let mut f: LOGFONTW = zeroed();
    f.lfCharSet = DEFAULT_CHARSET;
    EnumFontFamiliesExW(
        dc,
        &f,
        Some(enum_font),
        (&mut list as *mut Vec<String>) as isize,
        0,
    );
    ReleaseDC(h, dc);
    list.sort_by_cached_key(|s| s.to_lowercase());
    list.dedup();
    list
}
impl Canvas<'_> {
    unsafe fn popup(&mut self) {
        let k = self.v.popup;
        self.v.targets.clear();
        let field = matches!(k, "FontSize" | "RemoteAppPort" | "NameFontFamily");
        let height = if k == "NameFontFamily" {
            534
        } else if field {
            212
        } else {
            444
        };
        self.block(208, 75, 554, height + 8, 12, 0x10131a);
        self.block(210, 76, 550, height, 12, PANEL);
        let title = match k {
            "Language" => "Language / 语言".into(),
            "Servers" => l("ServerSource"),
            "NameFontFamily" => l("NameFont_Search"),
            _ => l(k),
        };
        self.label(230, 89, 430, 42, &title, 16, INK);
        self.button(695, 94, 44, 34, "×", false, Cmd::Close);
        let mut y = 144;
        if field {
            self.block(230, y, 508, 40, 6, MINT);
            self.label(241, y, 482, 40, &format!("{}│", self.v.query), 15, INK);
            y += 49;
            if k != "NameFontFamily" {
                self.label(
                    230,
                    y,
                    510,
                    30,
                    &l(if k == "FontSize" {
                        "NameFont_Range"
                    } else {
                        "Port_Range"
                    }),
                    13,
                    SOFT,
                );
                self.button(528, y + 33, 210, 38, &l("Save"), true, Cmd::Apply);
                return;
            }
        }
        let list: Vec<_> = match k {
            "Language" => LANG
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect(),
            "Servers" => servers(),
            _ => {
                let search = self.v.query.to_lowercase();
                self.v
                    .fonts
                    .iter()
                    .filter(|s| s.to_lowercase().contains(&search))
                    .map(|s| (s.clone(), s.clone()))
                    .collect()
            }
        };
        let key = if k == "Servers" {
            "SelectedServerUniqueIdentifier"
        } else {
            k
        };
        let n = if k == "NameFontFamily" { 9 } else { 8 };
        let max = (list.len() as i32 - n).max(0);
        self.v.start = self.v.start.clamp(0, max);
        if list.is_empty() {
            self.label(
                230,
                y,
                501,
                42,
                &l(if k == "Servers" {
                    "ServerSource_Empty"
                } else {
                    "NameFont_NoMatches"
                }),
                14,
                SOFT,
            )
        }
        for (i, (id, name)) in list
            .iter()
            .enumerate()
            .skip(self.v.start as usize)
            .take(n as usize)
        {
            let hot = self.hit(230, y, 508, 39, Cmd::Change(key, json!(id)));
            let selected = string(key) == *id;
            self.block(
                230,
                y,
                508,
                38,
                6,
                if selected || hot { MINT } else { PANEL },
            );
            if k == "Language" {
                self.flags(242, y + 12, i);
            }
            if k == "NameFontFamily" {
                self.text(604, y, 114, 39, "Aa 示", 16, GREEN, DT_CENTER, name)
            }
            self.label(
                if k == "Language" { 280 } else { 242 },
                y,
                if k == "NameFontFamily" { 350 } else { 450 },
                39,
                name,
                14,
                if selected { GREEN } else { INK },
            );
            y += 40;
        }
        if max > 0 {
            self.button(230, y, 245, 32, "↑", false, Cmd::More(-n));
            self.button(493, y, 245, 32, "↓", false, Cmd::More(n))
        }
    }
    unsafe fn guide_picture(&self, i: usize) {
        let shot = |bytes: &[u8], x, y, w, h| {
            vector(self.dc, |g| {
                let stream = windows_sys::Win32::UI::Shell::SHCreateMemStream(
                    bytes.as_ptr(),
                    bytes.len() as u32,
                );
                if stream.is_null() {
                    return;
                }
                let mut img = null_mut();
                if GdipLoadImageFromStream(stream, &mut img) == 0 {
                    GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
                    GdipDrawImageRectI(g, img, x, y, w, h);
                    GdipDisposeImage(img);
                }
                // Release the IStream after disposing the image borrowing it.
                let table = *(stream as *const *const *const std::ffi::c_void);
                let release: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32 =
                    std::mem::transmute(*table.add(2));
                release(stream);
            })
        };
        let mark = |x, y, w, h| {
            vector(self.dc, |g| {
                let mut pen = null_mut();
                if GdipCreatePen1(0xff55d7ff, 2., UnitPixel, &mut pen) == 0 {
                    GdipDrawRectangleI(g, pen, x, y, w, h);
                    GdipDeletePen(pen);
                }
            })
        };
        let arrow = |x, y| self.center(x, y, 48, 36, "→", 0x65daff);
        self.block(232, 394, 676, 192, 12, 0x131c2f);
        let search = include_bytes!("../guide/search.jpg");
        match i {
            0 => {
                shot(include_bytes!("../guide/menu.jpg"), 343, 406, 78, 168);
                mark(351, 503, 62, 40);
                arrow(435, 505);
                shot(search, 500, 443, 290, 130);
                mark(503, 444, 285, 39);
            }
            1 => {
                shot(search, 305, 417, 326, 146);
                mark(308, 418, 321, 44);
                self.block(373, 424, 241, 30, 4, 0x27354a);
                self.label(382, 424, 228, 30, "voice.example.com", 16, 0xffffff);
                arrow(646, 422);
                self.block(701, 416, 123, 48, 7, 0x31445e);
                self.center(701, 416, 123, 48, "Enter  ↵", 0x65daff);
            }
            2 => {
                self.block(307, 406, 341, 167, 8, 0x2e364b);
                shot(include_bytes!("../guide/channel.jpg"), 316, 413, 55, 155);
                for (n, name) in ["Lobby", "Gaming", "AFK"].iter().enumerate() {
                    let y = 416 + n as i32 * 55;
                    self.block(370, y, 262, 38, 6, 0x1b2336);
                    self.label(382, y, 230, 38, name, 15, 0xffffff);
                }
                mark(323, 468, 313, 44);
                self.center(653, 472, 48, 36, "←", 0x65daff);
                self.center(702, 472, 155, 36, &l("DoubleClick"), 0x65daff);
            }
            _ => {
                shot(include_bytes!("../guide/settings.jpg"), 279, 414, 181, 65);
                mark(281, 444, 112, 34);
                arrow(467, 441);
                shot(include_bytes!("../guide/remote.jpg"), 524, 402, 214, 77);
                mark(529, 426, 200, 48);
                shot(include_bytes!("../guide/toggle.jpg"), 269, 486, 602, 89);
                mark(814, 527, 55, 39);
            }
        }
    }
    unsafe fn tutorial(&mut self, i: usize) {
        self.block(0, 0, 188, 720, 0, 0x191e28);
        self.label(20, 21, 160, 44, "TS6", 24, INK);
        self.label(20, 64, 158, 34, &l("Guide"), 15, SOFT);
        for j in 0..5 {
            let y = 140 + j as i32 * 64;
            let hot = self.hit(10, y, 168, 50, Cmd::Guide(j));
            if hot || i == j {
                self.block(10, y, 168, 50, 7, MINT);
            }
            let col = if j == i { GREEN } else { SOFT };
            self.center(16, y, 32, 50, &format!("{:02}", j + 1), col);
            self.label(53, y, 119, 50, &l(&format!("Step{j}")), 14, col);
        }
        self.label(20, 573, 150, 32, "Language / 语言", 13, SOFT);
        let name = LANG
            .iter()
            .find(|t| t.0 == string("Language"))
            .map(|t| t.1)
            .unwrap_or("English");
        self.button(16, 612, 154, 39, name, false, Cmd::Popup("Language"));
        self.label(
            232,
            38,
            350,
            30,
            &format!("{}    /    {}  ·  5", l("Guide"), i + 1),
            14,
            GREEN,
        );
        self.button(765, 32, 148, 38, &l("Skip"), false, Cmd::Close);
        for j in 0..5 {
            self.block(
                232 + j * 137,
                92,
                130,
                4,
                2,
                if j <= i as i32 { GREEN } else { LINE },
            );
        }
        self.label(232, 135, 676, 57, &l(&format!("Title{i}")), 25, INK);
        for j in 0..2 {
            let y = 222 + j * 82;
            self.block(232, y, 32, 32, 16, MINT);
            self.center(232, y, 32, 32, &(j + 1).to_string(), GREEN);
            self.text(
                282,
                y + 3,
                616,
                75,
                &l(&format!("Instruction{}", 2 * i + j as usize)),
                16,
                INK,
                DT_WORDBREAK,
                self.face,
            );
        }
        if i < 4 {
            self.guide_picture(i);
        } else {
            self.block(232, 413, 676, 145, 10, MINT);
            let port = get("CurrentPort").as_u64();
            let label = if yes("HasUsers") {
                l("Status_Connected")
            } else {
                string("Status")
            };
            self.block(
                253,
                437,
                10,
                10,
                5,
                if port.is_some() || yes("HasUsers") {
                    0x19b889
                } else {
                    0xe19b42
                },
            );
            self.text(275, 430, 610, 66, &label, 14, INK, DT_WORDBREAK, self.face);
            self.label(
                253,
                501,
                410,
                38,
                &format!(
                    "{}  ·  {}",
                    l("Port_Active"),
                    port.map(|p| p.to_string()).unwrap_or_else(|| "—".into())
                ),
                13,
                SOFT,
            );
            self.button(
                692,
                498,
                195,
                38,
                &l("Port_Detect"),
                false,
                Cmd::Run("refresh"),
            );
        }
        if i > 0 {
            self.button(232, 620, 174, 43, &l("Back"), false, Cmd::Guide(i - 1))
        }
        self.button(
            710,
            620,
            198,
            43,
            &l(if i == 4 { "Save" } else { "Next" }),
            true,
            if i == 4 {
                Cmd::Close
            } else {
                Cmd::Guide(i + 1)
            },
        );
        if !self.v.popup.is_empty() {
            self.popup()
        }
    }
    unsafe fn draw(&mut self) {
        self.v.targets.clear();
        self.block(0, 0, 960, 720, 0, BACK);
        if let Some(i) = self.v.guide {
            self.tutorial(i);
            return;
        }
        self.rail();
        if self.v.page == 0 {
            self.preview()
        }
        self.label(
            216,
            20,
            self.w,
            46,
            &l(if self.v.page == 1 {
                "ConnectionSettings"
            } else {
                NAV[self.v.page]
            }),
            23,
            INK,
        );
        let saved = SaveDC(self.dc);
        IntersectClipRect(self.dc, 194, 80, 959, 638);
        self.y = 82 - self.v.offset;
        self.page();
        RestoreDC(self.dc, saved);
        self.v.limit = (self.y + self.v.offset - 623).max(0);
        if self.v.offset > self.v.limit {
            self.v.offset = self.v.limit;
            refresh()
        }
        self.v.targets.retain_mut(|(r, _)| {
            if r.left < 190 {
                return true;
            }
            r.top = r.top.max(80);
            r.bottom = r.bottom.min(638);
            r.bottom > r.top
        });
        if self.v.page == 0 {
            self.position_grid()
        }
        if self.v.limit > 0 {
            let h = (550 * 550 / (550 + self.v.limit)).max(32);
            let y = 83 + (550 - h) * self.v.offset / self.v.limit;
            self.block(949, 83, 5, 550, 2, LINE);
            self.block(949, y, 5, h, 2, 0x717e91);
            self.hit(938, 80, 22, 558, Cmd::Scroll(550 - h, h));
        }
        self.block(188, 650, 772, 70, 0, BACK);
        self.block(188, 650, 772, 1, 0, LINE);
        self.label(216, 658, 548, 53, &l("Settings_AutoSaved"), 13, SOFT);
        self.button(814, 667, 124, 36, &l("Save"), true, Cmd::Close);
        if self.v.popup != "" {
            self.popup()
        }
    }
}
unsafe fn paint(h: HWND) {
    let mut ps = zeroed();
    let dc = BeginPaint(h, &mut ps);
    let (w, hgt) = metrics(h);
    let buf = CreateCompatibleDC(dc);
    let bmp = CreateCompatibleBitmap(dc, w, hgt);
    let old = SelectObject(buf, bmp);
    SetMapMode(buf, MM_ANISOTROPIC);
    SetWindowExtEx(buf, 960, 720, null_mut());
    SetViewportExtEx(buf, w, hgt, null_mut());
    SetBkMode(buf, TRANSPARENT as i32);
    view(|v| {
        let width = if v.page == 0 { 463 } else { 632 };
        let face = if string("Language") == "zh-CN" {
            "MiSans"
        } else {
            "Segoe UI"
        };
        Canvas {
            dc: buf,
            v,
            face,
            y: 0,
            w: width,
        }
        .draw()
    });
    SetMapMode(buf, MM_TEXT);
    if let Some(start) = START.get() {
        let t = (start.elapsed().as_secs_f32() / 0.16).min(1.);
        if t >= 1. {
            START.set(None);
            KillTimer(h, 9);
        } else {
            vector(buf, |g| {
                crate::overlay::paint::Canvas(g).round(
                    w * 188 / 960,
                    0,
                    w,
                    hgt * 650 / 720,
                    1,
                    (((210. * (1. - t).powi(2)) as u32) << 24) | palette(BACK),
                )
            });
        }
    }
    BitBlt(dc, 0, 0, w, hgt, buf, 0, 0, SRCCOPY);
    SelectObject(buf, old);
    DeleteObject(bmp);
    DeleteDC(buf);
    EndPaint(h, &ps);
}
unsafe fn apply(h: HWND, cmd: Cmd, x: i32, y: i32) {
    match cmd {
        Cmd::Guide(i) => view(|v| {
            v.guide = Some(i);
            v.popup = "";
            START.set(Some(std::time::Instant::now()));
            SetTimer(h, 9, 16, None);
        }),
        Cmd::Page(i) => view(|v| {
            let mut anim: ANIMATIONINFO = zeroed();
            anim.cbSize = size_of::<ANIMATIONINFO>() as _;
            if i != v.page
                && SystemParametersInfoW(
                    SPI_GETANIMATION,
                    anim.cbSize,
                    (&mut anim as *mut ANIMATIONINFO).cast(),
                    0,
                ) != 0
                && anim.iMinAnimate != 0
            {
                START.set(Some(std::time::Instant::now()));
                SetTimer(h, 9, 16, None);
            }
            v.page = i;
            v.offset = 0
        }),
        Cmd::Advanced => view(|v| {
            v.advanced[v.page] = !v.advanced[v.page];
            if v.advanced[v.page] {
                v.offset = 220
            } else {
                v.offset = 0
            }
        }),
        Cmd::Run(k) => action(k),
        Cmd::Change(k, val) => {
            view(|v| v.popup = "");
            set(k, val);
            if k == "Language" {
                SetWindowTextW(h, wide(&l("Settings_Title")).as_ptr());
            }
        }
        Cmd::Popup(k) => {
            let list = if k == "NameFontFamily" && view(|v| v.fonts.is_empty()) {
                fonts(h)
            } else {
                vec![]
            };
            view(|v| {
                if !list.is_empty() {
                    v.fonts = list
                }
                v.popup = k;
                v.start = 0;
                v.query = String::new()
            });
        }
        Cmd::More(d) => view(|v| v.start = (v.start + d).max(0)),
        Cmd::Close => {
            if view(|v| {
                let empty = v.popup.is_empty();
                v.popup = "";
                empty
            }) {
                DestroyWindow(h);
                return;
            }
        }
        Cmd::Custom(key) => {
            let mut colors = [0u32; 16];
            let mut dlg: CHOOSECOLORW = zeroed();
            dlg.lStructSize = size_of::<CHOOSECOLORW>() as _;
            dlg.hwndOwner = h;
            dlg.lpCustColors = colors.as_mut_ptr();
            dlg.rgbResult =
                bgr(u32::from_str_radix(string(key).trim_start_matches('#'), 16).unwrap_or(0));
            dlg.Flags = CC_RGBINIT | CC_FULLOPEN;
            if ChooseColorW(&mut dlg) != 0 {
                set(key, json!(format!("#{:06X}", bgr(dlg.rgbResult))))
            }
        }
        Cmd::Apply => {
            let (k, q) = view(|v| (v.popup, v.query.clone()));
            if let std::result::Result::Ok(i) = q.parse::<i32>() {
                if (k == "RemoteAppPort" && (1..=65535).contains(&i))
                    || (k == "FontSize" && (10..=36).contains(&i))
                {
                    view(|v| v.popup = "");
                    set(k, json!(i));
                }
            }
        }
        Cmd::Slider(k, min, max, step, scale, left, width) => {
            let i = min
                + (((x - left).clamp(0, width) * (max - min) + width * step / 2) / (width * step))
                    * step;
            set(k, json!(i as f64 / scale as f64))
        }
        Cmd::Scroll(range, h) => {
            view(|v| v.offset = ((y - 83 - h / 2) * v.limit / range).clamp(0, v.limit))
        }
    }
    refresh()
}
unsafe extern "system" fn proc(h: HWND, m: u32, a: usize, b: isize) -> isize {
    let coords = || {
        let (w, hgt) = metrics(h);
        (
            b as i16 as i32 * 960 / w,
            (b >> 16) as i16 as i32 * 720 / hgt,
        )
    };
    match m {
        WM_TIMER if a == 9 => refresh(),
        WM_PAINT => paint(h),
        WM_ERASEBKGND => return 1,
        WM_LBUTTONDOWN => {
            let (x, y) = coords();
            let cmd = view(|v| {
                v.targets
                    .iter()
                    .rev()
                    .find(|t| inside(&t.0, x, y))
                    .map(|t| t.1.clone())
            });
            if let Some(cmd) = cmd {
                if matches!(cmd, Cmd::Slider(..) | Cmd::Scroll(..)) {
                    SetCapture(h);
                    view(|v| v.drag = Some(cmd.clone()))
                }
                apply(h, cmd, x, y)
            } else {
                view(|v| v.popup = "");
                refresh()
            }
        }
        WM_MOUSEMOVE => {
            let (x, y) = coords();
            let drag = view(|v| {
                v.mouse = (x, y);
                v.drag.clone()
            });
            if let Some(cmd) = drag {
                apply(h, cmd, x, y)
            } else {
                refresh()
            }
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            view(|v| v.drag = None);
            if GetCapture() == h {
                ReleaseCapture();
            }
        }
        WM_MOUSEWHEEL => {
            let n = (a >> 16) as i16 as i32;
            view(|v| {
                if v.popup.is_empty() {
                    v.offset = (v.offset - n * 2 / 3).clamp(0, v.limit)
                } else {
                    v.start = (v.start - n.signum() * 3).max(0)
                }
            });
            refresh()
        }
        WM_CHAR => match a {
            27 => apply(h, Cmd::Close, 0, 0),
            13 => {
                let cmd = view(|v| match v.guide {
                    Some(i) if v.popup.is_empty() => {
                        if i < 4 {
                            Cmd::Guide(i + 1)
                        } else {
                            Cmd::Close
                        }
                    }
                    _ => Cmd::Apply,
                });
                apply(h, cmd, 0, 0)
            }
            _ => {
                view(|v| {
                    if a == 8 {
                        v.query.pop();
                    } else if let Some(c) = char::from_u32(a as u32) {
                        if !c.is_control()
                            && v.query.len() < 96
                            && (v.popup == "NameFontFamily" || c.is_ascii_digit())
                        {
                            v.query.push(c)
                        }
                    }
                    v.start = 0
                });
                refresh()
            }
        },
        WM_DPICHANGED => {
            let r = &*(b as *const RECT);
            SetWindowPos(
                h,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER,
            );
        }
        WM_DESTROY => {
            START.set(None);
            WINDOW.set(null_mut());
            view(|v| *v = View::default())
        }
        _ => return DefWindowProcW(h, m, a, b),
    }
    0
}
pub unsafe fn intro() {
    view(|v| v.guide = Some(0));
    open()
}
pub unsafe fn open() {
    if !hwnd().is_null() {
        ShowWindow(hwnd(), SW_RESTORE);
        SetForegroundWindow(hwnd());
        return;
    }
    let class = w!("TS6RustSettings");
    let inst = GetModuleHandleW(null());
    let wc = WNDCLASSW {
        lpszClassName: class,
        lpfnWndProc: Some(proc),
        hInstance: inst,
        hIcon: LoadIconW(inst, 1 as _),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        ..zeroed()
    };
    RegisterClassW(&wc);
    let mut area: RECT = zeroed();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
    let scale = (GetDpiForSystem() as f32 / 96.)
        .min((area.right - area.left - 32) as f32 / 960.)
        .min((area.bottom - area.top - 80) as f32 / 720.)
        .max(0.5);
    let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    let mut r = rect(0, 0, (960. * scale) as i32, (720. * scale) as i32);
    AdjustWindowRectExForDpi(&mut r, style, 0, 0, GetDpiForSystem());
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let win = CreateWindowExW(
        0,
        class,
        wide(&l("Settings_Title")).as_ptr(),
        style,
        (area.left + area.right - w) / 2,
        (area.top + area.bottom - h) / 2,
        w,
        h,
        null_mut(),
        null_mut(),
        inst,
        null(),
    );
    if win.is_null() {
        return;
    }
    WINDOW.set(win);
    sync_theme();
    ShowWindow(win, SW_SHOW);
    SetForegroundWindow(win);
    UpdateWindow(win);
}

#[test]
#[ignore = "writes local tutorial previews"]
fn render_guide_previews() {
    crate::config::language("zh-CN");
    crate::app(|a| a.cfg = json!({"Language":"zh-CN"}));
    std::fs::create_dir_all("target/verification").unwrap();
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = 960;
        info.bmiHeader.biHeight = 720;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        assert!(!bmp.is_null());
        SetBkMode(dc, TRANSPARENT as i32);
        let png = windows_sys::core::GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
        for i in 0..4 {
            let old = SelectObject(dc, bmp);
            let mut v = View::default();
            v.guide = Some(i);
            Canvas {
                dc,
                v: &mut v,
                face: "Microsoft YaHei UI",
                y: 0,
                w: 632,
            }
            .draw();
            SelectObject(dc, old);
            let mut image = null_mut();
            assert_eq!(GdipCreateBitmapFromHBITMAP(bmp, null_mut(), &mut image), 0);
            let path = wide(&format!("target/verification/guide-step-{}.png", i + 1));
            assert_eq!(
                GdipSaveImageToFile(image.cast(), path.as_ptr(), &png, null()),
                0
            );
            GdipDisposeImage(image.cast());
        }
        DeleteObject(bmp);
        DeleteDC(dc);
        crate::overlay::paint::shutdown();
    }
}
