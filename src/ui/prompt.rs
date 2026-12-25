//! The small prompt window: a title, some text and one button, or the About
//! box with selectable text and buttons to copy it or open the folders. The
//! feed status error uses it too.

use std::sync::atomic::{AtomicPtr, Ordering};

use crate::ui::controls::{self, Face};
use crate::ui::gfx::{self, r};
use crate::ui::theme::{scale, Fonts, Theme};
use crate::win::{
    app_icon, copy_text, dark_caption, is_null, no_hmenu, no_hwnd, rounded_corners,
    system_is_light, App,
};
use crate::win32::*;
use crate::widget;

const PROMPT_CLASS: &str = "ExchangeTrayPrompt";
const ID_COPY: usize = 101;
const ID_OPEN_CONFIG: usize = 102;
const ID_OPEN_LOG: usize = 103;

static PROMPT: AtomicPtr<Prompt> = AtomicPtr::new(std::ptr::null_mut());

struct Prompt {
    hwnd: HWND,
    body_box: HWND,
    ok: HWND,
    open_config: HWND,
    open_log: HWND,
    copy_button: HWND,
    about: bool,
    dpi: u32,
    theme: Theme,
    fonts: Fonts,
    brush_window: HBRUSH,
    title: String,
    text: String,
    body_height: i32,
}

struct PromptLayout {
    width: i32,
    height: i32,
    title: RECT,
    body: RECT,
    ok: RECT,
    open_config: RECT,
    open_log: RECT,
    copy: RECT,
}

fn layout(dpi: u32, about: bool, body_height: i32) -> PromptLayout {
    let u = |px: i32| scale(px, dpi);
    let width = u(420);
    let title = r(u(24), u(24), u(396), u(52));
    let body_h = body_height.max(u(20));
    let body = r(u(24), u(64), u(396), u(64) + body_h);
    let none = r(0, 0, 0, 0);

    if about {
        let row1 = body.bottom + u(16);
        let open_config = r(u(24), row1, u(172), row1 + u(32));
        let open_log = r(u(180), row1, u(304), row1 + u(32));
        let row2 = row1 + u(40);
        let ok = r(u(316), row2, u(396), row2 + u(32));
        let copy = r(u(228), row2, u(308), row2 + u(32));
        return PromptLayout {
            width,
            height: row2 + u(56),
            title,
            body,
            ok,
            open_config,
            open_log,
            copy,
        };
    }

    let buttons_y = body.bottom + u(24);
    let ok = r(u(316), buttons_y, u(396), buttons_y + u(32));
    PromptLayout {
        width,
        height: buttons_y + u(56),
        title,
        body,
        ok,
        open_config: none,
        open_log: none,
        copy: none,
    }
}

unsafe fn measure_body(s: &Prompt) -> i32 {
    if s.text.is_empty() {
        return scale(20, s.dpi);
    }
    if s.about {
        // Give the edit its final width, then ask it how many lines the text
        // takes in its own wrapping, so the height fits every line.
        let l = layout(s.dpi, true, 0);
        let probe = s.body_height.max(scale(20, s.dpi));
        gfx::place(
            s.body_box,
            r(l.body.left, l.body.top, l.body.right, l.body.top + probe),
        );
        let lines = SendMessageW(s.body_box, EM_GETLINECOUNT, 0, 0).max(1) as i32;
        let dc = GetDC(s.body_box);
        let line = if dc.is_null() {
            scale(20, s.dpi)
        } else {
            let height = gfx::line_height(dc, s.fonts.body);
            ReleaseDC(s.body_box, dc);
            if height > 0 {
                height
            } else {
                scale(20, s.dpi)
            }
        };
        return (lines * line + scale(8, s.dpi)).max(scale(20, s.dpi));
    }
    let dc = GetDC(s.hwnd);
    if dc.is_null() {
        return scale(20, s.dpi);
    }
    let height = gfx::wrapped_height(dc, s.fonts.body, &s.text, scale(372, s.dpi).max(1));
    ReleaseDC(s.hwnd, dc);
    height.max(scale(20, s.dpi))
}

unsafe fn apply_layout(s: &mut Prompt) {
    s.body_height = measure_body(s);
    let l = layout(s.dpi, s.about, s.body_height);
    gfx::place(s.body_box, l.body);
    gfx::place(s.ok, l.ok);
    for (control, rect) in [
        (s.open_config, l.open_config),
        (s.open_log, l.open_log),
        (s.copy_button, l.copy),
    ] {
        if !control.is_null() {
            gfx::place(control, rect);
        }
    }
    gfx::fit_client(s.hwnd, l.width, l.height);
}

/// A multiline edit only starts a new line at CRLF, so normalise the text for it.
fn edit_text(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\n', "\r\n")
}

/// Open a folder in Explorer, making it first if the app has not written there yet.
unsafe fn open_folder(path: &std::path::Path) {
    let _ = std::fs::create_dir_all(path);
    let operation = widget::wide("open");
    let folder = widget::wide(&path.display().to_string());
    ShellExecuteW(
        no_hwnd(),
        operation.as_ptr(),
        folder.as_ptr(),
        std::ptr::null(),
        std::ptr::null(),
        SW_SHOWNORMAL,
    );
}

