//! The Settings window: every setting in one place, with the readout drawn
//! above them as the taskbar will show it.
//!
//! The window paints its own background, cards, labels, dividers and field
//! outlines. The interactive parts are real child controls (owner-drawn
//! buttons, toggles and a borderless edit), so Tab, the keyboard and a screen
//! reader keep working.

use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{Arc, Mutex};

use crate::config::{Config, Label};
use crate::link::status_url;
use crate::ui::controls::{self, Face};
use crate::ui::gfx::{self, r};
use crate::ui::picker;
use crate::ui::theme::{scale, Fonts, Theme};
use crate::win::{
    app_icon, autostart_enabled, dark_caption, dark_scrollbar, is_null, no_hmenu, no_hwnd,
    rounded_corners, set_autostart, settings_changed, system_is_light, App, APP,
};
use crate::win32::*;
use crate::widget;

const SETTINGS_CLASS: &str = "ExchangeTraySettings";
const SNAPSHOT_CLASS: &str = "ExchangeTraySettingsSnapshot";
const SNAPSHOT_TIMER: usize = 0x534E_4150;
/// The Test button's worker has an answer for the settings window.
const WM_APP_TEST_DONE: u32 = WM_APP + 4;
/// Shown in the Feed card while the address is empty, so a fresh install says
/// what is still needed before the app can show a rate.
const EMPTY_FEED_HINT: &str =
    "You need your own rate feed. Set it up first, then paste its address here.";

/// The settings window's controls. Its own range, away from the menu ids.
const IDS_FROM: usize = 301;
const IDS_TO: usize = 302;
const IDS_SWAP: usize = 314;
const IDS_LABEL_CODE: usize = 303;
const IDS_LABEL_PAIR: usize = 304;
const IDS_LABEL_SIGNS: usize = 305;
const IDS_DEC_MINUS: usize = 306;
const IDS_DEC_PLUS: usize = 308;
const IDS_TREND: usize = 309;
const IDS_FEED: usize = 310;
const IDS_TEST: usize = 311;
const IDS_AUTOSTART: usize = 313;

/// Where every part of the window sits, in device pixels for one DPI.
#[derive(Clone, Copy)]
pub struct Layout {
    pub width: i32,
    pub height: i32,
    pub title: RECT,
    pub head_preview: RECT,
    pub preview_card: RECT,
    pub head_currencies: RECT,
    pub currencies_card: RECT,
    pub from_caption: RECT,
    pub from: RECT,
    pub swap: RECT,
    pub to_caption: RECT,
    pub to: RECT,
    pub head_display: RECT,
    pub display_card: RECT,
    pub label: RECT,
    pub segment_code: RECT,
    pub segment_pair: RECT,
    pub segment_signs: RECT,
    pub divider_1: RECT,
    pub decimals_label: RECT,
    pub dec_minus: RECT,
    pub dec_value: RECT,
    pub dec_plus: RECT,
    pub divider_2: RECT,
    pub trend_label: RECT,
    pub trend_toggle: RECT,
    pub head_feed: RECT,
    pub feed_card: RECT,
    pub feed_caption: RECT,
    pub feed_field: RECT,
    pub test: RECT,
    pub status: RECT,
    pub head_startup: RECT,
    pub startup_card: RECT,
    pub startup_label: RECT,
    pub autostart_toggle: RECT,
    pub save: RECT,
    pub cancel: RECT,
}

