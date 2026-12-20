use super::*;
use crate::wide;
thread_local! {static TOKEN:Cell<usize>=const{Cell::new(0)};static CACHE:RefCell<Vec<(String,*mut GpImage)>>=const{RefCell::new(Vec::new())};}
// Keep the last composited surface only while a voice meter is active.
// Between roster changes only rewrite meter pixels, never redraw text or decode images.
struct Surface {
    dc: HDC,
    old: HGDIOBJ,
    bmp: HBITMAP,
    pixels: *mut u32,
    w: i32,
    h: i32,
    meters: Vec<(i32, i32)>,
    color: u32,
    base: u32,
    scale: f32,
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
thread_local! {static SURFACE:RefCell<Option<Surface>>=const{RefCell::new(None)};}
pub unsafe fn pulse(h: HWND) -> bool {
    SURFACE.with_borrow(|cache| {
        let Some(buf) = cache.as_ref() else {
            return false;
        };
        let pixels = std::slice::from_raw_parts_mut(buf.pixels, (buf.w * buf.h) as usize);
        let t = (windows_sys::Win32::System::SystemInformation::GetTickCount64() % 1000) as f32
            * std::f32::consts::TAU
            / 1000.;
        let px = |n: f32| (n * buf.scale).round() as i32;
        for &(x, y) in &buf.meters {
            for j in 0..3 {
                let left = x + j * px(5.);
                let right = left + px(3.).max(2);
                if left < 0 || right > buf.w {
                    continue;
                }
                let half =
                    px([4., 8., 5.5][j as usize] * (0.80 + 0.32 * (2. * t + 2. * j as f32).sin()))
                        .max(1);
                for line in (y - px(10.)).max(0)..(y + px(10.)).min(buf.h) {
                    let idx = (line * buf.w) as usize;
                    let color = if (line - y).abs() < half {
                        buf.color
                    } else {
                        buf.base
                    };
                    pixels[idx + left as usize..idx + right as usize].fill(color)
                }
            }
        }
        let blend = BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: 1,
        };
        UpdateLayeredWindow(
            h,
            null_mut(),
            null(),
            &SIZE {
                cx: buf.w,
                cy: buf.h,
            },
            buf.dc,
            &POINT { x: 0, y: 0 },
            0,
            &blend,
            ULW_ALPHA,
        ) != 0
    })
}
pub unsafe fn shutdown() {
    SURFACE.with_borrow_mut(|s| *s = None);
    CACHE.with_borrow_mut(|c| {
        for (_, i) in c.drain(..) {
            GdipDisposeImage(i);
        }
    });
    let t = TOKEN.take();
    if t != 0 {
        GdiplusShutdown(t)
    }
}
pub(crate) struct Canvas(pub(crate) *mut GpGraphics);
impl Canvas {
    pub(crate) unsafe fn round(&self, x: i32, y: i32, w: i32, h: i32, r: i32, color: u32) {
        self.shape(x, y, w, h, r, color, 0.);
    }
    unsafe fn shape(&self, x: i32, y: i32, w: i32, h: i32, r: i32, color: u32, stroke: f32) {
        let d = (r * 2).min(w).min(h).max(1);
        let mut path = null_mut();
        let mut brush = null_mut();
        GdipCreatePath(FillModeAlternate, &mut path);
        GdipCreateSolidFill(color, &mut brush);
        for (a, b, theta) in [
            (x, y, 180.),
            (x + w - d, y, 270.),
            (x + w - d, y + h - d, 0.),
            (x, y + h - d, 90.),
        ] {
            GdipAddPathArcI(path, a, b, d, d, theta, 90.);
        }
        GdipClosePathFigure(path);
        if stroke > 0. {
            let mut pen = null_mut();
            GdipCreatePen1(color, stroke, UnitPixel, &mut pen);
            GdipDrawPath(self.0, pen, path);
            GdipDeletePen(pen);
        } else {
            GdipFillPath(self.0, brush.cast(), path);
        }
        GdipDeletePath(path);
        GdipDeleteBrush(brush.cast());
    }
    unsafe fn text(
        &self,
        s: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        px: i32,
        color: u32,
        face: &str,
        center: bool,
    ) {
        let mut family = null_mut();
        let mut font = null_mut();
        let mut brush = null_mut();
        let mut fmt = null_mut();
        if GdipCreateFontFamilyFromName(wide(face).as_ptr(), null_mut(), &mut family) != 0
            && GdipCreateFontFamilyFromName(
                wide("Microsoft YaHei UI").as_ptr(),
                null_mut(),
                &mut family,
            ) != 0
        {
            return;
        }
        GdipCreateFont(family, px as f32, 0, UnitPixel, &mut font);
        GdipCreateSolidFill(color, &mut brush);
        GdipCreateStringFormat(StringFormatFlagsNoWrap, 0, &mut fmt);
        GdipSetStringFormatLineAlign(fmt, StringAlignmentCenter);
        GdipSetStringFormatTrimming(fmt, StringTrimmingEllipsisCharacter);
        if center {
            GdipSetStringFormatAlign(fmt, StringAlignmentCenter);
        }
        let rect = RectF {
            X: x as f32,
            Y: y as f32,
            Width: w as f32,
            Height: h as f32,
        };
        GdipDrawString(self.0, wide(s).as_ptr(), -1, font, &rect, fmt, brush.cast());
        GdipDeleteStringFormat(fmt);
        GdipDeleteFont(font);
        GdipDeleteFontFamily(family);
        GdipDeleteBrush(brush.cast());
    }
    unsafe fn measure(&self, name: &str, face: &str, size: i32) -> i32 {
        let mut family = null_mut();
        let mut font = null_mut();
        let mut bounds = zeroed();
        let area = RectF {
            X: 0.,
            Y: 0.,
            Width: 4096.,
            Height: 1024.,
        };
        if GdipCreateFontFamilyFromName(wide(face).as_ptr(), null_mut(), &mut family) != 0 {
            return size * 10;
        }
        GdipCreateFont(family, size as f32, 0, UnitPixel, &mut font);
        let ok = GdipMeasureString(
            self.0,
            wide(name).as_ptr(),
            -1,
            font,
            &area,
            null(),
            &mut bounds,
            null_mut(),
            null_mut(),
        );
        GdipDeleteFont(font);
        GdipDeleteFontFamily(family);
        if ok == 0 {
            bounds.Width.ceil() as i32
        } else {
            size * 10
        }
    }
    unsafe fn badge(&self, x: i32, y: i32, d: i32, output: bool, mic: bool) {
        let mut pen = null_mut();
        let scale = d as f32 / 24.;
        let cx = x as f32 + d as f32 * 0.5;
        let cy = y as f32 + d as f32 * 0.5;
        GdipCreatePen1(0xffffe6e9, 1.65 * scale, UnitPixel, &mut pen);
        GdipSetPenLineCap197819(pen, LineCapRound, LineCapRound, DashCapRound);
        let line = |a: f32, b: f32, c: f32, e: f32| {
            GdipDrawLine(
                self.0,
                pen,
                cx + a * scale,
                cy + b * scale,
                cx + c * scale,
                cy + e * scale,
            );
        };
        if output {
            for (a, b, c, d) in [
                (-7., -2., -4., -2.),
                (-4., -2., 0., -5.),
                (0., -5., 0., 5.),
                (0., 5., -4., 2.),
                (-4., 2., -7., 2.),
                (-7., 2., -7., -2.),
                (3., -2., 7., 2.),
                (3., 2., 7., -2.),
            ] {
                line(a, b, c, d)
            }
        } else if mic {
            GdipDrawArc(
                self.0,
                pen,
                cx - 2.5 * scale,
                cy - 7. * scale,
                5. * scale,
                5. * scale,
                180.,
                180.,
            );
            line(2.5, -4.5, 2.5, -2.);
            line(-2.5, -2., -2.5, 0.);
            GdipDrawArc(
                self.0,
                pen,
                cx - 5. * scale,
                cy - 6. * scale,
                10. * scale,
                10. * scale,
                42.,
                138.,
            );
            line(0., 4., 0., 7.);
            line(-2., 7., 2., 7.);
            line(-6., -6., 6., 6.);
        } else {
            GdipDrawEllipse(
                self.0,
                pen,
                cx - 6. * scale,
                cy - 6. * scale,
                12. * scale,
                12. * scale,
            );
            line(0., -3., 0., 0.);
            line(0., 0., 3., 2.);
        }
        GdipDeletePen(pen);
    }
    unsafe fn image(&self, path: &str, x: i32, y: i32, d: i32) -> bool {
        if path.is_empty() {
            return false;
        }
        let img = CACHE.with_borrow_mut(|c| {
            if let Some((_, i)) = c.iter().find(|v| v.0 == path) {
                return *i;
            }
            let mut img = null_mut();
            if !std::fs::metadata(path).is_ok_and(|m| m.len() < 8 * 1024 * 1024)
                || GdipLoadImageFromFile(wide(path).as_ptr(), &mut img) != 0
            {
                return null_mut();
            }
            let mut small = null_mut();
            if GdipGetImageThumbnail(img, 96, 96, &mut small, 0, null_mut()) != 0 {
                GdipDisposeImage(img);
                return null_mut();
            }
            GdipDisposeImage(img);
            if c.len() >= 64 {
                GdipDisposeImage(c.remove(0).1);
            }
            c.push((path.into(), small));
            small
        });
        if img.is_null() {
            return false;
        }
        let mut p = null_mut();
        GdipCreatePath(FillModeAlternate, &mut p);
        GdipAddPathEllipseI(p, x, y, d, d);
        GdipSetClipPath(self.0, p, CombineModeReplace);
        let ok = GdipDrawImageRectI(self.0, img, x, y, d, d) == 0;
        GdipResetClip(self.0);
        GdipDeletePath(p);
        ok
    }
}
pub(crate) unsafe fn init() {
    if TOKEN.get() == 0 {
        let mut t = 0;
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            SuppressExternalCodecs: 1,
            ..zeroed()
        };
        if GdiplusStartup(&mut t, &input, null_mut()) != 0 {
            return;
        }
        TOKEN.set(t);
    }
}
pub unsafe fn draw(h: HWND, point: POINT, w: i32, height: i32, s: f32) {
    init();
    if TOKEN.get() == 0 {
        return;
    }
    let mut info: BITMAPINFO = zeroed();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as _;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -height;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let dc = CreateCompatibleDC(null_mut());
    let mut bits = null_mut();
    let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bits.is_null() {
        DeleteDC(dc);
        return;
    }
    let old = SelectObject(dc, bmp);
    let mut meters = Vec::new();
    let mut color = 0;
    let bg = crate::config::background(
        get("BackgroundColor").as_str().unwrap_or("#10232B"),
        num("BackgroundOpacity", 0.6),
    );
    let alpha = bg >> 24;
    let base = (bg & 0xff000000)
        | [0, 8, 16]
            .into_iter()
            .map(|shift| ((((bg >> shift) & 255u32) * alpha + 127) / 255) << shift)
            .sum::<u32>();
    let fg = crate::config::foreground(bg);
    let mut stable = true;
    let mut bitmap = null_mut();
    let mut g = null_mut();
    // PixelFormat32bppPARGB matches the premultiplied DIB expected by UpdateLayeredWindow.
    if GdipCreateBitmapFromScan0(w, height, w * 4, 0x000e200b, bits.cast(), &mut bitmap) == 0 {
        if GdipGetImageGraphicsContext(bitmap.cast(), &mut g) == 0 {
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
            let c = Canvas(g);
            let px = |n: f32| (n * s).round() as i32;
            let phase = (windows_sys::Win32::System::SystemInformation::GetTickCount64() % 2000)
                as f32
                * std::f32::consts::TAU
                / 1000.;
            let users = crate::rows();
            let notices = crate::notices();
            let mode = num("AvatarDisplayMode", 0.) as i32;
            let horizontal = mode == 3 && flag("HorizontalAvatarOnly");
            let d = px(match mode {
                1 => 10.,
                2 => 0.,
                _ => num("AvatarSize", 20.),
            });
            let size = px(num("FontSize", 14.));
            let rh = d.max(if mode == 3 { 0 } else { size * 3 / 2 }) + px(14.);
            let gap = px(num("ItemSpacing", 4.));
            let rw = if mode == 3 {
                rh
            } else {
                w.min(px(242.).max(size * 10))
            };
            let cols = if horizontal {
                ((w + gap) / (rw + gap)).max(1)
            } else {
                1
            };
            let idle = users.is_empty() && flag("HasUsers") && flag("ShowOnlyTalking");
            let show_status = users.is_empty() && (!idle || flag("KeepIdleVisible"));
            let mut more = num("More", 0.) as usize;
            let note_h = px(34.);
            let ns = notices.len() as i32;
            let drag = if flag("IsLocked") { 0 } else { px(31.) };
            let mut space = height - note_h * ns - drag;
            let mut count = users
                .len()
                .min(((space + gap) / (rh + gap)).max(0) as usize * cols as usize);
            if more > 0 || count < users.len() {
                space -= note_h;
                count = count.min(((space + gap) / (rh + gap)).max(0) as usize * cols as usize)
            }
            more += users.len() - count;
            let body = if show_status {
                px(44.)
            } else {
                (count as i32 + cols - 1) / cols * (rh + gap)
            };
            let total = drag + body + note_h * (ns + (more > 0) as i32);
            let mut y = anchor(0, height, total, 0, num("UserListAlignment", 0.) as i32).max(0);
            let align = num("UserListHorizontalAlignment", 0.) as i32;
            let face = get("NameFontFamily");
            let face = face.as_str().unwrap_or("Microsoft YaHei UI");
            let accent = 0xff000000
                | u32::from_str_radix(
                    get("TalkingColor")
                        .as_str()
                        .unwrap_or("")
                        .trim_start_matches('#'),
                    16,
                )
                .unwrap_or(0x19b889);
            if drag > 0 {
                let width = px(226.).min(w);
                let x = anchor(0, w, width, 0, align);
                c.round(x, y, width, px(26.), px(8.), 0xf0213448);
                c.text(
                    &tr("Lang_PositionOverlay"),
                    x + px(4.),
                    y,
                    width - px(8.),
                    px(26.),
                    px(12.),
                    0xff86dcff,
                    "Microsoft YaHei UI",
                    true,
                );
                y += drag;
            }
            if show_status {
                let width = if idle { px(156.).min(w) } else { w };
                let x = anchor(0, w, width, 0, align);
                let label = if idle {
                    tr("Lang_Quiet")
                } else {
                    get("Status").as_str().unwrap_or("TS6").to_string()
                };
                c.round(x, y, width, px(33.), px(9.), bg);
                c.round(
                    x + px(11.),
                    y + px(13.),
                    px(7.),
                    px(7.),
                    px(4.),
                    if idle { accent } else { 0xffffc26a },
                );
                c.text(
                    &label,
                    x + px(23.),
                    y,
                    width - px(28.),
                    px(33.),
                    px(13.),
                    fg,
                    "Microsoft YaHei UI",
                    false,
                )
            }
            for (i, u) in users.iter().take(count).enumerate() {
                let col = i as i32 % cols;
                let rw = if mode == 3 {
                    rw
                } else {
                    (c.measure(&u.name, face, size) + d + px(48.))
                        .max(px(76.))
                        .min(w)
                };
                let span = (count as i32 - i as i32 + col).min(cols);
                let x = anchor(0, w, span * (rw + gap) - gap, 0, align) + col * (rw + gap);
                let top = y + (i as i32 / cols) * (rh + gap);
                let r = if mode == 3 { rh / 2 } else { px(10.) };
                let power = crate::level(&u.id, u.talking);
                if power < 1. && u.talking {
                    stable = false
                }
                let pulse = ((phase.sin() + 1.) * 0.5) * power;
                let light = (accent & 0xffffff) | (((185. + 70. * pulse) * power) as u32) << 24;
                c.round(x, top, rw, rh, r, bg);
                if power > 0. {
                    let b = px(1.).max(1);
                    c.shape(
                        x + b,
                        top + b,
                        rw - 2 * b,
                        rh - 2 * b,
                        r,
                        light,
                        (2. * s).max(1.),
                    );
                }
                let left = x + px(7.);
                let ay = top + (rh - d) / 2;
                if d > 0 {
                    if power > 0. && mode != 1 {
                        let b = px(1.5 + pulse);
                        c.round(left - b, ay - b, d + b * 2, d + b * 2, d + b * 2, light);
                    }
                    c.round(
                        left,
                        ay,
                        d,
                        d,
                        d,
                        if u.talking { accent } else { 0xff456376 },
                    );
                    if mode != 1 && !c.image(&u.avatar, left, ay, d) {
                        c.text(
                            &u.name.chars().next().unwrap_or('?').to_string(),
                            left,
                            ay,
                            d,
                            d,
                            d * 3 / 5,
                            0xffffffff,
                            "Microsoft YaHei UI",
                            true,
                        )
                    }
                }
                let has_state = u.output_muted || u.muted || u.away;
                if mode != 3 {
                    let text_x = left + d + px(4.);
                    c.text(
                        &u.name,
                        text_x,
                        top,
                        x + rw - text_x - px(35.),
                        rh,
                        size,
                        fg,
                        face,
                        false,
                    );
                    if power > 0. && !has_state {
                        if power == 1. {
                            meters.push((x + rw - px(26.), top + rh / 2));
                            color = accent;
                        }
                        for (j, v) in [8., 16., 11.].iter().enumerate() {
                            let bar =
                                px(*v * (0.8 + 0.32 * (phase * 2. + j as f32 * 2.).sin()) * power)
                                    .max(1);
                            c.round(
                                x + rw - px(26.) + j as i32 * px(5.),
                                top + (rh - bar) / 2,
                                px(3.).max(2),
                                bar,
                                px(2.),
                                light,
                            )
                        }
                    }
                }
                if has_state {
                    let b = px(18.);
                    let bx = x + rw - b - if mode == 3 { 0 } else { px(8.) };
                    let by = top + if mode == 3 { rh - b } else { (rh - b) / 2 };
                    c.round(bx, by, b, b, b, 0xff733746);
                    c.badge(bx, by, b, u.output_muted, u.muted);
                }
            }
            y += body;
            let mut lines = notices;
            if more > 0 {
                lines.insert(
                    0,
                    (
                        tr("Lang_Overlay_MoreMembers").replace("{0}", &more.to_string()),
                        1.,
                    ),
                )
            }
            for (line, opacity) in lines {
                c.round(
                    0,
                    y,
                    w,
                    note_h - px(3.),
                    px(8.),
                    (((alpha as f32 * opacity) as u32) << 24) | (bg & 0xffffff),
                );
                c.text(
                    &line,
                    px(7.),
                    y,
                    w - px(14.),
                    note_h - px(3.),
                    px(13.),
                    (((255. * opacity) as u32) << 24) | (fg & 0xffffff),
                    "Microsoft YaHei UI",
                    false,
                );
                y += note_h;
            }
            GdipDeleteGraphics(g);
        }
        GdipDisposeImage(bitmap.cast());
    }
    let blend = BLENDFUNCTION {
        BlendOp: 0,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: 1,
    };
    let updated = UpdateLayeredWindow(
        h,
        null_mut(),
        &point,
        &SIZE { cx: w, cy: height },
        dc,
        &POINT { x: 0, y: 0 },
        0,
        &blend,
        ULW_ALPHA,
    );
    if updated == 0 {
        crate::log("ERROR layered window update")
    }
    if crate::sandbox()
        && std::env::args().any(|s| s == "--capture")
        && crate::get("HasUsers") == true
    {
        let bytes = std::slice::from_raw_parts(bits.cast::<u8>(), (w * height * 4) as usize);
        let mut data = Vec::from(w.to_le_bytes());
        data.extend_from_slice(&height.to_le_bytes());
        data.extend_from_slice(bytes);
        let _ = std::fs::write(crate::dir().join("overlay.bgra"), data);
    }
    let frame = Surface {
        dc,
        old,
        bmp,
        pixels: bits.cast(),
        w,
        h: height,
        meters,
        base,
        color,
        scale: s,
    };
    SURFACE.with_borrow_mut(|cache| {
        *cache = if stable && !frame.meters.is_empty() {
            Some(frame)
        } else {
            None
        }
    });
}
