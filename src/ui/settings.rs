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
    app_icon, autostart_enabled, dark_caption, is_null, no_hmenu, no_hwnd, rounded_corners,
    set_autostart, settings_changed, system_is_light, App, APP,
};
use crate::win32::*;
use crate::widget;

const SETTINGS_CLASS: &str = "ExchangeTraySettings";
/// The Test button's worker has an answer for the settings window.
const WM_APP_TEST_DONE: u32 = WM_APP + 4;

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
    test_result: Arc<Mutex<Option<(bool, String)>>>,
    testing: bool,
    result: Option<Config>,
}

pub(crate) static SETTINGS: AtomicPtr<Settings> = AtomicPtr::new(std::ptr::null_mut());

fn control_list(s: &Settings) -> [HWND; 16] {
    [
        s.from,
        s.swap,
        s.to,
        s.seg_code,
        s.seg_pair,
        s.seg_signs,
        s.dec_minus,
        s.dec_plus,
        s.trend,
        s.feed_label,
        s.feed,
        s.test,
        s.status_box,
        s.autostart,
        s.save,
        s.cancel,
    ]
}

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

unsafe fn apply_layout(s: &mut Settings) {
    let l = layout(s.dpi, s.status_lines.saturating_sub(1));
    s.layout = l;
    gfx::place(s.from, l.from);
    gfx::place(s.swap, l.swap);
    gfx::place(s.to, l.to);
    gfx::place(s.seg_code, l.segment_code);
    gfx::place(s.seg_pair, l.segment_pair);
    gfx::place(s.seg_signs, l.segment_signs);
    gfx::place(s.dec_minus, l.dec_minus);
    gfx::place(s.dec_plus, l.dec_plus);
    gfx::place(s.trend, l.trend_toggle);
    gfx::place(s.feed_label, l.feed_caption);
    controls::place_field(s.feed, l.feed_field, s.dpi, s.fonts.body);
    gfx::place(s.test, l.test);
    gfx::place(s.status_box, l.status);
    gfx::place(s.autostart, l.autostart_toggle);
    gfx::place(s.save, l.save);
    gfx::place(s.cancel, l.cancel);
    gfx::fit_client(s.hwnd, l.width, l.height);
}

unsafe fn redraw(s: &Settings) {
    RedrawWindow(
        s.hwnd,
        std::ptr::null(),
        std::ptr::null_mut(),
        RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
    );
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
    InvalidateRect(s.hwnd, &s.layout.preview_card, 0);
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
    InvalidateRect(s.hwnd, &s.layout.dec_value, 0);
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

unsafe fn paint(s: &Settings, target: HDC) {
    let mut client: RECT = std::mem::zeroed();
    GetClientRect(s.hwnd, &mut client);
    let Some(buffer) = gfx::Buffer::new(target, client.right, client.bottom) else {
        return;
    };
    let dc = buffer.dc();
    let theme = &s.theme;
    let fonts = &s.fonts;
    let l = &s.layout;
    let dpi = s.dpi;

    gfx::fill(dc, client, theme.window);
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

    buffer.flush(target);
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
                IDS_FROM if notification == BN_CLICKED => picker::open_picker(s, true),
                IDS_SWAP if notification == BN_CLICKED => swap_currencies(s),
                IDS_TO if notification == BN_CLICKED => picker::open_picker(s, false),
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
        WM_DPICHANGED => {
            let dpi = (w & 0xffff) as u32;
            let s = &mut *state;
            if dpi != 0 && dpi != s.dpi {
                let suggested: RECT = if l != 0 {
                    *(l as *const RECT)
                } else {
                    std::mem::zeroed()
                };
                let controls = control_list(s);
                SendMessageW(hwnd, WM_SETREDRAW, 0, 0);
                for control in &controls {
                    if !is_null(*control) {
                        SendMessageW(*control, WM_SETREDRAW, 0, 0);
                    }
                }
                s.dpi = dpi;
                let old = s.fonts;
                s.fonts = Fonts::new(dpi);
                old.free();
                apply_fonts(s);
                apply_layout(s);
                if suggested.right > suggested.left && suggested.bottom > suggested.top {
                    SetWindowPos(
                        hwnd,
                        no_hwnd(),
                        suggested.left,
                        suggested.top,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                for control in &controls {
                    if !is_null(*control) {
                        SendMessageW(*control, WM_SETREDRAW, 1, 0);
                    }
                }
                SendMessageW(hwnd, WM_SETREDRAW, 1, 0);
                redraw(s);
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
        WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN,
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
        "Rate feed address",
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
        test_result: Arc::new(Mutex::new(None)),
        testing: false,
        result: None,
    });
    let raw = Box::into_raw(state);
    SETTINGS.store(raw, Ordering::Relaxed);
    let s = &mut *raw;

    apply_fonts(s);
    update_segment_tabstops(s);
    apply_layout(s);
    EnableWindow(s.dec_minus, (s.decimals > 0) as BOOL);
    EnableWindow(s.dec_plus, (s.decimals < 8) as BOOL);
    let cfg = draft(s);
    s.preview_line = (*p).shared.preview(&cfg);

    // Centre it on the taskbar's monitor, where the readout is.
    let anchor = if !(*p).widget.is_null() {
        (*p).widget
    } else {
        (*p).host
    };
    let monitor = MonitorFromWindow(anchor, MONITOR_DEFAULTTONEAREST);
    let mut info: MONITORINFO = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    let mut window: RECT = std::mem::zeroed();
    if !monitor.is_null()
        && GetMonitorInfoW(monitor, &mut info) != 0
        && GetWindowRect(hwnd, &mut window) != 0
    {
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
    }

    controls::set_keyboard_nav(false);
    ShowWindow(hwnd, SW_SHOWNORMAL);
    SetForegroundWindow(hwnd);
    if s.base.feed_url.trim().is_empty() {
        SetFocus(s.feed);
    } else {
        SetFocus(s.save);
    }

    let mut msg: MSG = std::mem::zeroed();
    while IsWindow(hwnd) != 0 && GetMessageW(&mut msg, no_hwnd(), 0, 0) > 0 {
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
                    continue;
                }
            }
        }
        if IsDialogMessageW(hwnd, &mut msg) == 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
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
    use super::{layout, Layout};
    use crate::ui::theme::scale;

    fn contains(outer: &crate::win32::RECT, inner: &crate::win32::RECT) -> bool {
        inner.left >= outer.left
            && inner.top >= outer.top
            && inner.right <= outer.right
            && inner.bottom <= outer.bottom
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
}