/// Lay the window out for one DPI. `extra_lines` is the number of status lines
/// above one; the feed card and everything under it move down 16 px per line.
pub fn layout(dpi: u32, extra_lines: usize) -> Layout {
    let u = |px: i32| scale(px, dpi);
    let extra_units = 16 * extra_lines as i32;
    let divider_h = scale(1, dpi).max(1);

    let feed_field = r(u(40), u(498), u(392), u(530));

    Layout {
        width: u(520),
        height: u(736 + extra_units),
        title: r(u(24), u(24), u(496), u(52)),
        head_preview: r(u(24), u(64), u(496), u(84)),
        preview_card: r(u(24), u(88), u(496), u(128)),
        head_currencies: r(u(24), u(148), u(496), u(168)),
        currencies_card: r(u(24), u(172), u(496), u(244)),
        from_caption: r(u(36), u(180), u(232), u(196)),
        from: r(u(36), u(200), u(232), u(232)),
        swap: r(u(244), u(200), u(276), u(232)),
        to_caption: r(u(288), u(180), u(484), u(196)),
        to: r(u(288), u(200), u(484), u(232)),
        head_display: r(u(24), u(264), u(496), u(284)),
        display_card: r(u(24), u(288), u(496), u(420)),
        label: r(u(40), u(300), u(212), u(320)),
        segment_code: r(u(252), u(294), u(328), u(326)),
        segment_pair: r(u(328), u(294), u(404), u(326)),
        segment_signs: r(u(404), u(294), u(480), u(326)),
        divider_1: r(u(40), u(332), u(480), u(332) + divider_h),
        decimals_label: r(u(40), u(344), u(240), u(364)),
        dec_minus: r(u(376), u(338), u(408), u(370)),
        dec_value: r(u(408), u(338), u(448), u(370)),
        dec_plus: r(u(448), u(338), u(480), u(370)),
        divider_2: r(u(40), u(376), u(480), u(376) + divider_h),
        trend_label: r(u(40), u(388), u(420), u(408)),
        trend_toggle: r(u(432), u(384), u(480), u(412)),
        head_feed: r(u(24), u(440), u(496), u(460)),
        feed_card: r(u(24), u(464), u(496), u(568 + extra_units)),
        feed_caption: r(u(40), u(476), u(480), u(492)),
        feed_field,
        test: r(u(400), u(498), u(480), u(530)),
        status: r(u(40), u(536), u(480), u(552 + extra_units)),
        head_startup: r(
            u(24),
            u(584 + extra_units),
            u(496),
            u(604 + extra_units),
        ),
        startup_card: r(u(24), u(608 + extra_units), u(496), u(660 + extra_units)),
        startup_label: r(
            u(40),
            u(624 + extra_units),
            u(420),
            u(644 + extra_units),
        ),
        autostart_toggle: r(
            u(432),
            u(620 + extra_units),
            u(480),
            u(648 + extra_units),
        ),
        save: r(u(296), u(680 + extra_units), u(392), u(712 + extra_units)),
        cancel: r(u(400), u(680 + extra_units), u(496), u(712 + extra_units)),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum StatusKind {
    Neutral,
    Ok,
    Problem,
}

pub(crate) struct Settings {
    pub(crate) hwnd: HWND,
    pub(crate) from: HWND,
    pub(crate) swap: HWND,
    pub(crate) to: HWND,
    pub(crate) dpi: u32,
    pub(crate) dark: bool,
    pub(crate) codes: Vec<String>,
    pub(crate) from_code: String,
    pub(crate) to_code: String,
    base: Config,
    label: Label,
    decimals: usize,
    trend_on: bool,
    autostart_on: bool,
    preview_line: String,
    status_kind: StatusKind,
    status_has_text: bool,
    status_lines: usize,
    seg_code: HWND,
    seg_pair: HWND,
    seg_signs: HWND,
    dec_minus: HWND,
    dec_plus: HWND,
    trend: HWND,
    feed_label: HWND,
    feed: HWND,
    test: HWND,
    status_box: HWND,
    autostart: HWND,
    save: HWND,
    cancel: HWND,
    fonts: Fonts,
    theme: Theme,
    brush_edit: HBRUSH,
    brush_card: HBRUSH,
    layout: Layout,
    scroll: i32,
    content_view: i32,
    max_scroll: i32,
    hinst: HINSTANCE,
    dpi_changing: bool,
    snapshot: HWND,
    snapshot_shown: bool,
    test_result: Arc<Mutex<Option<(bool, String)>>>,
    testing: bool,
    result: Option<Config>,
}

pub(crate) static SETTINGS: AtomicPtr<Settings> = AtomicPtr::new(std::ptr::null_mut());

fn toggle_name(name: &str, on: bool) -> String {
    format!("{name}: {}", if on { "on" } else { "off" })
}

unsafe fn set_text(hwnd: HWND, text: &str) {
    let wide = widget::wide(text);
    SendMessageW(hwnd, WM_SETTEXT, 0, wide.as_ptr() as isize);
}

unsafe fn apply_fonts(s: &Settings) {
    for (control, font) in [
        (s.feed, s.fonts.body),
        (s.feed_label, s.fonts.caption),
        (s.status_box, s.fonts.caption),
    ] {
        if !is_null(control) {
            SendMessageW(control, WM_SETFONT, font as usize, 1);
        }
    }
}

fn footer_height(l: &Layout) -> i32 {
    l.height - l.startup_card.bottom
}

fn content_height(l: &Layout) -> i32 {
    l.startup_card.bottom
}

/// The visible client height, the content viewport above the pinned footer, and
/// the maximum scroll offset for a work area that cannot hold the whole layout.
fn viewport_for(l: &Layout, max_client: i32) -> (i32, i32, i32) {
    let footer = footer_height(l);
    let viewport = l.height.min(max_client).max(footer);
    let content_view = (viewport - footer).max(0);
    let max_scroll = (content_height(l) - content_view).max(0);
    (viewport, content_view, max_scroll)
}

/// Save and Cancel stay pinned at the bottom of the visible content viewport.
fn footer_buttons(l: &Layout, content_view: i32) -> (RECT, RECT) {
    let gap = l.save.top - l.startup_card.bottom;
    let button_h = l.save.bottom - l.save.top;
    let save = r(
        l.save.left,
        content_view + gap,
        l.save.right,
        content_view + gap + button_h,
    );
    let cancel = r(
        l.cancel.left,
        content_view + gap,
        l.cancel.right,
        content_view + gap + button_h,
    );
    (save, cancel)
}

unsafe fn max_client_height(hwnd: HWND) -> i32 {
    let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
    let mut info: MONITORINFO = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if monitor.is_null() || GetMonitorInfoW(monitor, &mut info) == 0 {
        return i32::MAX;
    }
    let work_h = info.rcWork.bottom - info.rcWork.top;
    let mut window: RECT = std::mem::zeroed();
    let mut client: RECT = std::mem::zeroed();
    if GetWindowRect(hwnd, &mut window) == 0 || GetClientRect(hwnd, &mut client) == 0 {
        return work_h;
    }
    let frame_h = (window.bottom - window.top) - (client.bottom - client.top);
    (work_h - frame_h).max(0)
}

unsafe fn child_rect_in_parent(child: HWND, parent: HWND) -> RECT {
    let mut rect: RECT = std::mem::zeroed();
    GetWindowRect(child, &mut rect);
    let mut points = [
        POINT {
            x: rect.left,
            y: rect.top,
        },
        POINT {
            x: rect.right,
            y: rect.bottom,
        },
    ];
    MapWindowPoints(no_hwnd(), parent, points.as_mut_ptr(), 2);
    r(points[0].x, points[0].y, points[1].x, points[1].y)
}

/// Keep a child control inside the content viewport. A fully hidden control is
/// moved off-screen but stays in the Tab order; a partly visible one is clipped
/// to the part above the footer.
unsafe fn clip_rect_to_content(hwnd: HWND, rect: RECT, content_view: i32) {
    let visible_top = rect.top.max(0);
    let visible_bottom = rect.bottom.min(content_view);
    if visible_bottom <= visible_top {
        SetWindowPos(
            hwnd,
            no_hwnd(),
            rect.left,
            -10000,
            rect.right - rect.left,
            rect.bottom - rect.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        SetWindowRgn(hwnd, std::ptr::null_mut(), 1);
        return;
    }
    SetWindowPos(
        hwnd,
        no_hwnd(),
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
    if visible_top == rect.top && visible_bottom == rect.bottom {
        SetWindowRgn(hwnd, std::ptr::null_mut(), 1);
    } else {
        let region = CreateRectRgn(
            0,
            visible_top - rect.top,
            rect.right - rect.left,
            visible_bottom - rect.top,
        );
        if !region.is_null() && SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region as HGDIOBJ);
        }
    }
}

unsafe fn place_scrolled(hwnd: HWND, rect: RECT, scroll: i32, content_view: i32) {
    let placed = r(
        rect.left,
        rect.top - scroll,
        rect.right,
        rect.bottom - scroll,
    );
    clip_rect_to_content(hwnd, placed, content_view);
}

fn content_control_rect(s: &Settings, hwnd: HWND) -> Option<RECT> {
    let l = &s.layout;
    if hwnd == s.from {
        Some(l.from)
    } else if hwnd == s.swap {
        Some(l.swap)
    } else if hwnd == s.to {
        Some(l.to)
    } else if hwnd == s.seg_code {
        Some(l.segment_code)
    } else if hwnd == s.seg_pair {
        Some(l.segment_pair)
    } else if hwnd == s.seg_signs {
        Some(l.segment_signs)
    } else if hwnd == s.dec_minus {
        Some(l.dec_minus)
    } else if hwnd == s.dec_plus {
        Some(l.dec_plus)
    } else if hwnd == s.trend {
        Some(l.trend_toggle)
    } else if hwnd == s.feed_label {
        Some(l.feed_caption)
    } else if hwnd == s.feed {
        Some(l.feed_field)
    } else if hwnd == s.test {
        Some(l.test)
    } else if hwnd == s.status_box {
        Some(l.status)
    } else if hwnd == s.autostart {
        Some(l.autostart_toggle)
    } else {
        None
    }
}

unsafe fn scroll_to(s: &mut Settings, next: i32) {
    let next = next.clamp(0, s.max_scroll);
    if next != s.scroll {
        s.scroll = next;
        apply_layout(s);
        redraw(s);
    }
}

/// Keep the focused control and a visible Feed status line above the footer.
fn scroll_for_focus(
    scroll: i32,
    control: &RECT,
    status_bottom: Option<i32>,
    content_view: i32,
) -> i32 {
    let mut next = scroll;
    if control.top < scroll {
        next = control.top;
    } else if control.bottom > scroll + content_view {
        next = control.bottom - content_view;
    }
    if let Some(bottom) = status_bottom {
        if bottom > next + content_view {
            next = bottom - content_view;
        }
    }
    next
}

unsafe fn ensure_focus_visible(s: &mut Settings) {
    let focus = GetFocus();
    if focus.is_null() {
        return;
    }
    let Some(rect) = content_control_rect(s, focus) else {
        return;
    };
    let status_bottom = s.status_has_text.then_some(s.layout.status.bottom);
    scroll_to(
        s,
        scroll_for_focus(s.scroll, &rect, status_bottom, s.content_view),
    );
}

unsafe fn scroll_wheel(s: &mut Settings, wparam: WPARAM) {
    if s.max_scroll <= 0 {
        return;
    }
    let delta = ((wparam >> 16) as u16 as i16) as i32;
    if delta == 0 {
        return;
    }
    let step = scale(60, s.dpi);
    scroll_to(s, s.scroll - delta * step / 120);
}

unsafe fn apply_layout(s: &mut Settings) {
    let l = layout(s.dpi, s.status_lines.saturating_sub(1));
    let max_client = max_client_height(s.hwnd);
    let (viewport, content_view, max_scroll) = viewport_for(&l, max_client);
    s.scroll = s.scroll.clamp(0, max_scroll);
    s.layout = l;
    s.content_view = content_view;
    s.max_scroll = max_scroll;

    let needs_scrollbar = max_scroll > 0;
    ShowScrollBar(s.hwnd, SB_VERT, needs_scrollbar as BOOL);
    if needs_scrollbar {
        let mut info: SCROLLINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SCROLLINFO>() as u32;
        info.fMask = SIF_RANGE | SIF_PAGE | SIF_POS;
        info.nMin = 0;
        info.nMax = content_height(&l) - 1;
        info.nPage = content_view.max(1) as u32;
        info.nPos = s.scroll;
        SetScrollInfo(s.hwnd, SB_VERT, &info, 1);
    }

    let scroll = s.scroll;
    let view = s.content_view;
    place_scrolled(s.from, l.from, scroll, view);
    place_scrolled(s.swap, l.swap, scroll, view);
    place_scrolled(s.to, l.to, scroll, view);
    place_scrolled(s.seg_code, l.segment_code, scroll, view);
    place_scrolled(s.seg_pair, l.segment_pair, scroll, view);
    place_scrolled(s.seg_signs, l.segment_signs, scroll, view);
    place_scrolled(s.dec_minus, l.dec_minus, scroll, view);
    place_scrolled(s.dec_plus, l.dec_plus, scroll, view);
    place_scrolled(s.trend, l.trend_toggle, scroll, view);
    place_scrolled(s.feed_label, l.feed_caption, scroll, view);
    let field = r(
        l.feed_field.left,
        l.feed_field.top - scroll,
        l.feed_field.right,
        l.feed_field.bottom - scroll,
    );
    controls::place_field(s.feed, field, s.dpi, s.fonts.body);
    let edit_rect = child_rect_in_parent(s.feed, s.hwnd);
    clip_rect_to_content(s.feed, edit_rect, view);
    place_scrolled(s.test, l.test, scroll, view);
    place_scrolled(s.status_box, l.status, scroll, view);
    place_scrolled(s.autostart, l.autostart_toggle, scroll, view);

    let (save, cancel) = footer_buttons(&l, s.content_view);
    gfx::place(s.save, save);
    gfx::place(s.cancel, cancel);
    gfx::fit_client(s.hwnd, l.width, viewport);
}

unsafe extern "system" fn collect_monitor(
    monitor: HMONITOR,
    _hdc: HDC,
    _clip: *mut RECT,
    data: LPARAM,
) -> BOOL {
    let monitors = &mut *(data as *mut Vec<HMONITOR>);
    monitors.push(monitor);
    1
}

/// Which DPI Windows will choose for a window moved to `(left, top)`.
unsafe fn predicted_dpi(hwnd: HWND, s: &Settings, left: i32, top: i32) -> Option<u32> {
    let mut monitors: Vec<HMONITOR> = Vec::new();
    EnumDisplayMonitors(
        std::ptr::null_mut(),
        std::ptr::null(),
        Some(collect_monitor),
        &mut monitors as *mut Vec<HMONITOR> as LPARAM,
    );
    let extra = s.status_lines.saturating_sub(1);
    for monitor in monitors {
        let Some(dpi) = crate::win::dpi_for_monitor(monitor) else {
            continue;
        };
        let l = layout(dpi, extra);
        let (outer_w, outer_h) = window_size_for_client(hwnd, dpi, l.width, l.height);
        let point = POINT {
            x: left + outer_w / 2,
            y: top + outer_h / 2,
        };
        if MonitorFromPoint(point, MONITOR_DEFAULTTONULL) == monitor {
            return Some(dpi);
        }
    }
    None
}

/// Outer window size for a wanted client area at `dpi`.
unsafe fn window_size_for_client(hwnd: HWND, dpi: u32, width: i32, height: i32) -> (i32, i32) {
    let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
    let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    let mut rect = r(0, 0, width, height);
    if crate::win::adjust_window_rect_for_dpi(&mut rect, style, 0, ex_style, dpi) {
        return (
            (rect.right - rect.left).max(width),
            (rect.bottom - rect.top).max(height),
        );
    }
    let mut outer: RECT = std::mem::zeroed();
    let mut client: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut outer);
    GetClientRect(hwnd, &mut client);
    let frame_w = (outer.right - outer.left) - (client.right - client.left);
    let frame_h = (outer.bottom - outer.top) - (client.bottom - client.top);
    (width + frame_w, height + frame_h)
}

unsafe fn redraw(s: &Settings) {
    RedrawWindow(
        s.hwnd,
        std::ptr::null(),
        std::ptr::null_mut(),
        RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
    );
}

/// Repaint during a DPI change before the snapshot cover is removed.
unsafe fn redraw_now(s: &Settings) {
    RedrawWindow(
        s.hwnd,
        std::ptr::null(),
        std::ptr::null_mut(),
        RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
    );
}

fn feed_address_missing(feed_url: &str) -> bool {
    feed_url.trim().is_empty()
}

unsafe fn draft(s: &Settings) -> Config {
    let mut cfg = s.base.clone();
    cfg.from = s.from_code.clone();
    cfg.to = s.to_code.clone();
    cfg.decimals = s.decimals;
    cfg.set_label(s.label);
    cfg.show_trend = s.trend_on;
    cfg.feed_url = gfx::control_text(s.feed).trim().to_string();
    cfg
}

unsafe fn refresh_preview(s: &mut Settings) {
    let p = APP.load(Ordering::Relaxed);
    if p.is_null() {
        return;
    }
    let line = (*p).shared.preview(&draft(s));
    s.preview_line = line;
    InvalidateRect(s.hwnd, std::ptr::null(), 0);
}

unsafe fn set_status(s: &mut Settings, text: &str, kind: StatusKind) {
    let line_h = scale(16, s.dpi).max(1);
    let width = (s.layout.status.right - s.layout.status.left).max(1);
    let height = if text.is_empty() {
        0
    } else {
        let dc = GetDC(s.hwnd);
        let measured = if dc.is_null() {
            line_h
        } else {
            gfx::wrapped_height(dc, s.fonts.caption, text, width)
        };
        if !dc.is_null() {
            ReleaseDC(s.hwnd, dc);
        }
        measured
    };
    let lines = ((height + line_h - 1) / line_h).max(1) as usize;
    s.status_kind = kind;
    s.status_has_text = !text.is_empty();
    set_text(s.status_box, text);
    if lines != s.status_lines {
        s.status_lines = lines;
        apply_layout(s);
        redraw(s);
    } else {
        InvalidateRect(s.status_box, std::ptr::null(), 1);
    }
}

unsafe fn refresh_segments(s: &Settings) {
    for segment in [s.seg_code, s.seg_pair, s.seg_signs] {
        InvalidateRect(segment, std::ptr::null(), 0);
    }
}

/// Only the selected segment takes a Tab stop; the arrow keys move inside the group.
unsafe fn update_segment_tabstops(s: &Settings) {
    for (segment, selected) in [
        (s.seg_code, s.label == Label::Code),
        (s.seg_pair, s.label == Label::Pair),
        (s.seg_signs, s.label == Label::Signs),
    ] {
        let style = GetWindowLongW(segment, GWL_STYLE) as u32;
        let next = if selected {
            style | WS_TABSTOP
        } else {
            style & !WS_TABSTOP
        };
        SetWindowLongW(segment, GWL_STYLE, next as i32);
    }
}

unsafe fn update_decimals(s: &mut Settings) {
    EnableWindow(s.dec_minus, (s.decimals > 0) as BOOL);
    EnableWindow(s.dec_plus, (s.decimals < 8) as BOOL);
    InvalidateRect(s.dec_minus, std::ptr::null(), 0);
    InvalidateRect(s.dec_plus, std::ptr::null(), 0);
    InvalidateRect(s.hwnd, std::ptr::null(), 0);
    refresh_preview(s);
}

unsafe fn set_code(s: &mut Settings, from: bool, code: &str) {
    if from {
        s.from_code = code.to_string();
        set_text(s.from, &format!("From: {code}"));
        InvalidateRect(s.from, std::ptr::null(), 0);
    } else {
        s.to_code = code.to_string();
        set_text(s.to, &format!("To: {code}"));
        InvalidateRect(s.to, std::ptr::null(), 0);
    }
    refresh_preview(s);
}

/// The picker chose a code: show it on the From or To button and redraw the preview.
pub(crate) unsafe fn picker_pick(from: bool, code: &str) {
    let ptr = SETTINGS.load(Ordering::Relaxed);
    if ptr.is_null() {
        return;
    }
    set_code(&mut *ptr, from, code);
}

/// Exchange the From and To selections and refresh what the window shows.
/// The change stays in the dialog draft until Save, like any other setting.
unsafe fn swap_currencies(s: &mut Settings) {
    if s.from_code == s.to_code {
        return;
    }
    std::mem::swap(&mut s.from_code, &mut s.to_code);
    set_text(s.from, &format!("From: {}", s.from_code));
    set_text(s.to, &format!("To: {}", s.to_code));
    InvalidateRect(s.from, std::ptr::null(), 0);
    InvalidateRect(s.to, std::ptr::null(), 0);
    refresh_preview(s);
}

unsafe fn move_segment(s: &mut Settings, delta: isize) {
    let order = [Label::Code, Label::Pair, Label::Signs];
    let index = order.iter().position(|&label| label == s.label).unwrap_or(0) as isize;
    let next = (index + delta).rem_euclid(3) as usize;
    s.label = order[next];
    let target = match s.label {
        Label::Code => s.seg_code,
        Label::Pair => s.seg_pair,
        Label::Signs => s.seg_signs,
    };
    update_segment_tabstops(s);
    SetFocus(target);
    refresh_segments(s);
    refresh_preview(s);
}

unsafe fn save(s: &mut Settings) {
    let next = draft(s);
    if feed_address_missing(&next.feed_url) {
        set_status(s, EMPTY_FEED_HINT, StatusKind::Problem);
        SetFocus(s.feed);
        ensure_focus_visible(s);
        return;
    }
    if s.autostart_on != autostart_enabled() {
        set_autostart(s.autostart_on);
    }
    s.result = Some(next);
    DestroyWindow(s.hwnd);
}

unsafe fn start_test(s: &mut Settings) {
    if s.testing {
        return;
    }
    let url = gfx::control_text(s.feed).trim().to_string();
    if url.is_empty() {
        set_status(s, "Paste the feed address first.", StatusKind::Problem);
        return;
    }
    match status_url(&url) {
        Err(problem) => set_status(s, &problem, StatusKind::Problem),
        Ok(_) => {
            s.testing = true;
            set_status(s, "Testing the address...", StatusKind::Neutral);
            EnableWindow(s.test, 0);
            InvalidateRect(s.test, std::ptr::null(), 0);
            let slot = Arc::clone(&s.test_result);
            let target = s.hwnd as usize;
            std::thread::spawn(move || {
                let (ok, message) = match crate::link::test_feed(&url) {
                    Ok(()) => (true, "Connected. The feed accepted the key.".to_string()),
                    Err(problem) => (false, problem),
                };
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some((ok, message));
                }
                PostMessageW(target as HWND, WM_APP_TEST_DONE, 0, 0);
            });
        }
    }
}

