//! The controls: buttons, segmented options, toggles and fields.
//!
//! Each control is a real Win32 child window drawn by the parent's WM_DRAWITEM
//! handler. A small subclass adds what an owner-drawn button lacks: hover and
//! focus changes.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use crate::ui::gfx;
use crate::ui::theme::{scale, Fonts, Theme};
use crate::win32::*;

/// The control under the pointer, and the edit box that has the caret.
static HOVER: AtomicIsize = AtomicIsize::new(0);
static FOCUSED_EDIT: AtomicIsize = AtomicIsize::new(0);
/// True after a Tab key press, until a mouse click clears it. Focus rings show
/// only in this mode, so the mouse never leaves a ring behind.
static KEYBOARD_NAV: AtomicBool = AtomicBool::new(false);

/// Record whether the user is moving with the Tab key.
pub fn set_keyboard_nav(on: bool) {
    KEYBOARD_NAV.store(on, Ordering::Relaxed);
}

pub fn keyboard_nav() -> bool {
    KEYBOARD_NAV.load(Ordering::Relaxed)
}

/// Whether the field drawn around `edit` should show the focus mark.
pub fn edit_focused(edit: HWND) -> bool {
    keyboard_nav() && FOCUSED_EDIT.load(Ordering::Relaxed) == edit as isize
}

unsafe fn track_leave(hwnd: HWND) {
    let mut track = TRACKMOUSEEVENT {
        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    TrackMouseEvent(&mut track);
}

unsafe extern "system" fn button_skin_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    let previous = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    match msg {
        WM_MOUSEMOVE => {
            if HOVER.load(Ordering::Relaxed) != hwnd as isize {
                let old = HOVER.swap(hwnd as isize, Ordering::Relaxed);
                if old != 0 {
                    InvalidateRect(old as HWND, std::ptr::null(), 0);
                }
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            track_leave(hwnd);
        }
        WM_MOUSELEAVE => {
            if HOVER.load(Ordering::Relaxed) == hwnd as isize {
                HOVER.store(0, Ordering::Relaxed);
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            if KEYBOARD_NAV.swap(false, Ordering::Relaxed) {
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            let result = CallWindowProcW(previous, hwnd, msg, w, l);
            InvalidateRect(hwnd, std::ptr::null(), 0);
            return result;
        }
        WM_NCDESTROY => {
            if HOVER.load(Ordering::Relaxed) == hwnd as isize {
                HOVER.store(0, Ordering::Relaxed);
            }
        }
        _ => {}
    }
    CallWindowProcW(previous, hwnd, msg, w, l)
}

/// Track the pointer over a button and redraw it as the state changes.
pub unsafe fn skin_button(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    let previous = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, button_skin_proc as *const () as usize as isize);
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, previous);
}

unsafe extern "system" fn edit_skin_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let previous = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            if KEYBOARD_NAV.swap(false, Ordering::Relaxed) {
                let parent = GetParent(hwnd);
                if !parent.is_null() {
                    InvalidateRect(parent, std::ptr::null(), 0);
                }
            }
        }
        WM_SETFOCUS => {
            let result = CallWindowProcW(previous, hwnd, msg, w, l);
            FOCUSED_EDIT.store(hwnd as isize, Ordering::Relaxed);
            let parent = GetParent(hwnd);
            if !parent.is_null() {
                InvalidateRect(parent, std::ptr::null(), 0);
            }
            return result;
        }
        WM_KILLFOCUS => {
            let result = CallWindowProcW(previous, hwnd, msg, w, l);
            if FOCUSED_EDIT.load(Ordering::Relaxed) == hwnd as isize {
                FOCUSED_EDIT.store(0, Ordering::Relaxed);
            }
            let parent = GetParent(hwnd);
            if !parent.is_null() {
                InvalidateRect(parent, std::ptr::null(), 0);
            }
            return result;
        }
        WM_NCDESTROY => {
            if FOCUSED_EDIT.load(Ordering::Relaxed) == hwnd as isize {
                FOCUSED_EDIT.store(0, Ordering::Relaxed);
            }
        }
        _ => {}
    }
    CallWindowProcW(previous, hwnd, msg, w, l)
}