unsafe fn paint(s: &Prompt, target: HDC) {
    let mut client: RECT = std::mem::zeroed();
    GetClientRect(s.hwnd, &mut client);
    let Some(buffer) = gfx::Buffer::new(target, client.right, client.bottom) else {
        return;
    };
    let dc = buffer.dc();
    let l = layout(s.dpi, s.about, s.body_height);
    gfx::fill(dc, client, s.theme.window);
    gfx::text_fit(
        dc,
        s.fonts.title,
        &s.title,
        l.title,
        s.theme.text,
        s.theme.window,
        DT_LEFT,
    );
    buffer.flush(target);
}

unsafe fn redraw(s: &Prompt) {
    RedrawWindow(
        s.hwnd,
        std::ptr::null(),
        std::ptr::null_mut(),
        RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
    );
}

unsafe extern "system" fn prompt_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_ERASEBKGND {
        return 1;
    }
    let state = PROMPT.load(Ordering::Relaxed);
    if state.is_null() {
        return DefWindowProcW(hwnd, msg, w, l);
    }
    match msg {
        WM_COMMAND => {
            let s = &*state;
            let id = w & 0xffff;
            if id == IDOK {
                DestroyWindow(hwnd);
            } else if id == ID_COPY {
                copy_text(&s.text);
            } else if id == ID_OPEN_CONFIG {
                open_folder(&crate::config::Config::dir());
            } else if id == ID_OPEN_LOG {
                open_folder(&crate::config::Config::local_dir());
            }
            0
        }
        WM_DRAWITEM => {
            let s = &*state;
            let item = &*(l as *const DRAWITEMSTRUCT);
            match item.CtlID as usize {
                IDOK => controls::draw_button(
                    item,
                    &s.theme,
                    &s.fonts,
                    Face::Primary,
                    "OK",
                    false,
                    s.theme.window,
                ),
                ID_COPY => controls::draw_button(
                    item,
                    &s.theme,
                    &s.fonts,
                    Face::Standard,
                    "Copy",
                    false,
                    s.theme.window,
                ),
                ID_OPEN_CONFIG => controls::draw_button(
                    item,
                    &s.theme,
                    &s.fonts,
                    Face::Standard,
                    "Open config folder",
                    false,
                    s.theme.window,
                ),
                ID_OPEN_LOG => controls::draw_button(
                    item,
                    &s.theme,
                    &s.fonts,
                    Face::Standard,
                    "Open log folder",
                    false,
                    s.theme.window,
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
        WM_CTLCOLORSTATIC => {
            let s = &*state;
            let dc = w as HDC;
            SetTextColor(dc, s.theme.text);
            SetBkColor(dc, s.theme.window);
            s.brush_window as LRESULT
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
                let controls_list = [
                    s.body_box,
                    s.ok,
                    s.open_config,
                    s.open_log,
                    s.copy_button,
                ];
                SendMessageW(hwnd, WM_SETREDRAW, 0, 0);
                for control in controls_list {
                    if !is_null(control) {
                        SendMessageW(control, WM_SETREDRAW, 0, 0);
                    }
                }
                s.dpi = dpi;
                let old = s.fonts;
                s.fonts = Fonts::new(dpi);
                old.free();
                SendMessageW(s.body_box, WM_SETFONT, s.fonts.body as usize, 1);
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
                for control in controls_list {
                    if !is_null(control) {
                        SendMessageW(control, WM_SETREDRAW, 1, 0);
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

/// A small window with a title, some text and an OK button.
pub(crate) unsafe fn prompt(p: *mut App, title: &str, text: &str) {
    show(p, title, text, false);
}

/// The About window: selectable text, and buttons to copy it or open the
/// folders that hold the config file and the log.
pub(crate) unsafe fn about(p: *mut App, title: &str, text: &str) {
    show(p, title, text, true);
}

unsafe fn show(p: *mut App, title: &str, text: &str, about: bool) {
    let class = widget::wide(PROMPT_CLASS);
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = Some(prompt_proc);
    wc.hInstance = (*p).hinst;
    wc.lpszClassName = class.as_ptr();
    RegisterClassW(&wc);

    let wide_title = widget::wide(title);
    let hwnd = CreateWindowExW(
        WS_EX_APPWINDOW,
        class.as_ptr(),
        wide_title.as_ptr(),
        WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN,
        0,
        0,
        420,
        300,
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

    let dpi = match GetDpiForWindow(hwnd) {
        0 => 96,
        found => found,
    };
    let dark = !system_is_light();
    let theme = Theme::of(dark);
    let fonts = Fonts::new(dpi);
    let brush_window = CreateSolidBrush(theme.window);
    let hinst = (*p).hinst;
    let body_text = if about {
        edit_text(text)
    } else {
        text.to_string()
    };

    let body_box = if about {
        // A read-only edit lets the user select lines and press Ctrl+C.
        let hwnd = gfx::create_child(
            hwnd,
            "EDIT",
            &body_text,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_MULTILINE | ES_READONLY | ES_NOHIDESEL,
            0,
            0,
            hinst,
        );
        SendMessageW(hwnd, EM_SETMARGINS, EC_LEFTMARGIN | EC_RIGHTMARGIN, 0);
        controls::skin_edit(hwnd);
        hwnd
    } else {
        gfx::create_child(
            hwnd,
            "STATIC",
            &body_text,
            WS_CHILD | WS_VISIBLE | SS_NOPREFIX,
            0,
            0,
            hinst,
        )
    };
    let ok = make_button(hwnd, "OK", IDOK, hinst);
    let open_config = if about {
        make_button(hwnd, "Open config folder", ID_OPEN_CONFIG, hinst)
    } else {
        no_hwnd()
    };
    let open_log = if about {
        make_button(hwnd, "Open log folder", ID_OPEN_LOG, hinst)
    } else {
        no_hwnd()
    };
    let copy_button = if about {
        make_button(hwnd, "Copy", ID_COPY, hinst)
    } else {
        no_hwnd()
    };

    let state = Box::new(Prompt {
        hwnd,
        body_box,
        ok,
        open_config,
        open_log,
        copy_button,
        about,
        dpi,
        theme,
        fonts,
        brush_window,
        title: title.to_string(),
        text: body_text,
        body_height: 0,
    });
    let raw = Box::into_raw(state);
    PROMPT.store(raw, Ordering::Relaxed);
    let s = &mut *raw;
    SendMessageW(s.body_box, WM_SETFONT, s.fonts.body as usize, 1);
    apply_layout(s);

    // Centre it on the readout's monitor, where the settings window sits.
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
    if about {
        SetFocus(s.body_box);
    } else {
        SetFocus(s.ok);
    }

    let mut msg: MSG = std::mem::zeroed();
    while IsWindow(hwnd) != 0 && GetMessageW(&mut msg, no_hwnd(), 0, 0) > 0 {
        if msg.message == WM_KEYDOWN && (msg.hwnd == hwnd || GetParent(msg.hwnd) == hwnd) {
            let key = msg.wParam as u32;
            if key == VK_TAB {
                controls::set_keyboard_nav(true);
            }
            if !PROMPT.load(Ordering::Relaxed).is_null() {
                if key == VK_RETURN {
                    DestroyWindow(hwnd);
                    continue;
                }
                if key == VK_ESCAPE {
                    DestroyWindow(hwnd);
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

    let raw = PROMPT.swap(std::ptr::null_mut(), Ordering::Relaxed);
    if !raw.is_null() {
        let state = Box::from_raw(raw);
        state.fonts.free();
        if !is_null(state.brush_window) {
            DeleteObject(state.brush_window as HGDIOBJ);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::layout;
    use crate::ui::theme::scale;
    use crate::win32::RECT;

    fn inside(outer: RECT, inner: RECT) -> bool {
        inner.left >= outer.left
            && inner.top >= outer.top
            && inner.right <= outer.right
            && inner.bottom <= outer.bottom
    }

    #[test]
    fn the_about_buttons_fit_inside_the_window_at_every_scale() {
        for dpi in [96, 120, 144, 192] {
            let l = layout(dpi, true, scale(120, dpi));
            let page = RECT {
                left: 0,
                top: 0,
                right: l.width,
                bottom: l.height,
            };
            for rect in [
                l.title,
                l.body,
                l.open_config,
                l.open_log,
                l.copy,
                l.ok,
            ] {
                let shown = format!(
                    "{dpi} dpi: {},{}..{},{} deep",
                    rect.left, rect.top, rect.right, rect.bottom
                );
                assert!(inside(page, rect), "{shown}");
                if dpi == 96 {
                    assert_eq!(rect.left % 4, 0, "{shown}");
                    assert_eq!(rect.top % 4, 0, "{shown}");
                }
            }
            let button_h = scale(32, dpi);
            assert_eq!(l.ok.bottom - l.ok.top, button_h);
            assert_eq!(l.copy.bottom - l.copy.top, button_h);
            assert_eq!(l.open_config.bottom - l.open_config.top, button_h);
            assert_eq!(l.open_log.bottom - l.open_log.top, button_h);
            assert!(l.body.bottom <= l.open_config.top);
            assert!(l.open_config.right <= l.open_log.left);
            assert!(l.open_config.bottom <= l.copy.top);
            assert!(l.copy.right <= l.ok.left);
            assert_eq!(l.body.right - l.body.left, scale(372, dpi));
        }
    }

    #[test]
    fn edit_lines_use_crlf_without_doubling() {
        assert_eq!(super::edit_text("a\nb"), "a\r\nb");
        assert_eq!(super::edit_text("a\r\nb\r\n"), "a\r\nb\r\n");
    }

    #[test]
    fn a_notice_keeps_its_single_ok_button_and_no_folder_buttons() {
        let l = layout(96, false, 80);
        assert_eq!(l.width, 420);
        assert_eq!(l.height, 64 + 80 + 24 + 32 + 24);
        assert_eq!(l.ok.right, 396);
        assert_eq!((l.open_config.right, l.open_log.right, l.copy.right), (0, 0, 0));
    }
}