unsafe fn draw_card(dc: HDC, rect: RECT, theme: &Theme, dpi: u32) {
    let radius = scale(4, dpi);
    gfx::fill_round(dc, rect, radius, theme.card);
    gfx::stroke_round(dc, rect, radius, theme.card_line);
}

unsafe fn left_text(
    dc: HDC,
    font: HFONT,
    text: &str,
    rect: RECT,
    color: COLORREF,
    background: COLORREF,
) {
    gfx::text_fit(dc, font, text, rect, color, background, DT_LEFT);
}

unsafe fn draw_client(s: &Settings, dc: HDC, client: RECT) {
    let theme = &s.theme;
    let fonts = &s.fonts;
    let l = &s.layout;
    let dpi = s.dpi;

    gfx::fill(dc, client, theme.window);
    let saved = SaveDC(dc);
    IntersectClipRect(dc, 0, 0, client.right, s.content_view);
    SetViewportOrgEx(dc, 0, -s.scroll, std::ptr::null_mut());
    left_text(dc, fonts.title, "Settings", l.title, theme.text, theme.window);

    draw_card(dc, l.preview_card, theme, dpi);
    let preview_pad = scale(12, dpi);
    let preview_rect = gfx::inset(l.preview_card, preview_pad, 0);
    let caption_rect = gfx::r(
        preview_rect.left,
        preview_rect.top,
        preview_rect.left + scale(200, dpi),
        preview_rect.bottom,
    );
    left_text(
        dc,
        fonts.caption,
        "In the notification area",
        caption_rect,
        theme.text_secondary,
        theme.card,
    );
    gfx::draw_tray_label(
        dc,
        preview_rect,
        fonts.preview,
        &s.preview_line,
        theme.text,
        theme.card,
        DT_RIGHT | DT_END_ELLIPSIS,
    );

    for (rect, label) in [
        (l.head_preview, "Preview"),
        (l.head_currencies, "Currencies"),
        (l.head_display, "Display"),
        (l.head_feed, "Feed"),
        (l.head_startup, "Startup"),
    ] {
        left_text(dc, fonts.header, label, rect, theme.text, theme.window);
    }

    draw_card(dc, l.currencies_card, theme, dpi);
    left_text(
        dc,
        fonts.caption,
        "From",
        l.from_caption,
        theme.text_secondary,
        theme.card,
    );
    left_text(
        dc,
        fonts.caption,
        "To",
        l.to_caption,
        theme.text_secondary,
        theme.card,
    );
    draw_card(dc, l.display_card, theme, dpi);
    left_text(dc, fonts.body, "Label", l.label, theme.text, theme.card);
    left_text(dc, fonts.body, "Decimals", l.decimals_label, theme.text, theme.card);
    let decimals = s.decimals.to_string();
    gfx::text_fit(
        dc,
        fonts.body,
        &decimals,
        l.dec_value,
        theme.text,
        theme.card,
        DT_CENTER,
    );
    left_text(
        dc,
        fonts.body,
        "Show up/down arrow",
        l.trend_label,
        theme.text,
        theme.card,
    );
    gfx::fill(dc, l.divider_1, theme.card_line);
    gfx::fill(dc, l.divider_2, theme.card_line);

    draw_card(dc, l.feed_card, theme, dpi);
    controls::draw_field(dc, l.feed_field, controls::edit_focused(s.feed), theme, dpi);

    draw_card(dc, l.startup_card, theme, dpi);
    left_text(
        dc,
        fonts.body,
        "Start with Windows",
        l.startup_label,
        theme.text,
        theme.card,
    );

    SetViewportOrgEx(dc, 0, 0, std::ptr::null_mut());
    if saved != 0 {
        RestoreDC(dc, saved);
    }
    gfx::fill(
        dc,
        r(0, s.content_view, client.right, client.bottom),
        theme.window,
    );
}