/// Let the window around a borderless edit draw its focus mark.
pub unsafe fn skin_edit(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    let previous = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, edit_skin_proc as *const () as usize as isize);
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, previous);
}

/// The state an owner-drawn control is in right now.
struct State {
    hover: bool,
    pressed: bool,
    focused: bool,
    disabled: bool,
}

unsafe fn item_state(item: &DRAWITEMSTRUCT) -> State {
    State {
        hover: HOVER.load(Ordering::Relaxed) == item.hwndItem as isize,
        pressed: item.itemState & ODS_SELECTED != 0,
        focused: keyboard_nav() && GetFocus() == item.hwndItem,
        disabled: item.itemState & ODS_DISABLED != 0,
    }
}

/// The neutral fill of a control in its current state.
fn neutral(theme: &Theme, state: &State) -> COLORREF {
    if state.pressed {
        theme.control_pressed
    } else if state.hover {
        theme.control_hover
    } else {
        theme.control
    }
}

/// The accent fill of a control in its current state.
fn accent(theme: &Theme, state: &State) -> COLORREF {
    if state.pressed {
        theme.accent_pressed
    } else if state.hover {
        theme.accent_hover
    } else {
        theme.accent
    }
}

/// Thickness of the field's focus outline: one pixel thinner than the old
/// 2 px design underline, and never thinner than the 1 px box outline.
pub fn focus_thickness(dpi: u32) -> i32 {
    (scale(2, dpi) - 1).max(1)
}

/// A 2 px focus ring just inside `rect`, with `fill` inside it.
unsafe fn focus_ring(dc: HDC, rect: RECT, radius: i32, ring: COLORREF, fill: COLORREF, dpi: u32) {
    gfx::ring_round(
        dc,
        gfx::inset(rect, scale(2, dpi), scale(2, dpi)),
        (radius - scale(1, dpi)).max(1),
        scale(2, dpi),
        ring,
        fill,
    );
}

#[derive(Clone, Copy, PartialEq)]
pub enum Face {
    Primary,
    Standard,
}

/// The lone + and − glyphs sit on the font's math axis, below the centre of
/// the line box. Lift them so their ink sits in the middle of the button.
fn symbol_lift(dpi: u32) -> i32 {
    (((dpi as i32) - 60) / 24).max(1)
}

