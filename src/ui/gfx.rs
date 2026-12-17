//! Small GDI helpers: rounded fills and lines, text that fits, and a memory
//! buffer so a window paints in one go and does not flicker.

use std::ffi::c_void;

use crate::widget;
use crate::win32::*;

pub fn r(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT {
        left,
        top,
        right,
        bottom,
    }
}

pub fn inset(rect: RECT, dx: i32, dy: i32) -> RECT {
    RECT {
        left: rect.left + dx,
        top: rect.top + dy,
        right: rect.right - dx,
        bottom: rect.bottom - dy,
    }
}

pub fn expand(rect: RECT, by: i32) -> RECT {
    inset(rect, -by, -by)
}

pub unsafe fn fill(dc: HDC, rect: RECT, color: COLORREF) {
    let brush = CreateSolidBrush(color);
    if !brush.is_null() {
        FillRect(dc, &rect, brush);
        DeleteObject(brush as HGDIOBJ);
    }
}

pub unsafe fn fill_round(dc: HDC, rect: RECT, radius: i32, color: COLORREF) {
    let brush = CreateSolidBrush(color);
    if brush.is_null() {
        return;
    }
    let old_brush = SelectObject(dc, brush as HGDIOBJ);
    let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
    let d = (radius * 2).max(0);
    RoundRect(dc, rect.left, rect.top, rect.right, rect.bottom, d, d);
    SelectObject(dc, old_pen);
    SelectObject(dc, old_brush);
    DeleteObject(brush as HGDIOBJ);
}

/// A one-pixel outline that follows the rounded corners.
pub unsafe fn stroke_round(dc: HDC, rect: RECT, radius: i32, color: COLORREF) {
    let pen = CreatePen(PS_SOLID, 1, color);
    if pen.is_null() {
        return;
    }
    let old_pen = SelectObject(dc, pen as HGDIOBJ);
    let old_brush = SelectObject(dc, GetStockObject(HOLLOW_BRUSH));
    let d = (radius * 2).max(0);
    RoundRect(dc, rect.left, rect.top, rect.right, rect.bottom, d, d);
    SelectObject(dc, old_brush);
    SelectObject(dc, old_pen);
    DeleteObject(pen as HGDIOBJ);
}

/// A rounded ring: `ring` fills the outer box and `inner` fills what is left
/// after `thickness` pixels. Used for focus marks, which sit over the control.
pub unsafe fn ring_round(
    dc: HDC,
    outer: RECT,
    radius: i32,
    thickness: i32,
    ring: COLORREF,
    inner: COLORREF,
) {
    fill_round(dc, outer, radius, ring);
    let inside = inset(outer, thickness, thickness);
    if inside.right > inside.left && inside.bottom > inside.top {
        fill_round(dc, inside, (radius - thickness).max(0), inner);
    }
}

/// A 32-bit memory canvas for smooth, anti-aliased shapes. Each shape blends
/// its colour per pixel with coverage from its outline, over a solid
/// background. The canvas is copied to the target DC in one go.
pub struct Canvas {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    origin: RECT,
    width: i32,
    height: i32,
}