unsafe fn paint(s: &Settings, target: HDC) {
    let mut client: RECT = std::mem::zeroed();
    GetClientRect(s.hwnd, &mut client);
    let Some(buffer) = gfx::Buffer::new(target, client.right, client.bottom) else {
        return;
    };
    draw_client(s, buffer.dc(), client);
    buffer.flush(target);
}

/// Outer size the window needs at `dpi` when its top-left is `(left, top)`.
unsafe fn desired_outer(
    hwnd: HWND,
    dpi: u32,
    extra_lines: usize,
    left: i32,
    top: i32,
) -> (i32, i32) {
    let l = layout(dpi, extra_lines);
    let (full_w, full_h) = window_size_for_client(hwnd, dpi, l.width, l.height);
    let full_rect = r(left, top, left + full_w, top + full_h);
    let target_monitor = MonitorFromRect(&full_rect, MONITOR_DEFAULTTONEAREST);
    let mut work_h = i32::MAX;
    if !target_monitor.is_null() {
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(target_monitor, &mut info) != 0 {
            work_h = info.rcWork.bottom - info.rcWork.top;
        }
    }
    let frame_h = (full_h - l.height).max(0);
    let max_client = if work_h == i32::MAX {
        i32::MAX
    } else {
        (work_h - frame_h).max(0)
    };
    let (viewport, _, _) = viewport_for(&l, max_client);
    window_size_for_client(hwnd, dpi, l.width, viewport)
}

unsafe fn ensure_snapshot_window(s: &mut Settings) -> HWND {
    if !s.snapshot.is_null() {
        return s.snapshot;
    }
    let class = widget::wide(SNAPSHOT_CLASS);
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = Some(DefWindowProcW);
    wc.hInstance = s.hinst;
    wc.lpszClassName = class.as_ptr();
    RegisterClassW(&wc);
    let title = widget::wide("");
    let hwnd = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TRANSPARENT,
        class.as_ptr(),
        title.as_ptr(),
        WS_POPUP,
        0,
        0,
        10,
        10,
        no_hwnd(),
        no_hmenu(),
        s.hinst,
        std::ptr::null(),
    );
    if !hwnd.is_null() {
        crate::win::square_corners(hwnd);
    }
    s.snapshot = hwnd;
    hwnd
}