/// A push button, 4 px corners and one hairline, with a chevron when it opens
/// a list. The primary face is the accent fill; all others are neutral.
pub unsafe fn draw_button(
    item: &DRAWITEMSTRUCT,
    theme: &Theme,
    fonts: &Fonts,
    face: Face,
    label: &str,
    chevron: bool,
    background: COLORREF,
) {
    let dc = item.hDC;
    let rect = item.rcItem;
    let state = item_state(item);
    let dpi = GetDpiForWindow(item.hwndItem).max(96);
    let radius = scale(4, dpi);
    let primary = face == Face::Primary;

    // The corners outside the rounded fill must match what surrounds the
    // control, or the system background shows through as white notches.
    gfx::fill(dc, rect, background);

    let (fill, text) = if state.disabled {
        (theme.control, theme.text_disabled)
    } else if primary {
        (accent(theme, &state), theme.on_accent)
    } else {
        (neutral(theme, &state), theme.text)
    };

    gfx::fill_round(dc, rect, radius, fill);
    if !primary || state.disabled {
        gfx::stroke_round(dc, rect, radius, theme.control_line);
    }
    if state.focused && !state.disabled {
        let ring = if primary { theme.on_accent } else { theme.focus };
        focus_ring(dc, rect, radius, ring, fill, dpi);
    }

    if chevron {
        let pad = scale(12, dpi);
        let box_rect = gfx::r(
            rect.left + pad,
            rect.top,
            rect.right - pad - scale(12, dpi),
            rect.bottom,
        );
        gfx::text_fit(dc, fonts.body, label, box_rect, text, fill, DT_LEFT | DT_END_ELLIPSIS);
        let glyph = if state.disabled {
            theme.text_disabled
        } else {
            theme.text_secondary
        };
        // Smooth 45-degree chevron, centred on the button's vertical midline.
        // The exact scale keeps the two arms equal at every DPI.
        let s = dpi as f32 / 96.0;
        let cx = rect.right as f32 - 16.0 * s;
        let cy = (rect.top + rect.bottom) as f32 / 2.0;
        let half = 4.0 * s;
        let drop = 2.0 * s;
        let stroke = 1.5 * s;
        let reach = stroke / 2.0 + 1.5;
        let canvas_rect = gfx::r(
            (cx - half - reach).floor() as i32,
            (cy - drop - reach).floor() as i32,
            (cx + half + reach).ceil() as i32,
            (cy + drop + reach).ceil() as i32,
        );
        if let Some(mut canvas) = gfx::Canvas::new(canvas_rect, fill) {
            canvas.stroke_polyline(
                &[(cx - half, cy - drop), (cx, cy + drop), (cx + half, cy - drop)],
                stroke,
                glyph,
            );
            canvas.blit(dc);
        }
    } else {
        let pad = scale(4, dpi);
        let mut box_rect = gfx::r(rect.left + pad, rect.top, rect.right - pad, rect.bottom);
        if label == "+" || label == "\u{2212}" {
            let lift = symbol_lift(dpi);
            box_rect.top -= lift;
            box_rect.bottom -= lift;
        }
        gfx::text_fit(dc, fonts.body, label, box_rect, text, fill, DT_CENTER | DT_END_ELLIPSIS);
    }
}

/// A joined segment of the segmented control. The chosen segment takes the lime
/// accent with deep forest text. Only the outer ends of the group are rounded;
/// the extended box is cut by the child window.
pub unsafe fn draw_segment(
    item: &DRAWITEMSTRUCT,
    theme: &Theme,
    fonts: &Fonts,
    label: &str,
    selected: bool,
    first: bool,
    last: bool,
    background: COLORREF,
) {
    let dc = item.hDC;
    let rect = item.rcItem;
    let state = item_state(item);
    let dpi = GetDpiForWindow(item.hwndItem).max(96);
    let radius = scale(4, dpi);

    gfx::fill(dc, rect, background);

    let (fill, text) = if state.disabled {
        (theme.control, theme.text_disabled)
    } else if selected {
        (accent(theme, &state), theme.on_accent)
    } else {
        (neutral(theme, &state), theme.text)
    };

    let (left, right) = if first && last {
        (rect.left, rect.right)
    } else if first {
        (rect.left, rect.right + radius)
    } else if last {
        (rect.left - radius, rect.right)
    } else {
        (rect.left - radius, rect.right + radius)
    };
    let draw_rect = gfx::r(left, rect.top, right, rect.bottom);
    gfx::fill_round(dc, draw_rect, radius, fill);
    gfx::stroke_round(dc, draw_rect, radius, theme.control_line);

    if state.focused && !state.disabled {
        let ring = if selected { theme.on_accent } else { theme.focus };
        focus_ring(dc, rect, radius, ring, fill, dpi);
    }

    let box_rect = gfx::inset(rect, scale(4, dpi), 0);
    gfx::text_fit(dc, fonts.body, label, box_rect, text, fill, DT_CENTER);
}

