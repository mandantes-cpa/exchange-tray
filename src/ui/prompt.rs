//! The small prompt window: a title, some text and one or two buttons, with a
//! field when the caller needs an answer. The About box and the feed status
//! error use it too.

use std::sync::atomic::{AtomicPtr, Ordering};

use crate::ui::controls::{self, Face};
use crate::ui::gfx::{self, r};
use crate::ui::theme::{scale, Fonts, Theme};
use crate::win::{
    app_icon, dark_caption, is_null, no_hmenu, no_hwnd, rounded_corners, system_is_light, App,
};
use crate::win32::*;
use crate::widget;

const PROMPT_CLASS: &str = "ExchangeTrayPrompt";
const ID_EDIT: usize = 100;

static PROMPT: AtomicPtr<Prompt> = AtomicPtr::new(std::ptr::null_mut());

struct Prompt {
    hwnd: HWND,
    body_box: HWND,
    edit: HWND,
    save: HWND,
    cancel: HWND,
    dpi: u32,
    theme: Theme,
    fonts: Fonts,
    brush_edit: HBRUSH,
    brush_window: HBRUSH,
    title: String,
    text: String,
    body_height: i32,
    answer: Option<String>,
}

struct PromptLayout {
    width: i32,
    height: i32,
    title: RECT,
    body: RECT,
    field: RECT,
    save: RECT,
    cancel: RECT,
}

fn layout(dpi: u32, has_field: bool, body_height: i32) -> PromptLayout {
    let u = |px: i32| scale(px, dpi);
    let width = u(420);
    let title = r(u(24), u(24), u(396), u(52));
    let body_h = body_height.max(u(20));
    let body = r(u(24), u(64), u(396), u(64) + body_h);

    let (field, buttons_y) = if has_field {
        let top = body.bottom + u(16);
        let field = r(u(24), top, u(396), top + u(32));
        (field, field.bottom + u(24))
    } else {
        (r(0, 0, 0, 0), body.bottom + u(24))
    };

    let button_w = u(80);
    let button_h = u(32);
    let right = u(396);
    let cancel = if has_field {
        r(right - button_w, buttons_y, right, buttons_y + button_h)
    } else {
        r(0, 0, 0, 0)
    };
    let save = if has_field {
        r(
            cancel.left - u(8) - button_w,
            buttons_y,
            cancel.left - u(8),
            buttons_y + button_h,
        )
    } else {
        r(right - button_w, buttons_y, right, buttons_y + button_h)
    };
    let height = buttons_y + button_h + u(24);
    PromptLayout {
        width,
        height,
        title,
        body,
        field,
        save,
        cancel,
    }
}

unsafe fn measure_body(s: &Prompt) -> i32 {
    if s.text.is_empty() {
        return scale(20, s.dpi);
    }
    let dc = GetDC(s.hwnd);
    if dc.is_null() {
        return scale(20, s.dpi);
    }
    let width = scale(372, s.dpi).max(1);
    let height = gfx::wrapped_height(dc, s.fonts.body, &s.text, width);
    ReleaseDC(s.hwnd, dc);
    height.max(scale(20, s.dpi))
}

unsafe fn apply_fonts(s: &Prompt) {
    for (control, font) in [(s.body_box, s.fonts.body), (s.edit, s.fonts.body)] {
        if !is_null(control) {
            SendMessageW(control, WM_SETFONT, font as usize, 1);
        }
    }
}

unsafe fn apply_layout(s: &mut Prompt) {
    s.body_height = measure_body(s);
    let has_field = !is_null(s.edit);
    let l = layout(s.dpi, has_field, s.body_height);
    gfx::place(s.body_box, l.body);
    if has_field {
        controls::place_field(s.edit, l.field, s.dpi, s.fonts.body);
    }
    gfx::place(s.save, l.save);
    if !s.cancel.is_null() {
        gfx::place(s.cancel, l.cancel);
    }
    gfx::fit_client(s.hwnd, l.width, l.height);
}