/// Put an opaque picture of the old screen over the old and new window area.
/// The real window can then change behind it; the picture is revealed only once
/// the real window is finished.
unsafe fn show_dpi_snapshot(s: &mut Settings, old_rect: RECT, final_rect: RECT) {
    if s.snapshot_shown {
        return;
    }
    let margin = scale(48, s.dpi);
    let left = old_rect.left.min(final_rect.left) - margin;
    let top = old_rect.top.min(final_rect.top) - margin;
    let right = old_rect.right.max(final_rect.right) + margin;
    let bottom = old_rect.bottom.max(final_rect.bottom) + margin;
    let width = right - left;
    let height = bottom - top;
    if width <= 0 || height <= 0 {
        return;
    }
    let snap = ensure_snapshot_window(s);
    if snap.is_null() {
        return;
    }
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = width;
    info.bmiHeader.biHeight = -height;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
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
    let screen = GetDC(no_hwnd());
    let mut shown = false;
    if !screen.is_null() {
        let captured = BitBlt(mem, 0, 0, width, height, screen, left, top, SRCCOPY);
        ReleaseDC(no_hwnd(), screen);
        if captured != 0 {
            let pixels = width as usize * height as usize;
            let raw = bits as *mut u8;
            for i in 0..pixels {
                *raw.add(i * 4 + 3) = 255;
            }
            let dst = POINT { x: left, y: top };
            let size = SIZE { cx: width, cy: height };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA,
            };
            let dst_dc = GetDC(no_hwnd());
            if !dst_dc.is_null() {
                shown = UpdateLayeredWindow(
                    snap,
                    dst_dc,
                    &dst,
                    &size,
                    mem,
                    &src,
                    0,
                    &blend,
                    ULW_ALPHA,
                ) != 0;
                ReleaseDC(no_hwnd(), dst_dc);
            }
        }
    }
    SelectObject(mem, old);
    DeleteDC(mem);
    DeleteObject(dib as HGDIOBJ);
    if shown {
        ShowWindow(snap, SW_SHOWNOACTIVATE);
        s.snapshot_shown = true;
        SetTimer(s.hwnd, SNAPSHOT_TIMER, 500, std::ptr::null());
    }
}

unsafe fn end_dpi_snapshot(s: &mut Settings) {
    if !s.snapshot_shown {
        return;
    }
    if !s.snapshot.is_null() {
        ShowWindow(s.snapshot, SW_HIDE);
    }
    s.snapshot_shown = false;
    KillTimer(s.hwnd, SNAPSHOT_TIMER);
}