/// The Windows 11 toggle switch: a 40 x 20 track with a knob that fills most
/// of its height, drawn in the middle of its child window so the focus ring has
/// room around it. The track, ring and knob are drawn on a small pixel canvas
/// with anti-aliased edges, so the curves are smooth. The on state takes the
/// lime accent with a deep forest knob. The child window sits on a card, so its
/// own fill is the card colour.
pub unsafe fn draw_toggle(item: &DRAWITEMSTRUCT, theme: &Theme, on: bool) {
    let dc = item.hDC;
    let rect = item.rcItem;
    let state = item_state(item);
    let dpi = GetDpiForWindow(item.hwndItem).max(96);

    let Some(mut canvas) = gfx::Canvas::new(rect, theme.card) else {
        return;
    };

    let track_w = scale(40, dpi);
    let track_h = scale(20, dpi);
    let left = rect.left + ((rect.right - rect.left) - track_w) / 2;
    let top = rect.top + ((rect.bottom - rect.top) - track_h) / 2;
    let track = gfx::r(left, top, left + track_w, top + track_h);
    let radius = track_h / 2;

    if state.focused {
        let outer = gfx::expand(track, scale(4, dpi));
        canvas.ring_round(
            outer,
            radius + scale(4, dpi),
            scale(2, dpi),
            theme.focus,
        );
    }

    let (fill, knob) = if state.disabled {
        (theme.control, theme.text_disabled)
    } else if on {
        (accent(theme, &state), theme.on_accent)
    } else {
        (neutral(theme, &state), theme.text_secondary)
    };

    canvas.fill_round(track, radius, fill);
    if !on || state.disabled {
        canvas.ring_round(track, radius, 1, theme.control_line);
    }
    // The knob is as tall as the track less one equal pad top and bottom, so
    // the padding around it stays the same on every side.
    let pad = scale(2, dpi);
    let knob_w = (track_h - 2 * pad).max(1);
    let kx = if on {
        track.right - pad - knob_w
    } else {
        track.left + pad
    };
    let ky = track.top + pad;
    canvas.fill_circle(gfx::r(kx, ky, kx + knob_w, ky + knob_w), knob);

    canvas.blit(dc);
}

/// Center a borderless edit on one line of text inside its field, so the text
/// and the caret sit in the middle of the box, not at the top. A single-line
/// edit pins its text to the top of its window, so the window itself is only
/// as tall as the line.
pub unsafe fn place_field(edit: HWND, field: RECT, dpi: u32, font: HFONT) {
    let dc = GetDC(edit);
    let measured = if dc.is_null() {
        0
    } else {
        let height = gfx::line_height(dc, font);
        ReleaseDC(edit, dc);
        height
    };
    let line = if measured > 0 {
        measured
    } else {
        scale(20, dpi)
    };
    let top = field.top + (field.bottom - field.top - line) / 2;
    let border = focus_thickness(dpi);
    gfx::place(
        edit,
        gfx::r(field.left + border, top, field.right - border, top + line),
    );
    let pad = scale(9, dpi);
    let margins = ((pad as isize) << 16) | pad as isize;
    SendMessageW(edit, EM_SETMARGINS, EC_LEFTMARGIN | EC_RIGHTMARGIN, margins);
}

/// The field around a borderless edit: a rounded fill and hairline. When the
/// edit has the caret and the user is on the keyboard, a full focus outline
/// takes the edge of the whole box in place of the hairline.
pub unsafe fn draw_field(dc: HDC, rect: RECT, focused: bool, theme: &Theme, dpi: u32) {
    let radius = scale(4, dpi);
    if focused {
        let thickness = focus_thickness(dpi);
        gfx::ring_round(
            dc,
            rect,
            radius,
            thickness,
            theme.focus,
            theme.control,
        );
    } else {
        gfx::fill_round(dc, rect, radius, theme.control);
        gfx::stroke_round(dc, rect, radius, theme.control_line);
    }
}

#[cfg(test)]
mod tests {
    use super::symbol_lift;

    #[test]
    fn lone_math_symbols_lift_for_each_scale() {
        assert_eq!(symbol_lift(96), 1);
        assert_eq!(symbol_lift(120), 2);
        assert_eq!(symbol_lift(144), 3);
    }
}