unsafe fn accept(s: &mut Prompt) {
    if !is_null(s.edit) {
        s.answer = Some(gfx::control_text(s.edit).trim().to_string());
    }
    DestroyWindow(s.hwnd);
}

unsafe fn paint(s: &Prompt, target: HDC) {
    let mut client: RECT = std::mem::zeroed();
    GetClientRect(s.hwnd, &mut client);
    let Some(buffer) = gfx::Buffer::new(target, client.right, client.bottom) else {
        return;
    };
    let dc = buffer.dc();
    let l = layout(s.dpi, !is_null(s.edit), s.body_height);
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
    if !is_null(s.edit) {
        controls::draw_field(
            dc,
            l.field,
            controls::edit_focused(s.edit),
            &s.theme,
            s.dpi,
        );
    }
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
            let s = &mut *state;
            let id = w & 0xffff;
            if id == IDOK {
                accept(s);
            } else if id == IDCANCEL {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_DRAWITEM => {
            let s = &*state;
            let item = &*(l as *const DRAWITEMSTRUCT);
            match item.CtlID as usize {
                IDOK => {
                    let label = if !is_null(s.edit) { "Save" } else { "OK" };
                    controls::draw_button(
                        item,
                        &s.theme,
                        &s.fonts,
                        Face::Primary,
                        label,
                        false,
                        s.theme.window,
                    )
                }
                IDCANCEL => controls::draw_button(
                    item,
                    &s.theme,
                    &s.fonts,
                    Face::Standard,
                    "Cancel",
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
                SendMessageW(hwnd, WM_SETREDRAW, 0, 0);
                for control in [s.body_box, s.edit, s.save, s.cancel] {
                    if !is_null(control) {
                        SendMessageW(control, WM_SETREDRAW, 0, 0);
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
                for control in [s.body_box, s.edit, s.save, s.cancel] {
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

/// A small window with a title, some text and one button, and a field when
/// `field` is set. Returns the trimmed text (empty means "remove the token") or
/// None when cancelled.
pub(crate) unsafe fn prompt(
    p: *mut App,
    title: &str,
    text: &str,
    field: bool,
) -> Option<String> {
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
        return None;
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
    let brush_edit = CreateSolidBrush(theme.control);
    let brush_window = CreateSolidBrush(theme.window);
    let hinst = (*p).hinst;

    let body_box = gfx::create_child(
        hwnd,
        "STATIC",
        text,
        WS_CHILD | WS_VISIBLE | SS_NOPREFIX,
        0,
        0,
        hinst,
    );
    let edit = if field {
        let hwnd = gfx::create_child(
            hwnd,
            "EDIT",
            "",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
            0,
            ID_EDIT,
            hinst,
        );
        controls::skin_edit(hwnd);
        hwnd
    } else {
        no_hwnd()
    };
    let save = make_button(hwnd, if field { "Save" } else { "OK" }, IDOK, hinst);
    let cancel = if field {
        make_button(hwnd, "Cancel", IDCANCEL, hinst)
    } else {
        no_hwnd()
    };

    let state = Box::new(Prompt {
        hwnd,
        body_box,
        edit,
        save,
        cancel,
        dpi,
        theme,
        fonts,
        brush_edit,
        brush_window,
        title: title.to_string(),
        text: text.to_string(),
        body_height: 0,
        answer: None,
    });
    let raw = Box::into_raw(state);
    PROMPT.store(raw, Ordering::Relaxed);
    let s = &mut *raw;
    apply_fonts(s);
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
    if !is_null(s.edit) {
        SetFocus(s.edit);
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
            let ptr = PROMPT.load(Ordering::Relaxed);
            if !ptr.is_null() {
                if key == VK_RETURN {
                    accept(&mut *ptr);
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
    if raw.is_null() {
        None
    } else {
        let state = Box::from_raw(raw);
        let answer = state.answer.clone();
        state.fonts.free();
        for brush in [state.brush_edit, state.brush_window] {
            if !is_null(brush) {
                DeleteObject(brush as HGDIOBJ);
            }
        }
        answer
    }
}