/// Change the window's scale and geometry in one pass, then repaint the whole
/// window synchronously before returning to the message loop.
unsafe fn apply_dpi_change(s: &mut Settings, hwnd: HWND, dpi: u32, left: i32, top: i32) {
    if dpi == 0 || dpi == s.dpi {
        return;
    }
    s.dpi_changing = true;
    let extra = s.status_lines.saturating_sub(1);
    let (outer_w, outer_h) = desired_outer(hwnd, dpi, extra, left, top);
    SetWindowPos(
        hwnd,
        no_hwnd(),
        left,
        top,
        outer_w,
        outer_h,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
    let old_dpi = s.dpi;
    s.dpi = dpi;
    if old_dpi != 0 {
        s.scroll = s.scroll * dpi as i32 / old_dpi as i32;
    }
    let old = s.fonts;
    s.fonts = Fonts::new(dpi);
    old.free();
    apply_fonts(s);
    apply_layout(s);
    redraw_now(s);
    if s.snapshot_shown {
        crate::win::flush_composition();
        end_dpi_snapshot(s);
    }
    s.dpi_changing = false;
}

unsafe fn make_button(parent: HWND, text: &str, id: usize, hinst: HINSTANCE) -> HWND {
    let hwnd = gfx::create_child(
        parent,
        "BUTTON",
        text,
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW,
        0,
        id,
        hinst,
    );
    controls::skin_button(hwnd);
    hwnd
}

unsafe extern "system" fn settings_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    if msg == WM_ERASEBKGND {
        return 1;
    }
    let state = SETTINGS.load(Ordering::Relaxed);
    if state.is_null() {
        return DefWindowProcW(hwnd, msg, w, l);
    }
    match msg {
        WM_COMMAND => {
            let s = &mut *state;
            let id = w & 0xffff;
            let notification = ((w >> 16) & 0xffff) as u32;
            match id {
                IDOK => save(s),
                IDCANCEL => {
                    DestroyWindow(hwnd);
                }
                IDS_FROM if notification == BN_CLICKED => {
                    picker::open_picker(s, true);
                    ensure_focus_visible(s);
                }
                IDS_SWAP if notification == BN_CLICKED => swap_currencies(s),
                IDS_TO if notification == BN_CLICKED => {
                    picker::open_picker(s, false);
                    ensure_focus_visible(s);
                }
                IDS_LABEL_CODE | IDS_LABEL_PAIR | IDS_LABEL_SIGNS
                    if notification == BN_CLICKED =>
                {
                    s.label = match id {
                        IDS_LABEL_CODE => Label::Code,
                        IDS_LABEL_PAIR => Label::Pair,
                        _ => Label::Signs,
                    };
                    update_segment_tabstops(s);
                    refresh_segments(s);
                    refresh_preview(s);
                }
                IDS_DEC_MINUS if notification == BN_CLICKED => {
                    if s.decimals > 0 {
                        s.decimals -= 1;
                        update_decimals(s);
                    }
                }
                IDS_DEC_PLUS if notification == BN_CLICKED => {
                    if s.decimals < 8 {
                        s.decimals += 1;
                        update_decimals(s);
                    }
                }
                IDS_TREND if notification == BN_CLICKED => {
                    s.trend_on = !s.trend_on;
                    let name = toggle_name("Show up/down arrow", s.trend_on);
                    set_text(s.trend, &name);
                    InvalidateRect(s.trend, std::ptr::null(), 0);
                    refresh_preview(s);
                }
                IDS_AUTOSTART if notification == BN_CLICKED => {
                    s.autostart_on = !s.autostart_on;
                    let name = toggle_name("Start with Windows", s.autostart_on);
                    set_text(s.autostart, &name);
                    InvalidateRect(s.autostart, std::ptr::null(), 0);
                }
                // Keep the feed warning in step with a field the user is editing.
                IDS_FEED if notification == EN_CHANGE => {
                    if gfx::control_text(s.feed).trim().is_empty() {
                        set_status(s, EMPTY_FEED_HINT, StatusKind::Problem);
                    } else if s.status_kind == StatusKind::Problem {
                        set_status(s, "", StatusKind::Neutral);
                    }
                }
                IDS_TEST if notification == BN_CLICKED => start_test(s),
                _ => {}
            }
            0
        }
        WM_APP_TEST_DONE => {
            let s = &mut *state;
            s.testing = false;
            EnableWindow(s.test, 1);
            InvalidateRect(s.test, std::ptr::null(), 0);
            let message = s
                .test_result
                .lock()
                .ok()
                .and_then(|mut guard| guard.take());
            if let Some((ok, message)) = message {
                let kind = if ok {
                    StatusKind::Ok
                } else {
                    StatusKind::Problem
                };
                set_status(s, &message, kind);
            }
            0
        }
        WM_VSCROLL => {
            let s = &mut *state;
            if s.max_scroll > 0 {
                let request = (w & 0xffff) as u32;
                let thumb = ((w >> 16) & 0xffff) as i32;
                let line = scale(24, s.dpi);
                let page = s.content_view.max(1);
                let next = match request {
                    SB_LINEUP => s.scroll - line,
                    SB_LINEDOWN => s.scroll + line,
                    SB_PAGEUP => s.scroll - page,
                    SB_PAGEDOWN => s.scroll + page,
                    SB_THUMBTRACK | SB_THUMBPOSITION => thumb,
                    SB_TOP => 0,
                    SB_BOTTOM => s.max_scroll,
                    _ => s.scroll,
                };
                scroll_to(s, next);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let s = &mut *state;
            scroll_wheel(s, w);
            0
        }
        WM_DRAWITEM => {
            let s = &*state;
            let item = &*(l as *const DRAWITEMSTRUCT);
            let theme = &s.theme;
            let fonts = &s.fonts;
            match item.CtlID as usize {
                IDS_FROM => controls::draw_button(
                    item,
                    theme,
                    fonts,
                    Face::Standard,
                    &s.from_code,
                    true,
                    theme.card,
                ),
                IDS_SWAP => controls::draw_swap_button(item, theme, theme.card),
                IDS_TO => controls::draw_button(
                    item,
                    theme,
                    fonts,
                    Face::Standard,
                    &s.to_code,
                    true,
                    theme.card,
                ),
                IDS_LABEL_CODE => controls::draw_segment(
                    item,
                    theme,
                    fonts,
                    "Code",
                    s.label == Label::Code,
                    true,
                    false,
                    theme.card,
                ),
                IDS_LABEL_PAIR => controls::draw_segment(
                    item,
                    theme,
                    fonts,
                    "Pair",
                    s.label == Label::Pair,
                    false,
                    false,
                    theme.card,
                ),
                IDS_LABEL_SIGNS => controls::draw_segment(
                    item,
                    theme,
                    fonts,
                    "Signs",
                    s.label == Label::Signs,
                    false,
                    true,
                    theme.card,
                ),
                IDS_DEC_MINUS => controls::draw_button(
                    item,
                    theme,
                    fonts,
                    Face::Standard,
                    "\u{2212}",
                    false,
                    theme.card,
                ),
                IDS_DEC_PLUS => controls::draw_button(
                    item,
                    theme,
                    fonts,
                    Face::Standard,
                    "+",
                    false,
                    theme.card,
                ),
                IDS_TREND => controls::draw_toggle(item, theme, s.trend_on),
                IDS_AUTOSTART => controls::draw_toggle(item, theme, s.autostart_on),
                IDS_TEST => controls::draw_button(
                    item,
                    theme,
                    fonts,
                    Face::Standard,
                    "Test",
                    false,
                    theme.card,
                ),
                IDOK => controls::draw_button(
                    item,
                    theme,
                    fonts,
                    Face::Primary,
                    "Save",
                    false,
                    theme.window,
                ),
                IDCANCEL => controls::draw_button(
                    item,
                    theme,
                    fonts,
                    Face::Standard,
                    "Cancel",
                    false,
                    theme.window,
                ),
                _ => {}
            }
            1
        }
        WM_PAINT => {
            let s = &*state;
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            paint(s, dc);
            EndPaint(hwnd, &ps);
            0
        }
        WM_LBUTTONDOWN => {
            if controls::keyboard_nav() {
                controls::set_keyboard_nav(false);
                redraw(&*state);
            }
            0
        }
        WM_CTLCOLOREDIT => {
            let s = &*state;
            let dc = w as HDC;
            SetTextColor(dc, s.theme.text);
            SetBkColor(dc, s.theme.control);
            s.brush_edit as LRESULT
        }
        WM_CTLCOLORSTATIC => {
            let s = &*state;
            let dc = w as HDC;
            let control = l as HWND;
            let color = if control == s.feed_label {
                s.theme.text_secondary
            } else if control == s.status_box {
                match s.status_kind {
                    StatusKind::Neutral => s.theme.text_secondary,
                    StatusKind::Ok => s.theme.ok,
                    StatusKind::Problem => s.theme.problem,
                }
            } else {
                s.theme.text
            };
            SetTextColor(dc, color);
            SetBkColor(dc, s.theme.card);
            s.brush_card as LRESULT
        }
        WM_WINDOWPOSCHANGING => {
            let s = &mut *state;
            if l != 0 && !s.dpi_changing && IsWindowVisible(hwnd) != 0 {
                let wp = &*(l as *const WINDOWPOS);
                let (left, top) = if wp.flags & SWP_NOMOVE != 0 {
                    let mut current: RECT = std::mem::zeroed();
                    GetWindowRect(hwnd, &mut current);
                    (current.left, current.top)
                } else {
                    (wp.x, wp.y)
                };
                if let Some(target_dpi) = predicted_dpi(hwnd, s, left, top) {
                    if target_dpi != s.dpi {
                        let mut old_rect: RECT = std::mem::zeroed();
                        if GetWindowRect(hwnd, &mut old_rect) != 0 {
                            let extra = s.status_lines.saturating_sub(1);
                            let (outer_w, outer_h) =
                                desired_outer(hwnd, target_dpi, extra, left, top);
                            let final_rect =
                                r(left, top, left + outer_w, top + outer_h);
                            show_dpi_snapshot(s, old_rect, final_rect);
                        }
                    }
                }
            }
            DefWindowProcW(hwnd, msg, w, l)
        }
        WM_TIMER => {
            if w == SNAPSHOT_TIMER {
                let s = &mut *state;
                end_dpi_snapshot(s);
            }
            DefWindowProcW(hwnd, msg, w, l)
        }
        WM_DPICHANGED => {
            let dpi = (w & 0xffff) as u32;
            let s = &mut *state;
            if dpi != 0 && dpi != s.dpi {
                let suggested: RECT = if l != 0 {
                    *(l as *const RECT)
                } else {
                    std::mem::zeroed()
                };
                let (left, top) = if suggested.right > suggested.left
                    && suggested.bottom > suggested.top
                {
                    (suggested.left, suggested.top)
                } else {
                    let mut current: RECT = std::mem::zeroed();
                    GetWindowRect(hwnd, &mut current);
                    (current.left, current.top)
                };
                apply_dpi_change(s, hwnd, dpi, left, top);
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

/// The settings window opens from the menu and on first start. It runs its own
/// message loop, so the readout keeps ticking behind it, and returns once Save
/// or Cancel closes it.
pub(crate) unsafe fn open_settings(p: *mut App) {
    if p.is_null() || !SETTINGS.load(Ordering::Relaxed).is_null() {
        return;
    }

    let class = widget::wide(SETTINGS_CLASS);
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = Some(settings_proc);
    wc.hInstance = (*p).hinst;
    wc.lpszClassName = class.as_ptr();
    RegisterClassW(&wc);

    let title = widget::wide("Exchange Tray settings");
    let hwnd = CreateWindowExW(
        WS_EX_APPWINDOW,
        class.as_ptr(),
        title.as_ptr(),
        WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN | WS_VSCROLL,
        0,
        0,
        520,
        600,
        (*p).host,
        no_hmenu(),
        (*p).hinst,
        std::ptr::null(),
    );
    if is_null(hwnd) {
        return;
    }

    let big = app_icon(GetSystemMetrics(SM_CXICON));
    let small = app_icon(GetSystemMetrics(SM_CXSMICON));
    if !is_null(big) {
        SendMessageW(hwnd, WM_SETICON, ICON_BIG, big as isize);
    }
    if !is_null(small) {
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL, small as isize);
    }

    let hinst = (*p).hinst;
    let base = (*p).cfg.clone();
    let codes = (*p).shared.codes();
    let dpi = match GetDpiForWindow(hwnd) {
        0 => 96,
        found => found,
    };
    let dark = !system_is_light();
    let theme = Theme::of(dark);
    let fonts = Fonts::new(dpi);
    let brush_edit = CreateSolidBrush(theme.control);
    let brush_card = CreateSolidBrush(theme.card);

    let label = base.label();
    let decimals = base.decimals.min(8);
    let trend_on = base.show_trend;
    let autostart_on = autostart_enabled();

    let from = make_button(hwnd, &format!("From: {}", base.from), IDS_FROM, hinst);
    let swap = make_button(hwnd, "Swap currencies", IDS_SWAP, hinst);
    let to = make_button(hwnd, &format!("To: {}", base.to), IDS_TO, hinst);
    let seg_code = make_button(hwnd, "Label: Code", IDS_LABEL_CODE, hinst);
    let seg_pair = make_button(hwnd, "Label: Pair", IDS_LABEL_PAIR, hinst);
    let seg_signs = make_button(hwnd, "Label: Signs", IDS_LABEL_SIGNS, hinst);
    let dec_minus = make_button(hwnd, "Fewer decimals", IDS_DEC_MINUS, hinst);
    let dec_plus = make_button(hwnd, "More decimals", IDS_DEC_PLUS, hinst);
    let trend = make_button(
        hwnd,
        &toggle_name("Show up/down arrow", trend_on),
        IDS_TREND,
        hinst,
    );
    let feed_label = gfx::create_child(
        hwnd,
        "STATIC",
        "Rate feed address (required)",
        WS_CHILD | WS_VISIBLE | SS_NOPREFIX,
        0,
        0,
        hinst,
    );
    let feed = gfx::create_child(
        hwnd,
        "EDIT",
        "",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
        0,
        IDS_FEED,
        hinst,
    );
    controls::skin_edit(feed);
    if !base.feed_url.is_empty() {
        set_text(feed, &base.feed_url);
    }
    let test = make_button(hwnd, "Test rate feed address", IDS_TEST, hinst);
    let status_box = gfx::create_child(
        hwnd,
        "STATIC",
        "",
        WS_CHILD | WS_VISIBLE | SS_NOPREFIX,
        0,
        0,
        hinst,
    );
    let autostart = make_button(
        hwnd,
        &toggle_name("Start with Windows", autostart_on),
        IDS_AUTOSTART,
        hinst,
    );
    let save_button = make_button(hwnd, "Save", IDOK, hinst);
    let cancel = make_button(hwnd, "Cancel", IDCANCEL, hinst);

    let state = Box::new(Settings {
        hwnd,
        from,
        swap,
        to,
        dpi,
        dark,
        codes,
        from_code: base.from.clone(),
        to_code: base.to.clone(),
        base,
        label,
        decimals,
        trend_on,
        autostart_on,
        preview_line: String::new(),
        status_kind: StatusKind::Neutral,
        status_has_text: false,
        status_lines: 1,
        seg_code,
        seg_pair,
        seg_signs,
        dec_minus,
        dec_plus,
        trend,
        feed_label,
        feed,
        test,
        status_box,
        autostart,
        save: save_button,
        cancel,
        fonts,
        theme,
        brush_edit,
        brush_card,
        layout: layout(dpi, 0),
        scroll: 0,
        content_view: 0,
        max_scroll: 0,
        hinst,
        dpi_changing: false,
        snapshot: no_hwnd(),
        snapshot_shown: false,
        test_result: Arc::new(Mutex::new(None)),
        testing: false,
        result: None,
    });
    let raw = Box::into_raw(state);
    SETTINGS.store(raw, Ordering::Relaxed);
    let s = &mut *raw;

    // Put the window on the taskbar's monitor before sizing it, so the height
    // clamp uses that monitor's work area.
    let anchor = if !(*p).widget.is_null() {
        (*p).widget
    } else {
        (*p).host
    };
    let monitor = MonitorFromWindow(anchor, MONITOR_DEFAULTTONEAREST);
    let mut info: MONITORINFO = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    let have_monitor = !monitor.is_null() && GetMonitorInfoW(monitor, &mut info) != 0;
    if have_monitor {
        SetWindowPos(
            hwnd,
            no_hwnd(),
            info.rcWork.left,
            info.rcWork.top,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }

    apply_fonts(s);
    update_segment_tabstops(s);
    apply_layout(s);
    EnableWindow(s.dec_minus, (s.decimals > 0) as BOOL);
    EnableWindow(s.dec_plus, (s.decimals < 8) as BOOL);
    let cfg = draft(s);
    s.preview_line = (*p).shared.preview(&cfg);
    if feed_address_missing(&s.base.feed_url) {
        set_status(s, EMPTY_FEED_HINT, StatusKind::Problem);
    }

    // Centre it on the taskbar's monitor, where the readout is.
    let mut window: RECT = std::mem::zeroed();
    if have_monitor && GetWindowRect(hwnd, &mut window) != 0 {
        let width = window.right - window.left;
        let height = window.bottom - window.top;
        let x = info.rcWork.left + (info.rcWork.right - info.rcWork.left - width).max(0) / 2;
        let y = info.rcWork.top + (info.rcWork.bottom - info.rcWork.top - height).max(0) / 2;
        SetWindowPos(
            hwnd,
            no_hwnd(),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }

    rounded_corners(hwnd);
    if dark {
        dark_caption(hwnd);
        dark_scrollbar(hwnd);
    }

    controls::set_keyboard_nav(false);
    ShowWindow(hwnd, SW_SHOWNORMAL);
    SetForegroundWindow(hwnd);
    if s.base.feed_url.trim().is_empty() {
        SetFocus(s.feed);
    } else {
        SetFocus(s.save);
    }
    ensure_focus_visible(s);

    let mut msg: MSG = std::mem::zeroed();
    while IsWindow(hwnd) != 0 && GetMessageW(&mut msg, no_hwnd(), 0, 0) > 0 {
        if msg.message == WM_MOUSEWHEEL {
            let ptr = SETTINGS.load(Ordering::Relaxed);
            if !ptr.is_null() {
                scroll_wheel(&mut *ptr, msg.wParam);
                continue;
            }
        }
        let scroll_message = msg.message == WM_VSCROLL;
        if msg.message == WM_KEYDOWN && (msg.hwnd == hwnd || GetParent(msg.hwnd) == hwnd) {
            let key = msg.wParam as u32;
            if key == VK_TAB {
                controls::set_keyboard_nav(true);
            }
            let ptr = SETTINGS.load(Ordering::Relaxed);
            if !ptr.is_null() {
                let s = &mut *ptr;
                if key == VK_RETURN {
                    save(s);
                    continue;
                }
                if key == VK_ESCAPE {
                    DestroyWindow(hwnd);
                    continue;
                }
                if matches!(key, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN)
                    && (msg.hwnd == s.seg_code
                        || msg.hwnd == s.seg_pair
                        || msg.hwnd == s.seg_signs)
                {
                    let delta = if matches!(key, VK_LEFT | VK_UP) {
                        -1
                    } else {
                        1
                    };
                    move_segment(s, delta);
                    ensure_focus_visible(s);
                    continue;
                }
            }
        }
        if IsDialogMessageW(hwnd, &mut msg) == 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if !scroll_message && IsWindow(hwnd) != 0 {
            let ptr = SETTINGS.load(Ordering::Relaxed);
            if !ptr.is_null() {
                ensure_focus_visible(&mut *ptr);
            }
        }
    }

    if !is_null(big) {
        DestroyIcon(big);
    }
    if !is_null(small) {
        DestroyIcon(small);
    }

    let raw = SETTINGS.swap(std::ptr::null_mut(), Ordering::Relaxed);
    if !raw.is_null() {
        let state = Box::from_raw(raw);
        if !state.snapshot.is_null() {
            DestroyWindow(state.snapshot);
        }
        let result = state.result.clone();
        state.fonts.free();
        for brush in [state.brush_edit, state.brush_card] {
            if !is_null(brush) {
                DeleteObject(brush as HGDIOBJ);
            }
        }
        if let Some(next) = result {
            let a = &mut *p;
            if next != a.cfg {
                let pair_changed = next.from != a.cfg.from || next.to != a.cfg.to;
                let feed_changed = next.feed_url != a.cfg.feed_url;
                a.cfg = next;
                if pair_changed {
                    a.shared.forget_prev();
                }
                // The pair is part of the feed address, so the connection is remade.
                if pair_changed || feed_changed {
                    a.net.poke();
                }
                settings_changed(a);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        feed_address_missing, footer_buttons, layout, scroll_for_focus, viewport_for, Layout,
    };
    use crate::ui::theme::scale;

    fn contains(outer: &crate::win32::RECT, inner: &crate::win32::RECT) -> bool {
        inner.left >= outer.left
            && inner.top >= outer.top
            && inner.right <= outer.right
            && inner.bottom <= outer.bottom
    }

    #[test]
    fn an_empty_feed_address_needs_the_hint_and_guard() {
        assert!(feed_address_missing(""));
        assert!(feed_address_missing("   "));
        assert!(!feed_address_missing(
            "https://example.invalid/v1/key/rate"
        ));
    }

    #[test]
    fn the_empty_feed_hint_scrolls_into_view_at_200_percent() {
        let l = layout(192, 0);
        let (_, content_view, max_scroll) = viewport_for(&l, 1053);
        let next = scroll_for_focus(0, &l.feed_field, Some(l.status.bottom), content_view);
        assert_eq!(next, 203);
        assert!(next <= max_scroll);
        assert!(l.feed_field.top - next >= 0);
        assert!(l.feed_field.bottom - next <= content_view);
        assert!(l.status.top - next >= 0);
        assert!(l.status.bottom - next <= content_view);
        // With no status line, only the focused field needs to be visible.
        assert_eq!(scroll_for_focus(0, &l.feed_field, None, content_view), 159);
    }

    #[test]
    fn the_window_matches_the_design_at_96_dpi() {
        let l = layout(96, 0);
        assert_eq!((l.width, l.height), (520, 736));
        assert_eq!((l.head_preview.top, l.head_preview.bottom), (64, 84));
        assert_eq!((l.preview_card.top, l.preview_card.bottom), (88, 128));
        assert_eq!((l.from.left, l.from.top, l.from.right, l.from.bottom), (36, 200, 232, 232));
        assert_eq!((l.swap.left, l.swap.top, l.swap.right, l.swap.bottom), (244, 200, 276, 232));
        assert_eq!((l.to.left, l.to.top, l.to.right, l.to.bottom), (288, 200, 484, 232));
        assert_eq!((l.segment_code.left, l.segment_code.right), (252, 328));
        assert_eq!((l.segment_pair.left, l.segment_pair.right), (328, 404));
        assert_eq!((l.segment_signs.left, l.segment_signs.right), (404, 480));
        assert_eq!((l.segment_code.top, l.segment_code.bottom), (294, 326));
        assert_eq!((l.dec_minus.left, l.dec_minus.right), (376, 408));
        assert_eq!((l.dec_value.left, l.dec_value.right), (408, 448));
        assert_eq!((l.dec_plus.left, l.dec_plus.right), (448, 480));
        assert_eq!((l.dec_minus.top, l.dec_minus.bottom), (338, 370));
        assert_eq!(
            (l.feed_field.left, l.feed_field.top, l.feed_field.right, l.feed_field.bottom),
            (40, 498, 392, 530)
        );
        assert_eq!(
            (l.test.left, l.test.top, l.test.right, l.test.bottom),
            (400, 498, 480, 530)
        );
        assert_eq!((l.status.left, l.status.top, l.status.right, l.status.bottom), (40, 536, 480, 552));
        assert_eq!((l.feed_card.top, l.feed_card.bottom), (464, 568));
        assert_eq!((l.startup_card.top, l.startup_card.bottom), (608, 660));
        assert_eq!((l.save.left, l.save.top, l.save.right, l.save.bottom), (296, 680, 392, 712));
        assert_eq!((l.cancel.left, l.cancel.top, l.cancel.right, l.cancel.bottom), (400, 680, 496, 712));
    }

    #[test]
    fn everything_sits_inside_its_card_and_never_overlaps() {
        fn check(l: &Layout, dpi: u32) {
            for (card, items) in [
                (
                    &l.currencies_card,
                    vec![&l.from, &l.swap, &l.to],
                ),
                (
                    &l.display_card,
                    vec![
                        &l.segment_code,
                        &l.segment_pair,
                        &l.segment_signs,
                        &l.dec_minus,
                        &l.dec_plus,
                        &l.trend_toggle,
                    ],
                ),
                (&l.feed_card, vec![&l.feed_field, &l.test, &l.status]),
                (&l.startup_card, vec![&l.autostart_toggle]),
            ] {
                for item in items {
                    assert!(contains(card, item), "dpi {dpi}: item outside its card");
                }
            }
            assert_eq!(l.swap.left - l.from.right, l.to.left - l.swap.right, "dpi {dpi}");
            assert!(l.from.right < l.swap.left && l.swap.right < l.to.left, "dpi {dpi}");
            assert_eq!(l.segment_code.right, l.segment_pair.left, "dpi {dpi}");
            assert_eq!(l.segment_pair.right, l.segment_signs.left, "dpi {dpi}");
            assert_eq!(l.dec_minus.right, l.dec_value.left, "dpi {dpi}");
            assert_eq!(l.dec_value.right, l.dec_plus.left, "dpi {dpi}");
            assert!(l.feed_field.right <= l.test.left, "dpi {dpi}");
            assert!(l.save.right <= l.cancel.left, "dpi {dpi}");
            assert!(l.cancel.right <= l.width, "dpi {dpi}");
            assert!(l.save.bottom <= l.height, "dpi {dpi}");
            assert!(l.feed_caption.bottom <= l.feed_field.top, "dpi {dpi}");
            assert!(l.from_caption.bottom <= l.from.top, "dpi {dpi}");
            assert!(l.head_preview.bottom <= l.preview_card.top, "dpi {dpi}");
            assert!(l.preview_card.bottom <= l.head_currencies.top, "dpi {dpi}");
        }
        for dpi in [96, 120, 144, 192] {
            check(&layout(dpi, 0), dpi);
            check(&layout(dpi, 2), dpi);
        }
    }

    #[test]
    fn each_extra_status_line_moves_the_sections_below_it_down() {
        for dpi in [96, 120, 144, 192] {
            let one = layout(dpi, 0);
            let three = layout(dpi, 2);
            let extra = scale(32, dpi);
            assert_eq!(three.height - one.height, extra, "dpi {dpi}");
            assert_eq!(three.feed_card.top, one.feed_card.top, "dpi {dpi}");
            assert_eq!(three.feed_card.bottom - one.feed_card.bottom, extra, "dpi {dpi}");
            assert_eq!(three.feed_field.top, one.feed_field.top, "dpi {dpi}");
            assert_eq!(three.status.bottom - one.status.bottom, extra, "dpi {dpi}");
            assert_eq!(three.head_startup.top - one.head_startup.top, extra, "dpi {dpi}");
            assert_eq!(three.save.top - one.save.top, extra, "dpi {dpi}");
            assert_eq!(three.width, one.width, "dpi {dpi}");
        }
    }

    #[test]
    fn a_short_work_area_scrolls_the_content_and_keeps_the_footer() {
        let l = layout(192, 0);
        let (viewport, content_view, max_scroll) = viewport_for(&l, 1160);
        assert_eq!(viewport, 1160);
        assert_eq!(content_view, 1008);
        assert_eq!(max_scroll, 312);
        let footer = l.height - l.startup_card.bottom;
        assert_eq!(content_view + footer, viewport);
        let gap = l.save.top - l.startup_card.bottom;
        let button_h = l.save.bottom - l.save.top;
        assert!(content_view + gap + button_h <= viewport);

        let (save, cancel) = footer_buttons(&l, content_view);
        assert_eq!(
            (save.left, save.top, save.right, save.bottom),
            (592, 1048, 784, 1112)
        );
        assert_eq!(
            (cancel.left, cancel.top, cancel.right, cancel.bottom),
            (800, 1048, 992, 1112)
        );
        assert!(save.bottom <= viewport && cancel.bottom <= viewport);

        let more = layout(192, 2);
        let (_, more_view, more_scroll) = viewport_for(&more, 1160);
        assert_eq!(more_view, content_view);
        assert_eq!(more_scroll, more.startup_card.bottom - more_view);
        assert!(more_scroll > max_scroll);
        let (more_save, more_cancel) = footer_buttons(&more, more_view);
        assert_eq!(more_save.top, save.top);
        assert_eq!(more_cancel.bottom, cancel.bottom);
    }

    #[test]
    fn normal_scales_fit_without_scrolling() {
        for dpi in [96, 120, 144] {
            let l = layout(dpi, 0);
            let (viewport, content_view, max_scroll) = viewport_for(&l, 1160);
            assert_eq!(viewport, l.height, "dpi {dpi}");
            assert_eq!(content_view, l.startup_card.bottom, "dpi {dpi}");
            assert_eq!(max_scroll, 0, "dpi {dpi}");
        }
    }
}
