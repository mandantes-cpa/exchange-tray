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

    /// Stroke one or more line segments with smooth edges and rounded ends.
    /// Every pixel takes the highest coverage of any segment, so joints and
    /// branches do not double blend the colour. Use this for an icon made from
    /// separate strokes, such as an arrow with two barbs.
    pub unsafe fn stroke_segments(
        &mut self,
        segments: &[((f32, f32), (f32, f32))],
        thickness: f32,
        color: COLORREF,
    ) {
        if segments.is_empty() {
            return;
        }
        let half = (thickness * 0.5).max(0.5);
        let reach = half + 1.0;
        let (mut min_x, mut max_x, mut min_y, mut max_y) =
            (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for &((ax, ay), (bx, by)) in segments {
            min_x = min_x.min(ax).min(bx);
            max_x = max_x.max(ax).max(bx);
            min_y = min_y.min(ay).min(by);
            max_y = max_y.max(ay).max(by);
        }
        let left = ((min_x - reach).floor() as i32).max(self.origin.left);
        let top = ((min_y - reach).floor() as i32).max(self.origin.top);
        let right = ((max_x + reach).ceil() as i32).min(self.origin.left + self.width);
        let bottom = ((max_y + reach).ceil() as i32).min(self.origin.top + self.height);
        for y in top..bottom {
            for x in left..right {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let mut nearest = f32::MAX;
                for &((ax, ay), (bx, by)) in segments {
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

    /// Stroke a connected line with smooth edges and rounded ends.
    pub unsafe fn stroke_polyline(
        &mut self,
        points: &[(f32, f32)],
        thickness: f32,
        color: COLORREF,
    ) {
        if points.len() < 2 {
            return;
        }
        let segments: Vec<((f32, f32), (f32, f32))> = points
            .windows(2)
            .map(|pair| (pair[0], pair[1]))
            .collect();
        self.stroke_segments(&segments, thickness, color);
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

/// Locate the trend arrow at the end of a readout. A stale mark may follow it,
/// so skip that when looking for the arrow.
pub fn arrow_at(text: &[u16]) -> Option<(usize, bool)> {
    for (index, unit) in text.iter().enumerate().rev() {
        match *unit {
            0 | 0x00B7 => continue,
            0x2197 => return Some((index, true)),
            0x2198 => return Some((index, false)),
            _ => return None,
        }
    }
    None
}

unsafe fn text_extent(dc: HDC, text: &[u16], count: usize) -> i32 {
    if dc.is_null() || count == 0 {
        return 0;
    }
    let mut size: SIZE = std::mem::zeroed();
    if GetTextExtentPoint32W(dc, text.as_ptr(), count as i32, &mut size) == 0 {
        return 0;
    }
    size.cx
}

fn column_has_ink(pixels: &[u32], width: i32, height: i32, x: i32) -> bool {
    (0..height).any(|y| pixels[(y * width + x) as usize] & 0xff != 0)
}

fn segment_distance(px: f32, py: f32, from: (f32, f32), to: (f32, f32)) -> f32 {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 {
        0.0
    } else {
        (((px - from.0) * dx + (py - from.1) * dy) / length).clamp(0.0, 1.0)
    };
    let (cx, cy) = (from.0 + t * dx, from.1 + t * dy);
    ((px - cx) * (px - cx) + (py - cy) * (py - cy)).sqrt()
}

/// How much ink one coverage pixel carries: the average of the three channels.
/// GDI renders ClearType subpixels as the red, green and blue channels, so the
/// average is the coverage a transparent or blended surface carries.
fn coverage_ink(pixel: u32) -> u32 {
    ((pixel & 0xff) + ((pixel >> 8) & 0xff) + ((pixel >> 16) & 0xff)) / 3
}

/// Replace the fallback trend glyph with the real tray arrow.
///
/// The widget font has no arrows, so U+2197 and U+2198 come from a fallback symbol
/// font: at this size that is a small, thin mark dropped on the baseline while the
/// digits are a full cap height tall, which reads as misaligned beside the number.
/// The glyph is cleared from the surface and the arrow drawn into the same advance,
/// sized and centred on the digits' own ink and at the stroke weight of the text.
/// `align` is the alignment passed to DrawTextW, so the arrow sits in the same
/// place whether the readout is centred in the tray or right-aligned in a preview.
pub unsafe fn draw_trend_arrow(
    dc: HDC,
    pixels: &mut [u32],
    width: i32,
    height: i32,
    text: &[u16],
    at: usize,
    rising: bool,
    align: u32,
) {
    if width <= 0 || height <= 0 || at == 0 || text.len() < at + 2 {
        return;
    }
    let total = text_extent(dc, text, text.len().saturating_sub(1));
    let left = if align & DT_CENTER != 0 {
        (width - total) / 2
    } else if align & DT_RIGHT != 0 {
        (width - total).max(0)
    } else {
        0
    };
    let advance = (
        left + text_extent(dc, text, at),
        left + text_extent(dc, text, at + 1),
    );

    // The glyph before the arrow is a digit, so its ink is the cap band the arrow
    // has to sit in; a '/' in the pair descends below the baseline and would drag
    // that band down, which is why only the last glyph is measured.
    let mut edge = (advance.0 - 1).clamp(0, width - 1);
    while edge > 0 && !column_has_ink(pixels, width, height, edge) {
        edge -= 1;
    }
    let (mut top, mut bottom) = (height, -1);
    for x in (edge - 2).max(0)..=edge {
        for y in 0..height {
            if coverage_ink(pixels[(y * width + x) as usize]) != 0 {
                top = top.min(y);
                bottom = bottom.max(y);
            }
        }
    }
    if bottom < 0 || top > bottom {
        return;
    }

    // Clear the fallback glyph across the band it can reach. The stale mark that
    // follows starts after this advance, so it is left alone.
    let marked = text.get(at + 2).copied().unwrap_or(0) == 0x00B7;
    let clear_from = (advance.0 - 2).clamp(0, width);
    let clear_to = (advance.1 + if marked { 0 } else { 2 }).clamp(clear_from, width);
    for y in (top - 3).max(0)..=(bottom + 3).min(height - 1) {
        for x in clear_from..clear_to {
            pixels[(y * width + x) as usize] = 0x0100_0000;
        }
    }

    let cap = (bottom - top + 1) as f32;
    let size = (cap * 0.86)
        .round()
        .max(5.0)
        .min((advance.1 - advance.0) as f32 + 2.0);
    let centre = ((top + bottom) as f32 + 1.0) / 2.0;
    let x = (advance.0 + advance.1) as f32 / 2.0 - size / 2.0;
    let y = centre - size / 2.0;
    // Matched to the stems of the text beside it: a diagonal stroke reads lighter
    // than an upright one at the same width.
    let stroke = (cap * 0.21).clamp(1.4, 2.8);
    let head = size * 0.45;
    let (tail, tip) = if rising {
        ((x, y + size), (x + size, y))
    } else {
        ((x, y), (x + size, y + size))
    };
    let barb = if rising { head } else { -head };
    let segments = [
        (tail, tip),
        (tip, (tip.0 - head, tip.1)),
        (tip, (tip.0, tip.1 + barb)),
    ];

    let half = stroke / 2.0;
    let from_x = (x - 2.0).floor().max(0.0) as i32;
    let to_x = (x + size + 2.0).ceil().min(width as f32) as i32;
    let from_y = (y - 2.0).floor().max(0.0) as i32;
    let to_y = (y + size + 2.0).ceil().min(height as f32) as i32;
    for py in from_y..to_y {
        for px in from_x..to_x {
            let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
            let nearest = segments
                .iter()
                .map(|(from, to)| segment_distance(cx, cy, *from, *to))
                .fold(f32::MAX, f32::min);
            let coverage = (half + 0.5 - nearest).clamp(0.0, 1.0);
            if coverage <= 0.0 {
                continue;
            }
            let index = (py * width + px) as usize;
            let shown = coverage_ink(pixels[index]) as f32 / 255.0;
            pixels[index] = 0x0100_0000 | ((shown.max(coverage) * 255.0).round() as u32);
        }
    }
}

/// Draw a tray-style readout into `rect`, over a solid `background`.
///
/// Any preview of the tray label should use this path: it renders the text
/// with the tray font, replaces the fallback trend glyph with the same arrow
/// the real tray draws, and blends the result onto the card in one pass.
/// `align` takes the horizontal DrawText flags (DT_CENTER or DT_RIGHT).
pub unsafe fn draw_tray_label(
    dc: HDC,
    rect: RECT,
    font: HFONT,
    text: &str,
    color: COLORREF,
    background: COLORREF,
    align: u32,
) {
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width <= 0 || height <= 0 || font.is_null() {
        return;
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
        return;
    }
    let mem = CreateCompatibleDC(std::ptr::null_mut());
    if mem.is_null() {
        DeleteObject(dib as HGDIOBJ);
        return;
    }
    let old = SelectObject(mem, dib as HGDIOBJ);
    let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (width * height) as usize);
    for pixel in pixels.iter_mut() {
        *pixel = 0x0100_0000;
    }
    let wide = widget::wide(text);
    let old_font = SelectObject(mem, font as HGDIOBJ);
    SetBkMode(mem, TRANSPARENT);
    SetTextColor(mem, 0x00FF_FFFF);
    let mut box_rect = r(0, 0, width, height);
    DrawTextW(
        mem,
        wide.as_ptr(),
        -1,
        &mut box_rect,
        DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | align,
    );
    if let Some((at, rising)) = arrow_at(&wide) {
        draw_trend_arrow(mem, pixels, width, height, &wide, at, rising, align);
    }
    SelectObject(mem, old_font);

    let bg_r = background & 0xff;
    let bg_g = (background >> 8) & 0xff;
    let bg_b = (background >> 16) & 0xff;
    let fg_r = color & 0xff;
    let fg_g = (color >> 8) & 0xff;
    let fg_b = (color >> 16) & 0xff;
    for pixel in pixels.iter_mut() {
        let a = coverage_ink(*pixel) as f32 / 255.0;
        let mix = |fg: u32, bg: u32| (fg as f32 * a + bg as f32 * (1.0 - a)).round() as u32;
        let rr = mix(fg_r, bg_r);
        let gg = mix(fg_g, bg_g);
        let bb = mix(fg_b, bg_b);
        *pixel = 0xff00_0000 | (rr << 16) | (gg << 8) | bb;
    }
    BitBlt(dc, rect.left, rect.top, width, height, mem, 0, 0, SRCCOPY);
    SelectObject(mem, old);
    DeleteObject(dib as HGDIOBJ);
    DeleteDC(mem);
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
    if window.right - window.left == width + frame_w
        && window.bottom - window.top == height + frame_h
    {
        return;
    }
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