impl Canvas {
    pub unsafe fn new(rect: RECT, background: COLORREF) -> Option<Canvas> {
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if width <= 0 || height <= 0 {
            return None;
        }
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let mut bits: *mut c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(
            std::ptr::null_mut(),
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        if dib.is_null() || bits.is_null() {
            return None;
        }
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        if dc.is_null() {
            DeleteObject(dib as HGDIOBJ);
            return None;
        }
        let old = SelectObject(dc, dib as HGDIOBJ);
        let canvas = Canvas {
            dc,
            bmp: dib,
            old,
            bits: bits as *mut u32,
            origin: rect,
            width,
            height,
        };
        let r = background & 0xff;
        let g = (background >> 8) & 0xff;
        let b = (background >> 16) & 0xff;
        let pixel = 0xff00_0000 | (r << 16) | (g << 8) | b;
        for index in 0..(width * height) {
            *canvas.bits.offset(index as isize) = pixel;
        }
        Some(canvas)
    }

    /// Copy the whole canvas onto `target` at the rect it was made for.
    pub unsafe fn blit(&self, target: HDC) {
        BitBlt(
            target,
            self.origin.left,
            self.origin.top,
            self.width,
            self.height,
            self.dc,
            0,
            0,
            SRCCOPY,
        );
    }

    fn round_coverage(px: f32, py: f32, rect: RECT, radius: f32) -> f32 {
        let cx = (rect.left + rect.right) as f32 / 2.0;
        let cy = (rect.top + rect.bottom) as f32 / 2.0;
        let hx = (rect.right - rect.left) as f32 / 2.0;
        let hy = (rect.bottom - rect.top) as f32 / 2.0;
        let r = radius.min(hx).min(hy).max(0.0);
        let qx = (px - cx).abs() - (hx - r);
        let qy = (py - cy).abs() - (hy - r);
        let ox = qx.max(0.0);
        let oy = qy.max(0.0);
        let distance = (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r;
        (0.5 - distance).clamp(0.0, 1.0)
    }

    unsafe fn blend_at(&mut self, x: i32, y: i32, color: COLORREF, alpha: f32) {
        let lx = x - self.origin.left;
        let ly = y - self.origin.top;
        if lx < 0 || ly < 0 || lx >= self.width || ly >= self.height {
            return;
        }
        let a = (alpha.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
        if a == 0 {
            return;
        }
        let sr = color & 0xff;
        let sg = (color >> 8) & 0xff;
        let sb = (color >> 16) & 0xff;
        let index = (ly * self.width + lx) as isize;
        let old = *self.bits.offset(index);
        let mix = |src: u32, dst: u32| (src * a + dst * (255 - a) + 127) / 255;
        let r = mix(sr, (old >> 16) & 0xff);
        let g = mix(sg, (old >> 8) & 0xff);
        let b = mix(sb, old & 0xff);
        *self.bits.offset(index) = 0xff00_0000 | (r << 16) | (g << 8) | b;
    }

    /// Fill a rounded box with smooth edges.
    pub unsafe fn fill_round(&mut self, rect: RECT, radius: i32, color: COLORREF) {
        let left = rect.left.max(self.origin.left);
        let top = rect.top.max(self.origin.top);
        let right = rect.right.min(self.origin.left + self.width);
        let bottom = rect.bottom.min(self.origin.top + self.height);
        for y in top..bottom {
            for x in left..right {
                let cover = Self::round_coverage(
                    x as f32 + 0.5,
                    y as f32 + 0.5,
                    rect,
                    radius as f32,
                );
                self.blend_at(x, y, color, cover);
            }
        }
    }

    /// Draw a ring `thickness` pixels wide along the inside edge of a rounded
    /// box, with smooth inner and outer edges.
    pub unsafe fn ring_round(&mut self, outer: RECT, radius: i32, thickness: i32, color: COLORREF) {
        let t = thickness.max(1);
        let inner = inset(outer, t, t);
        let inner_radius = (radius - t).max(0);
        let left = outer.left.max(self.origin.left);
        let top = outer.top.max(self.origin.top);
        let right = outer.right.min(self.origin.left + self.width);
        let bottom = outer.bottom.min(self.origin.top + self.height);
        let filled = inner.right > inner.left && inner.bottom > inner.top;
        for y in top..bottom {
            for x in left..right {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let edge = Self::round_coverage(px, py, outer, radius as f32);
                if edge <= 0.0 {
                    continue;
                }
                let hole = if filled {
                    Self::round_coverage(px, py, inner, inner_radius as f32)
                } else {
                    0.0
                };
                self.blend_at(x, y, color, (edge - hole).max(0.0));
            }
        }
    }

    /// Stroke a connected line with smooth edges and rounded ends. Every pixel
    /// takes the coverage of the nearest segment, so a joint does not double
    /// blend the colour.
    pub unsafe fn stroke_polyline(
        &mut self,
        points: &[(f32, f32)],
        thickness: f32,
        color: COLORREF,
    ) {
        if points.len() < 2 {
            return;
        }
        let half = (thickness * 0.5).max(0.5);
        let reach = half + 1.0;
        let min_x = points.iter().map(|p| p.0).fold(f32::MAX, f32::min);
        let max_x = points.iter().map(|p| p.0).fold(f32::MIN, f32::max);
        let min_y = points.iter().map(|p| p.1).fold(f32::MAX, f32::min);
        let max_y = points.iter().map(|p| p.1).fold(f32::MIN, f32::max);
        let left = ((min_x - reach).floor() as i32).max(self.origin.left);
        let top = ((min_y - reach).floor() as i32).max(self.origin.top);
        let right = ((max_x + reach).ceil() as i32).min(self.origin.left + self.width);
        let bottom = ((max_y + reach).ceil() as i32).min(self.origin.top + self.height);
        for y in top..bottom {
            for x in left..right {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let mut nearest = f32::MAX;
                for pair in points.windows(2) {
                    let (ax, ay) = pair[0];
                    let (bx, by) = pair[1];
                    let dx = bx - ax;
                    let dy = by - ay;
                    let length = dx * dx + dy * dy;
                    let t = if length == 0.0 {
                        0.0
                    } else {
                        (((px - ax) * dx + (py - ay) * dy) / length).clamp(0.0, 1.0)
                    };
                    let cx = ax + t * dx;
                    let cy = ay + t * dy;
                    let distance = ((px - cx) * (px - cx) + (py - cy) * (py - cy)).sqrt();
                    nearest = nearest.min(distance);
                }
                let cover = (half + 0.5 - nearest).clamp(0.0, 1.0);
                if cover > 0.0 {
                    self.blend_at(x, y, color, cover);
                }
            }
        }
    }

    /// Fill a circle inscribed in `rect` with smooth edges.
    pub unsafe fn fill_circle(&mut self, rect: RECT, color: COLORREF) {
        let cx = (rect.left + rect.right) as f32 / 2.0;
        let cy = (rect.top + rect.bottom) as f32 / 2.0;
        let rx = (rect.right - rect.left) as f32 / 2.0;
        let ry = (rect.bottom - rect.top) as f32 / 2.0;
        let radius = rx.min(ry);
        if radius <= 0.0 {
            return;
        }
        let left = rect.left.max(self.origin.left);
        let top = rect.top.max(self.origin.top);
        let right = rect.right.min(self.origin.left + self.width);
        let bottom = rect.bottom.min(self.origin.top + self.height);
        for y in top..bottom {
            for x in left..right {
                let dx = (x as f32 + 0.5 - cx).abs();
                let dy = (y as f32 + 0.5 - cy).abs();
                let distance = (dx * dx + dy * dy).sqrt() - radius;
                let cover = (0.5 - distance).clamp(0.0, 1.0);
                self.blend_at(x, y, color, cover);
            }
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp as HGDIOBJ);
            DeleteDC(self.dc);
        }
    }
}

/// One line of text, vertically centred in `rect`, cut with an ellipsis when
/// it is wider than the box. `flags` adds the horizontal alignment. The
/// background colour is the surface under the text: GDI needs an opaque
/// backdrop to smooth glyphs with ClearType.
pub unsafe fn text_fit(
    dc: HDC,
    font: HFONT,
    text: &str,
    rect: RECT,
    color: COLORREF,
    background: COLORREF,
    flags: u32,
) {
    let mut box_rect = rect;
    let wide = widget::wide(text);
    let old = SelectObject(dc, font as HGDIOBJ);
    SetBkMode(dc, OPAQUE);
    SetBkColor(dc, background);
    SetTextColor(dc, color);
    DrawTextW(
        dc,
        wide.as_ptr(),
        -1,
        &mut box_rect,
        DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | flags,
    );
    SelectObject(dc, old);
}

/// The height of one line of text in `font`.
pub unsafe fn line_height(dc: HDC, font: HFONT) -> i32 {
    let sample = widget::wide("Ag");
    let old = SelectObject(dc, font as HGDIOBJ);
    let mut size = SIZE { cx: 0, cy: 0 };
    let ok = GetTextExtentPoint32W(dc, sample.as_ptr(), sample.len() as i32 - 1, &mut size);
    SelectObject(dc, old);
    if ok == 0 {
        0
    } else {
        size.cy
    }
}

pub unsafe fn text_width(dc: HDC, font: HFONT, text: &str) -> i32 {
    let wide: Vec<u16> = text.encode_utf16().collect();
    let old = SelectObject(dc, font as HGDIOBJ);
    let mut size = SIZE { cx: 0, cy: 0 };
    let ok = GetTextExtentPoint32W(dc, wide.as_ptr(), wide.len() as i32, &mut size);
    SelectObject(dc, old);
    if ok == 0 {
        0
    } else {
        size.cx
    }
}

/// The height `text` needs when wrapped at `width` in `font`.
pub unsafe fn wrapped_height(dc: HDC, font: HFONT, text: &str, width: i32) -> i32 {
    let mut rect = r(0, 0, width.max(1), 0);
    let wide = widget::wide(text);
    let old = SelectObject(dc, font as HGDIOBJ);
    DrawTextW(
        dc,
        wide.as_ptr(),
        -1,
        &mut rect,
        DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
    );
    SelectObject(dc, old);
    rect.bottom - rect.top
}

pub unsafe fn control_text(hwnd: HWND) -> String {
    let mut buffer = vec![0u16; 2048];
    let length = SendMessageW(
        hwnd,
        WM_GETTEXT,
        buffer.len(),
        buffer.as_mut_ptr() as isize,
    ) as usize;
    buffer.truncate(length.min(buffer.len()));
    String::from_utf16_lossy(&buffer)
}

pub unsafe fn create_child(
    parent: HWND,
    class: &str,
    text: &str,
    style: u32,
    ex_style: u32,
    id: usize,
    hinst: HINSTANCE,
) -> HWND {
    let class = widget::wide(class);
    let text = widget::wide(text);
    CreateWindowExW(
        ex_style,
        class.as_ptr(),
        text.as_ptr(),
        style,
        0,
        0,
        0,
        0,
        parent,
        id as HMENU,
        hinst,
        std::ptr::null(),
    )
}

pub unsafe fn place(hwnd: HWND, rect: RECT) {
    SetWindowPos(
        hwnd,
        crate::win::no_hwnd(),
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
}

/// Size the whole window so its client area is `width` by `height` pixels. The
/// frame is asked of the window itself, so the caption and border match the
/// current scale without a guessed number.
pub unsafe fn fit_client(hwnd: HWND, width: i32, height: i32) {
    let mut client: RECT = std::mem::zeroed();
    let mut window: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut client);
    GetWindowRect(hwnd, &mut window);
    let frame_w = (window.right - window.left) - (client.right - client.left);
    let frame_h = (window.bottom - window.top) - (client.bottom - client.top);
    SetWindowPos(
        hwnd,
        crate::win::no_hwnd(),
        0,
        0,
        width + frame_w,
        height + frame_h,
        SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
    );
}

/// A memory buffer the size of the window. The caller draws into it and then
/// flushes it to the screen in one copy.
pub struct Buffer {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    width: i32,
    height: i32,
}

impl Buffer {
    pub unsafe fn new(target: HDC, width: i32, height: i32) -> Option<Buffer> {
        if width <= 0 || height <= 0 {
            return None;
        }
        let dc = CreateCompatibleDC(target);
        if dc.is_null() {
            return None;
        }
        let bmp = CreateCompatibleBitmap(target, width, height);
        if bmp.is_null() {
            DeleteDC(dc);
            return None;
        }
        let old = SelectObject(dc, bmp as HGDIOBJ);
        Some(Buffer {
            dc,
            bmp,
            old,
            width,
            height,
        })
    }

    pub fn dc(&self) -> HDC {
        self.dc
    }

    pub unsafe fn flush(&self, target: HDC) {
        BitBlt(target, 0, 0, self.width, self.height, self.dc, 0, 0, SRCCOPY);
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp as HGDIOBJ);
            DeleteDC(self.dc);
        }
    }
}
