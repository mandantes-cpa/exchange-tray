use std::ffi::c_void;
use std::ptr::null;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::Arc;

use crate::win32::*;

use crate::config::Config;
use crate::link::{status_url, Net, WM_APP_RATE};
use crate::state::Shared;
use crate::ui::gfx::{arrow_at, draw_trend_arrow};
use crate::widget::{self, Placement};

const HOST_CLASS: &str = "ExchangeTrayHost";
const WIDGET_CLASS: &str = "ExchangeTrayWidget";
const MUTEX_NAME: &str = "Local\\ExchangeTray.SingleInstance";
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_NAME: &str = "ExchangeTray";
const CF_UNICODETEXT: u32 = 13;

const WM_APP_REFRESH: u32 = WM_APP + 1;
const WM_APP_TRAY: u32 = WM_APP + 2;
const WM_APP_MENU: u32 = WM_APP + 3;
/// Open the settings window from outside, for a script or a second start.
const WM_APP_SETTINGS: u32 = WM_APP + 5;

const TRAY_UID: u32 = 1;
const TIMER_ID: usize = 1;
const TIMER_MS: u32 = 2000;
/// Fullscreen comes and goes in under a second, so the window state is checked
/// more often than the rate; the call is local and cheaper than a redraw.
const TIMER_STATE: usize = 2;
const TIMER_STATE_MS: u32 = 500;
const ID_REFRESH: usize = 100;
const ID_SWAP: usize = 101;
const ID_COPY: usize = 102;
const ID_AUTOSTART: usize = 104;
const ID_ABOUT: usize = 105;
const ID_EXIT: usize = 106;
const ID_SETTINGS: usize = 107;
/// Opens the feed's status page in the browser.
const ID_FEED_STATUS: usize = 114;
const ID_UPDATE: usize = 115;
const ID_DOWNLOAD: usize = 116;

const ID_FROM_FIRST: usize = 1000;
const ID_TO_FIRST: usize = 2000;

/// The app's own icon, at the size asked for. It is a resource of the exe, so
/// the file, the tray and the dialogs all show the same picture.
pub(crate) unsafe fn app_icon(size: i32) -> HICON {
    LoadImageW(
        GetModuleHandleW(null()),
        1usize as PCWSTR,
        IMAGE_ICON,
        size,
        size,
        LR_DEFAULTCOLOR,
    ) as HICON
}

fn about_text() -> String {
    format!(
        "Exchange Tray {}\n\n\
Exchange Tray shows one exchange rate in the Windows taskbar, next to the clock. Hover over the \
readout to see where the rate came from and when it was quoted. Click it to change the pair or \
open Settings.\n\n\
Rate: the Wise mid-market rate, from your own rate feed - a \
Cloudflare Worker you deploy once. Cloudflare checks the rate every minute and tells this app \
only when the rate changed, so the app never asks Wise itself. Mid-market is the rate before any \
fee, not what a transfer would fetch.\n\n\
Settings: choose \"Settings...\" in the menu to set the pair, the label, the decimals and the \
rate feed address. The key in that address is a secret, \
so keep it to yourself.\n\n\
Config: %APPDATA%\\ExchangeTray\\config.toml\nLog: %LOCALAPPDATA%\\ExchangeTray\\exchange-tray.log",
        env!("CARGO_PKG_VERSION")
    )
}

pub(crate) static APP: AtomicPtr<App> = AtomicPtr::new(std::ptr::null_mut());
static INSTANCE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

pub(crate) fn no_hwnd() -> HWND {
    unsafe { std::mem::zeroed() }
}

fn no_hinstance() -> HINSTANCE {
    unsafe { std::mem::zeroed() }
}

pub(crate) fn no_hmenu() -> HMENU {
    unsafe { std::mem::zeroed() }
}

pub(crate) fn is_null(handle: *mut c_void) -> bool {
    handle.is_null()
}

#[derive(Clone, Copy, PartialEq)]
struct Geo {
    placement: Placement,
    size: (i32, i32),
    dpi: u32,
}

pub(crate) struct App {
    pub(crate) host: HWND,
    pub(crate) widget: HWND,
    pub(crate) hinst: HINSTANCE,
    pub(crate) cfg: Config,
    pub(crate) shared: Arc<Shared>,
    pub(crate) net: Net,
    dark: bool,
    dpi: u32,
    font: HFONT,
    measure_dc: HDC,
    mem_dc: HDC,
    mem_bmp: HBITMAP,
    /// The surface's pixels, 0xAARRGGBB, top row first.
    bits: *mut u32,
    mem_size: (i32, i32),
    /// What the surface already shows, so a tick that changes nothing does not
    /// recompose and hand the same pixels back to the compositor.
    presented: Option<(i32, i32, bool, bool, Vec<u16>)>,
    geo: Option<Geo>,
    /// Taskbar we are docked to, kept across relayouts so the widget stays on
    /// one monitor until that taskbar goes away.
    pinned: HWND,
    /// Taskbar the widget window was created owned by. Ownership cannot move
    /// after creation (SetWindowLongPtrW refuses another process's window), so
    /// the window is rebuilt when the docked taskbar changes.
    owner: HWND,
    text: Vec<u16>,
    stale: bool,
    /// The state the text and tooltip were built from: worker version and stale
    /// flag. Equal means an idle tick has nothing to compose, measure or compare.
    rendered: Option<(u64, bool)>,
    tray_sig: String,
    tray_added: bool,
    tooltip: HWND,
    tooltip_text: Vec<u16>,
    /// Out of the way because a fullscreen app covers the taskbar's monitor.
    hidden: bool,
    /// Currency list the open menu was built from, so its ids stay valid.
    menu_codes: Vec<String>,
    /// The tray icon, made once from the embedded .ico.
    icon: HICON,
    /// What the shell shows when the pointer rests on the tray icon.
    tray_tip: Vec<u16>,
    taskbar_msg: u32,
}

/// Poke a running instance and report whether this process should exit.
pub unsafe fn handoff_to_existing() -> bool {
    let name = widget::wide(MUTEX_NAME);
    let handle = CreateMutexW(null(), 1, name.as_ptr());
    if GetLastError() == ERROR_ALREADY_EXISTS {
        let class = widget::wide(HOST_CLASS);
        let host = FindWindowW(class.as_ptr(), null());
        if !is_null(host) {
            PostMessageW(host, WM_APP_REFRESH, 0, 0);
        }
        return true;
    }
    INSTANCE.store(handle, Ordering::Relaxed);
    false
}

pub unsafe fn run(cfg: Config, shared: Arc<Shared>, net: Net, first_run: bool) {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

    let hinst = GetModuleHandleW(null()) as HINSTANCE;
    let host_class = widget::wide(HOST_CLASS);
    let widget_class = widget::wide(WIDGET_CLASS);
    let title = widget::wide("Exchange Tray");

    let mut host_wc: WNDCLASSW = std::mem::zeroed();
    host_wc.lpfnWndProc = Some(host_proc);
    host_wc.hInstance = hinst;
    host_wc.lpszClassName = host_class.as_ptr();
    RegisterClassW(&host_wc);

    let mut widget_wc: WNDCLASSW = std::mem::zeroed();
    widget_wc.style = CS_HREDRAW | CS_VREDRAW;
    widget_wc.lpfnWndProc = Some(widget_proc);
    widget_wc.hInstance = hinst;
    // A hand cursor is the hint that the readout itself is clickable.
    widget_wc.hCursor = LoadCursorW(no_hinstance(), IDC_HAND);
    widget_wc.lpszClassName = widget_class.as_ptr();
    RegisterClassW(&widget_wc);

    let host = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        host_class.as_ptr(),
        title.as_ptr(),
        WS_POPUP,
        0,
        0,
        0,
        0,
        no_hwnd(),
        no_hmenu(),
        hinst,
        null(),
    );
    if is_null(host) {
        return;
    }

    // The menu follows the same light or dark as the readout.
    let dark = !system_is_light();
    set_menu_theme(dark);

    // Lock and unlock are announced to this window, so the fetch timer can stay
    // quiet while nobody can read the number.
    watch_session(host);

    // One DC for the life of the app: it measures every line the readout shows.
    let measure_dc = CreateCompatibleDC(no_hdc());

    let app = Box::into_raw(Box::new(App {
        host,
        widget: no_hwnd(),
        hinst,
        dark,
        dpi: 96,
        font: make_widget_font(96),
        measure_dc,
        mem_dc: no_hdc(),
        mem_bmp: no_hbitmap(),
        bits: std::ptr::null_mut(),
        mem_size: (0, 0),
        presented: None,
        geo: None,
        pinned: no_hwnd(),
        owner: no_hwnd(),
        text: widget::wide("—"),
        stale: false,
        rendered: None,
        tray_sig: String::new(),
        tray_added: false,
        tooltip: no_hwnd(),
        tooltip_text: Vec::new(),
        hidden: false,
        menu_codes: Vec::new(),
        icon: app_icon(GetSystemMetrics(SM_CXSMICON)),
        tray_tip: Vec::new(),
        taskbar_msg: RegisterWindowMessageW(widget::wide("TaskbarCreated").as_ptr()),
        cfg,
        shared,
        net,
    }));
    APP.store(app, Ordering::Relaxed);
    // The connection thread knows where to post a message from now on.
    (*app).net.attach(host);

    recreate_widget(app, no_hwnd());
    relayout(&mut *app);
    tray_update(&mut *app);
    SetTimer(host, TIMER_ID, TIMER_MS, null());
    SetTimer(host, TIMER_STATE, TIMER_STATE_MS, null());

    // First start: choose the pair and paste the feed address where each choice
    // shows its effect, instead of leaving the readout on a dash.
    if first_run {
        crate::ui::settings::open_settings(app);
    }

    // One quiet check for a newer release, after the feed has had a moment.
    crate::update::start(host);

    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, no_hwnd(), 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

fn no_hdc() -> HDC {
    unsafe { std::mem::zeroed() }
}

fn no_hfont() -> HFONT {
    unsafe { std::mem::zeroed() }
}

fn no_hbitmap() -> HBITMAP {
    unsafe { std::mem::zeroed() }
}

unsafe extern "system" fn host_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let p = APP.load(Ordering::Relaxed);
    if p.is_null() {
        return DefWindowProcW(hwnd, msg, w, l);
    }

    let taskbar_msg = (*p).taskbar_msg;
    if taskbar_msg != 0 && msg == taskbar_msg {
        // Explorer restarted: our tray icon and the taskbar we docked to are gone.
        (*p).tray_added = false;
        (*p).pinned = no_hwnd();
        recreate_widget(p, no_hwnd());
        relayout(&mut *p);
        tray_update(&mut *p);
        return 0;
    }

    match msg {
        WM_TIMER => {
            if w == TIMER_ID {
                on_timer(p);
            } else if w == TIMER_STATE {
                on_state_timer(p);
            }
            0
        }
        WM_COMMAND => {
            on_command(p, w & 0xffff);
            0
        }
        WM_APP_TRAY => {
            on_tray(p, (l & 0xffff) as u32);
            0
        }
        WM_APP_REFRESH => {
            (*p).net.poke();
            0
        }
        WM_APP_RATE => {
            // A message from the feed: redraw now instead of at the next tick.
            relayout(&mut *p);
            0
        }
        WM_APP_MENU => {
            open_menu(p);
            0
        }
        crate::update::WM_APP_UPDATE => {
            on_update(p);
            0
        }
        WM_APP_SETTINGS => {
            crate::ui::settings::open_settings(p);
            0
        }
        WM_DISPLAYCHANGE => {
            // Monitors came or went: the taskbar we were docked to may have gone
            // with them, so pick again from where the pointer is now.
            let a = &mut *p;
            a.geo = None;
            a.pinned = no_hwnd();
            relayout(a);
            0
        }
        WM_SETTINGCHANGE | WM_THEMECHANGED => {
            let a = &mut *p;
            // Light or dark is read here, not on every tick: this is the message
            // Windows broadcasts when the personalisation setting changes.
            a.dark = !system_is_light();
            set_menu_theme(a.dark);
            a.geo = None;
            relayout(a);
            0
        }
        WM_POWERBROADCAST => {
            // Back from sleep: the number on screen dates from before the sleep.
            if w as u32 == PBT_APMRESUMEAUTOMATIC || w as u32 == PBT_APMRESUMESUSPEND {
                // Back from sleep the socket is stale, so it is remade at once.
                // The timers restart first: the number was current when the
                // screen went off, and it must not turn grey in the moment
                // before the new link speaks.
                (*p).shared.restart_checks();
                (*p).net.poke();
            }
            0
        }
        WM_WTSSESSION_CHANGE => {
            // The unlock is when somebody looks at the number again.
            if w == WTS_SESSION_UNLOCK {
                (*p).shared.restart_checks();
                (*p).net.poke();
            }
            0
        }
        WM_DESTROY => {
            cleanup(p);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

unsafe extern "system" fn widget_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let p = APP.load(Ordering::Relaxed);
    if p.is_null() {
        return DefWindowProcW(hwnd, msg, w, l);
    }

    match msg {
        WM_PAINT => {
            paint(&mut *p);
            0
        }
        WM_ERASEBKGND => 1,
        // Left or right click on the readout itself opens the currency menu.
        WM_LBUTTONUP | WM_RBUTTONUP | WM_CONTEXTMENU => {
            PostMessageW((*p).host, WM_APP_MENU, 0, 0);
            0
        }
        WM_DPICHANGED => {
            on_dpi(p, w);
            0
        }
        WM_DESTROY => {
            if (*p).widget == hwnd {
                (*p).widget = no_hwnd();
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

fn rgb(r: u32, g: u32, b: u32) -> COLORREF {
    (r | (g << 8) | (b << 16)) as COLORREF
}

/// (Re)create the readout window, owned by `owner`, the taskbar it docks to.
///
/// The owner has to be given at creation: SetWindowLongPtrW(GWLP_HWNDPARENT) only
/// accepts a window in the same process and fails with ERROR_INVALID_PARAMETER for
/// anybody else's, so the readout was never actually attached to the taskbar it
/// floats on. Windows keeps an owned window above its owner, which is what stops
/// the shell's restacking (opening Start, the tray flyout, task view) from burying
/// the readout under the taskbar until the next watchdog tick.
unsafe fn recreate_widget(p: *mut App, owner: HWND) {
    if !is_null((*p).widget) && IsWindow((*p).widget) != 0 {
        DestroyWindow((*p).widget);
    }
    (*p).widget = no_hwnd();
    if !is_null((*p).tooltip) {
        DestroyWindow((*p).tooltip);
        (*p).tooltip = no_hwnd();
    }
    (*p).geo = None;
    (*p).mem_size = (0, 0);
    (*p).bits = std::ptr::null_mut();
    (*p).presented = None;

    let class = widget::wide(WIDGET_CLASS);
    let title = widget::wide("");
    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_LAYERED,
        class.as_ptr(),
        title.as_ptr(),
        WS_POPUP,
        0,
        0,
        10,
        10,
        // For a WS_POPUP window the parent argument is its owner, and this one
        // does accept a window from another process.
        owner,
        no_hmenu(),
        (*p).hinst,
        null(),
    );
    (*p).widget = hwnd;
    (*p).owner = owner;
    create_tooltip(&mut *p);
}

/// The readout's surface: a 32-bit DIB with an alpha channel, sized to the window.
unsafe fn ensure_surface(a: &mut App, width: i32, height: i32) {
    if a.mem_size == (width, height) && !is_null(a.mem_dc) && !a.bits.is_null() {
        return;
    }
    if !is_null(a.mem_dc) {
        DeleteDC(a.mem_dc);
        a.mem_dc = no_hdc();
    }
    if !is_null(a.mem_bmp) {
        DeleteObject(a.mem_bmp as HGDIOBJ);
        a.mem_bmp = no_hbitmap();
    }
    a.bits = std::ptr::null_mut();
    a.mem_size = (0, 0);
    a.presented = None;

    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = width;
    // Negative height puts the first row at the top, which is the order
    // UpdateLayeredWindow expects.
    info.bmiHeader.biHeight = -height;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;

    let mut bits: *mut c_void = std::ptr::null_mut();
    let dib = CreateDIBSection(
        no_hdc(),
        &info,
        DIB_RGB_COLORS,
        &mut bits,
        std::ptr::null_mut(),
        0,
    );
    if is_null(dib) || bits.is_null() {
        return;
    }
    a.mem_dc = CreateCompatibleDC(no_hdc());
    if is_null(a.mem_dc) {
        DeleteObject(dib as HGDIOBJ);
        return;
    }
    SelectObject(a.mem_dc, dib as HGDIOBJ);
    a.mem_bmp = dib;
    a.bits = bits as *mut u32;
    a.mem_size = (width, height);
}

/// How much ink one surface pixel carries.
///
/// GDI renders ClearType here even though the font asks for grayscale smoothing:
/// the three channels are that pixel's red, green and blue subpixels, and only their
/// average is the coverage a transparent surface can carry. Reading the low byte
/// alone painted one side of every stem solid white, which is what made the readout
/// read heavier than the clock beside it.
fn ink(pixel: u32) -> u32 {
    ((pixel & 0xff) + ((pixel >> 8) & 0xff) + ((pixel >> 16) & 0xff)) / 3
}

/// Compose the readout with transparent surroundings and hand it to the window as
/// premultiplied alpha, so only the glyphs are painted and whatever is behind the
/// taskbar shows through. No background colour is ever chosen, so a translucent
/// taskbar, a wallpaper-tinted one and the desktop all look the same.
unsafe fn present(a: &mut App) {
    if is_null(a.widget) || IsWindow(a.widget) == 0 {
        return;
    }
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(a.widget, &mut rc);
    let width = rc.right - rc.left;
    let height = rc.bottom - rc.top;
    if width <= 0 || height <= 0 {
        return;
    }
    ensure_surface(a, width, height);
    if is_null(a.mem_dc) || a.bits.is_null() {
        return;
    }
    let unchanged = a.presented.as_ref().is_some_and(|p| {
        p.0 == width && p.1 == height && p.2 == a.dark && p.3 == a.stale && p.4 == a.text
    });
    if unchanged {
        return;
    }

    // Alpha 1, colour 0: invisible, but not alpha 0, so the pixel still belongs to
    // the window and a click between two glyphs still opens the menu.
    let pixels = std::slice::from_raw_parts_mut(a.bits, (width * height) as usize);
    for pixel in pixels.iter_mut() {
        *pixel = 0x0100_0000;
    }

    // White on the empty surface, so every touched pixel's value is that glyph
    // pixel's coverage; the real colour is applied below.
    let mut text_rect = rc;
    let previous_font = SelectObject(a.mem_dc, a.font as HGDIOBJ);
    SetBkMode(a.mem_dc, TRANSPARENT);
    SetTextColor(a.mem_dc, rgb(255, 255, 255));
    DrawTextW(
        a.mem_dc,
        a.text.as_ptr(),
        -1,
        &mut text_rect,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    if let Some((at, rising)) = arrow_at(&a.text) {
        draw_trend_arrow(a.mem_dc, pixels, width, height, &a.text, at, rising, DT_CENTER);
    }
    SelectObject(a.mem_dc, previous_font);

    let colour = if a.stale {
        if a.dark {
            rgb(150, 150, 150)
        } else {
            rgb(118, 118, 118)
        }
    } else if a.dark {
        rgb(255, 255, 255)
    } else {
        rgb(26, 26, 26)
    };
    let red = colour & 0xff;
    let green = (colour >> 8) & 0xff;
    let blue = (colour >> 16) & 0xff;
    for pixel in pixels.iter_mut() {
        let coverage = ink(*pixel);
        if coverage == 0 {
            continue;
        }
        // Premultiplied: each channel already multiplied by the alpha.
        *pixel = (coverage << 24)
            | ((red * coverage / 255) << 16)
            | ((green * coverage / 255) << 8)
            | (blue * coverage / 255);
    }

    let mut window: RECT = std::mem::zeroed();
    if GetWindowRect(a.widget, &mut window) == 0 {
        return;
    }
    let destination = POINT { x: window.left, y: window.top };
    let size = SIZE { cx: width, cy: height };
    let source = POINT { x: 0, y: 0 };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA,
    };
    let screen = GetDC(no_hwnd());
    if is_null(screen) {
        return;
    }
    let shown = UpdateLayeredWindow(
        a.widget,
        screen,
        &destination,
        &size,
        a.mem_dc,
        &source,
        0,
        &blend,
        ULW_ALPHA,
    );
    ReleaseDC(no_hwnd(), screen);
    if shown != 0 {
        a.presented = Some((width, height, a.dark, a.stale, a.text.clone()));
    }
}

unsafe fn paint(a: &mut App) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    BeginPaint(a.widget, &mut ps);
    EndPaint(a.widget, &ps);
    present(a);
}

unsafe fn make_font_with(dpi: u32, quality: u32, weight: i32, face_name: &str) -> HFONT {
    let height = -((9 * dpi as i32 + 36) / 72);
    let face = widget::wide(face_name);
    CreateFontW(
        height,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_TT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        quality,
        DEFAULT_PITCH | FF_DONTCARE,
        face.as_ptr(),
    )
}

/// The face and weight the taskbar sets its own date and time in.
///
/// Windows 11 draws taskbar text in Segoe UI Variable Text, and the clock's date is
/// regular weight: measured at 125 % it has the readout's 11 px caps and stems, it
/// only carries more ink than plain Segoe UI because the shell renders with
/// ClearType's contrast. Matching the face and weight is the honest comparison, so
/// no second face or heavier instance is chased here.
const WIDGET_FACE: &str = "Segoe UI Variable Text";

/// The readout's text.
///
/// It is drawn into a transparent surface, where ClearType's coloured subpixels
/// would fringe against nothing, so it is smoothed in grayscale instead.
pub(crate) unsafe fn make_widget_font(dpi: u32) -> HFONT {
    make_font_with(dpi, ANTIALIASED_QUALITY, FW_NORMAL as i32, WIDGET_FACE)
}

unsafe fn measure(a: &App, text: &[u16]) -> (i32, i32) {
    if is_null(a.measure_dc) || text.len() < 2 {
        return (0, 0);
    }
    let mut size: SIZE = std::mem::zeroed();
    SelectObject(a.measure_dc, a.font as HGDIOBJ);
    GetTextExtentPoint32W(a.measure_dc, text.as_ptr(), (text.len() - 1) as i32, &mut size);
    (size.cx, size.cy)
}

unsafe fn create_tooltip(a: &mut App) {
    if !is_null(a.tooltip) || is_null(a.widget) {
        return;
    }
    let tips_class = widget::wide("tooltips_class32");
    let tip = CreateWindowExW(
        WS_EX_TOPMOST,
        tips_class.as_ptr(),
        null(),
        WS_POPUP | TTS_NOPREFIX | TTS_ALWAYSTIP,
        0,
        0,
        0,
        0,
        a.host,
        no_hmenu(),
        a.hinst,
        null(),
    );
    if is_null(tip) {
        return;
    }
    a.tooltip = tip;
    SendMessageW(tip, TTM_SETMAXTIPWIDTH, 0, 600);

    if a.tooltip_text.is_empty() {
        a.tooltip_text = widget::wide(" ");
    }
    let mut info: TOOLINFOW = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<TOOLINFOW>() as u32;
    info.uFlags = TTF_IDISHWND | TTF_SUBCLASS;
    info.hwnd = a.widget;
    info.uId = a.widget as usize;
    info.lpszText = a.tooltip_text.as_mut_ptr();
    SendMessageW(tip, TTM_ADDTOOLW, 0, &mut info as *mut TOOLINFOW as isize);
}

unsafe fn update_tooltip(a: &mut App) {
    if is_null(a.tooltip) || is_null(a.widget) {
        return;
    }
    if a.tooltip_text.is_empty() {
        a.tooltip_text = widget::wide(" ");
    }
    let mut info: TOOLINFOW = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<TOOLINFOW>() as u32;
    info.uFlags = TTF_IDISHWND;
    info.hwnd = a.widget;
    info.uId = a.widget as usize;
    info.lpszText = a.tooltip_text.as_mut_ptr();
    SendMessageW(
        a.tooltip,
        TTM_UPDATETIPTEXTW,
        0,
        &mut info as *mut TOOLINFOW as isize,
    );
}

/// What the shell shows when the pointer rests on the tray icon: the app, the
/// readout, and where the rate came from.
fn tray_tip_text(line: &[u16], status: &str) -> Vec<u16> {
    let readout = String::from_utf16_lossy(line);
    widget::wide(&format!(
        "Exchange Tray · {} · {status}",
        readout.trim_end_matches('\0')
    ))
}

unsafe fn tray_update(a: &mut App) {
    let mut data: NOTIFYICONDATAW = std::mem::zeroed();
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = a.host;
    data.uID = TRAY_UID;
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    data.uCallbackMessage = WM_APP_TRAY;
    data.hIcon = if is_null(a.icon) {
        LoadIconW(no_hinstance(), IDI_APPLICATION)
    } else {
        a.icon
    };

    // The shell cuts this text at 127 characters, so it is the readout and the
    // app's name, not the whole tooltip.
    let limit = data.szTip.len() - 1;
    let tip: Vec<u16> = a
        .tray_tip
        .iter()
        .copied()
        .filter(|c| *c != 0)
        .take(limit)
        .collect();
    data.szTip[..tip.len()].copy_from_slice(&tip);

    // Modify the icon if it is already there, otherwise add it.
    a.tray_added =
        Shell_NotifyIconW(NIM_MODIFY, &data) != 0 || Shell_NotifyIconW(NIM_ADD, &data) != 0;
}

unsafe fn relayout(a: &mut App) {
    // The shell can take the readout down with it: a rebuilt taskbar destroys the
    // windows it owns, and an explorer restart does not always bring a
    // TaskbarCreated message. Nothing else would ever create it again, so rebuild
    // from nothing and let the placement below dock it.
    if is_null(a.widget) || IsWindow(a.widget) == 0 {
        a.widget = no_hwnd();
        a.owner = no_hwnd();
        a.geo = None;
        a.presented = None;
    }

    // Only a new worker state or the stale mark crossing can change what the
    // readout says, and both are cheap to ask for. The strings, the tooltip and
    // the menu-size calculation are then built only when one of them moved, so a
    // tick that changes nothing allocates nothing.
    let version = a.shared.version.load(Ordering::Relaxed);
    a.stale = a.shared.is_stale();
    let recomposed = a.rendered != Some((version, a.stale));
    if recomposed {
        let display = a.shared.describe(&a.cfg);
        a.text = widget::wide(&display.line);
        a.rendered = Some((version, a.stale));
        let tip = tray_tip_text(&a.text, a.shared.link().status());
        if tip != a.tray_tip {
            a.tray_tip = tip;
            tray_update(a);
        }
        if display.tooltip != a.tray_sig {
            a.tray_sig = display.tooltip.clone();
            a.tooltip_text = widget::wide(&display.tooltip);
            update_tooltip(a);
            tray_update(a);
        }
    }

    let dpi = GetDpiForWindow(a.widget);
    if dpi != 0 && dpi != a.dpi {
        a.dpi = dpi;
        let previous = a.font;
        a.font = make_widget_font(dpi);
        if !is_null(previous) {
            DeleteObject(previous as HGDIOBJ);
        }
    }

    if a.hidden {
        return;
    }

    let (text_w, text_h) = measure(a, &a.text);
    let pad_x = (8 * a.dpi as i32) / 96;
    let pad_y = (2 * a.dpi as i32) / 96;
    let gap = (8 * a.dpi as i32) / 96;
    let mut w = (text_w + pad_x * 2).max(40);
    let mut h = text_h + pad_y * 2;

    let Some(placement) = widget::place(w, h, gap, a.widget, a.host, a.pinned) else {
        return;
    };
    a.pinned = placement.taskbar;
    if a.owner != placement.taskbar {
        // Docked to another taskbar: another monitor, or the shell's new one.
        recreate_widget(a, placement.taskbar);
        if is_null(a.widget) {
            return;
        }
    }
    if placement.horizontal {
        h = h.min((placement.thickness - 4).max(8));
    } else {
        w = w.min((placement.thickness - 4).max(40));
    }

    let geo = Geo {
        placement,
        size: (w, h),
        dpi: a.dpi,
    };
    if a.geo == Some(geo) {
        // The number can change without its width changing, and a window that is
        // not invalidated keeps the pixels it already has: without this, a rate
        // that moves 64.20 -> 64.30 would keep showing 64.20 until something else
        // happened to repaint it.
        if recomposed {
            InvalidateRect(a.widget, null(), 0);
        }
        return;
    }
    a.geo = Some(geo);

    SetWindowPos(
        a.widget,
        HWND_TOPMOST,
        placement.x,
        placement.y,
        w,
        h,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
    InvalidateRect(a.widget, null(), 0);
}

/// Compare a class name read into `buffer` with an ASCII name.
fn class_is(buffer: &[u16], name: &str) -> bool {
    let name = name.as_bytes();
    buffer.len() == name.len()
        && buffer
            .iter()
            .zip(name.iter())
            .all(|(c, n)| *c < 128 && (*c as u8).eq_ignore_ascii_case(n))
}

/// Whether `hwnd` is a taskbar window: the one thing the readout is allowed to
/// sit on top of.
unsafe fn is_taskbar(hwnd: HWND) -> bool {
    let mut buffer = [0u16; 32];
    let length = GetClassNameW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
    if length <= 0 {
        return false;
    }
    let class = &buffer[..length as usize];
    class_is(class, widget::PRIMARY_BAR) || class_is(class, widget::SECONDARY_BAR)
}

/// The taskbar is a topmost window and re-stacks itself as it likes, so keep
/// checking that the widget is still the window on top of its own pixels.
///
/// Only the taskbar itself may push the readout under. A Start menu, a tray
/// flyout or another app's window covering those pixels is meant to be there, and
/// raising the readout over the shell's own menus (which is what an unconditional
/// re-raise does) is a worse bug than being covered for a moment.
unsafe fn ensure_on_top(a: &mut App) {
    if a.hidden || is_null(a.widget) || IsWindow(a.widget) == 0 {
        return;
    }
    let mut rc: RECT = std::mem::zeroed();
    if GetWindowRect(a.widget, &mut rc) == 0 {
        return;
    }
    let point = POINT {
        x: (rc.left + rc.right) / 2,
        y: (rc.top + rc.bottom) / 2,
    };
    let covering = WindowFromPoint(point);
    if is_null(covering) || covering == a.widget {
        return;
    }
    let root = GetAncestor(covering, GA_ROOT);
    if is_null(root) || !is_taskbar(root) {
        return;
    }
    SetWindowPos(
        a.widget,
        HWND_TOPMOST,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
    );
}

/// Windows' busy states: a fullscreen app is up, or a D3D fullscreen app is up.
fn notification_state_fullscreen(state: u32) -> bool {
    state == QUNS_BUSY || state == QUNS_RUNNING_D3D_FULL_SCREEN
}

/// A window covers the whole monitor, including the taskbar band. A maximized
/// window stops at the work area, so it does not count.
fn covers_monitor(window: &RECT, monitor: &RECT) -> bool {
    window.left <= monitor.left
        && window.top <= monitor.top
        && window.right >= monitor.right
        && window.bottom >= monitor.bottom
}

/// The window traits that make a covering window a fullscreen app rather than
/// the desktop, a cloaked shell view, or this app's own window. The caller has
/// already checked that it covers the monitor.
fn fullscreen_candidate(
    visible: bool,
    iconic: bool,
    cloaked: bool,
    shell: bool,
    own: bool,
) -> bool {
    visible && !iconic && !cloaked && !shell && !own
}

struct FullscreenSearch {
    monitor: RECT,
    own_pid: u32,
    found: bool,
}

unsafe extern "system" fn fullscreen_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let search = &mut *(lparam as *mut FullscreenSearch);
    let mut window: RECT = std::mem::zeroed();
    if GetWindowRect(hwnd, &mut window) == 0 || !covers_monitor(&window, &search.monitor) {
        return 1;
    }
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if fullscreen_candidate(
        IsWindowVisible(hwnd) != 0,
        IsIconic(hwnd) != 0,
        is_cloaked(hwnd),
        is_shell_process(hwnd),
        pid == search.own_pid,
    ) {
        search.found = true;
        0
    } else {
        1
    }
}

/// Whether a visible fullscreen app covers the taskbar's monitor, wherever the
/// keyboard focus is. `SHQueryUserNotificationState` first rejects the many
/// covering windows that are not fullscreen apps; the window walk then asks
/// which monitor the fullscreen app is on, so a fullscreen window on another
/// monitor does not hide this taskbar's readout.
unsafe fn fullscreen_on_taskbar(a: &App) -> bool {
    let mut state: u32 = 0;
    if SHQueryUserNotificationState(&mut state) != 0 || !notification_state_fullscreen(state) {
        return false;
    }
    let anchor = if !is_null(a.pinned) {
        a.pinned
    } else if !is_null(a.owner) {
        a.owner
    } else {
        a.widget
    };
    if is_null(anchor) {
        return false;
    }
    let monitor = MonitorFromWindow(anchor, MONITOR_DEFAULTTONEAREST);
    if is_null(monitor) {
        return false;
    }
    let mut info: MONITORINFO = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(monitor, &mut info) == 0 {
        return false;
    }
    let mut own_pid: u32 = 0;
    GetWindowThreadProcessId(a.host, &mut own_pid);
    let mut search = FullscreenSearch {
        monitor: info.rcMonitor,
        own_pid,
        found: false,
    };
    EnumWindows(
        Some(fullscreen_proc),
        &mut search as *mut FullscreenSearch as LPARAM,
    );
    search.found
}

/// Whether a UTF-16 path names `name`, compared by the path's last segment and
/// without regard to case (Windows file names are case-insensitive).
fn ends_with_ignore_case(path: &[u16], name: &str) -> bool {
    let name = name.as_bytes();
    if path.len() < name.len() {
        return false;
    }
    path[path.len() - name.len()..]
        .iter()
        .zip(name.iter())
        .all(|(c, n)| *c < 128 && (*c as u8).eq_ignore_ascii_case(n))
}

/// Whether DWM has cloaked the window, e.g. on another virtual desktop or a
/// suspended UWP view. A cloaked window reports visible but is not on screen.
unsafe fn is_cloaked(hwnd: HWND) -> bool {
    let name = widget::wide("dwmapi.dll");
    let lib = GetModuleHandleW(name.as_ptr());
    let lib = if lib.is_null() {
        LoadLibraryW(name.as_ptr())
    } else {
        lib
    };
    if lib.is_null() {
        return false;
    }
    let proc: FARPROC = GetProcAddress(lib, b"DwmGetWindowAttribute\0".as_ptr());
    if proc.is_null() {
        return false;
    }
    let call: unsafe extern "system" fn(HWND, u32, *mut c_void, u32) -> i32 =
        std::mem::transmute(proc);
    let mut cloaked: u32 = 0;
    let hr = call(
        hwnd,
        DWMWA_CLOAKED,
        &mut cloaked as *mut u32 as *mut c_void,
        4,
    );
    hr == 0 && cloaked != 0
}

/// Whether the window belongs to the shell's own UI rather than to an application.
///
/// Asked of the process image because window classes are shared: a fullscreen UWP
/// video player uses the same `Windows.UI.Core.CoreWindow` class as Start does.
unsafe fn is_shell_process(hwnd: HWND) -> bool {
    if is_null(hwnd) {
        return false;
    }
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == 0 {
        return false;
    }
    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if is_null(process) {
        return false;
    }
    let mut buffer = [0u16; 260];
    let mut length = buffer.len() as u32;
    let ok = QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut length);
    CloseHandle(process);
    if ok == 0 {
        return false;
    }
    const SHELL: [&str; 6] = [
        "explorer.exe",
        "StartMenuExperienceHost.exe",
        "SearchHost.exe",
        "TextInputHost.exe",
        "ShellExperienceHost.exe",
        "ShellHost.exe",
    ];
    let path = &buffer[..length as usize];
    SHELL.iter().any(|name| ends_with_ignore_case(path, name))
}

/// Show or hide the readout with the shell's fullscreen state, once per change.
unsafe fn on_state_timer(p: *mut App) {
    let a = &mut *p;
    let full = fullscreen_on_taskbar(a);
    if full == a.hidden {
        return;
    }
    a.hidden = full;
    // Whatever it was placed for is stale on the way back in, so relayout the
    // first draw either way.
    a.geo = None;
    if full {
        ShowWindow(a.widget, SW_HIDE);
    } else {
        relayout(a);
        // Coming back after a fullscreen app is exactly when the taskbar has been
        // restacked above us, so do not wait for the next tick to get on top.
        ensure_on_top(a);
    }
}

unsafe fn on_timer(p: *mut App) {
    relayout(&mut *p);
}

unsafe fn on_dpi(p: *mut App, wparam: WPARAM) {
    let a = &mut *p;
    let dpi = (wparam & 0xffff) as u32;
    if dpi != 0 && dpi != a.dpi {
        a.dpi = dpi;
        let previous = a.font;
        a.font = make_widget_font(dpi);
        if !is_null(previous) {
            DeleteObject(previous as HGDIOBJ);
        }
    }
    a.geo = None;
    relayout(a);
}

/// A window with a title, some text and one button, in the app's own theme.
unsafe fn notice(p: *mut App, title: &str, text: &str) {
    crate::ui::prompt::prompt(p, title, text);
}

/// GitHub answered the check the user asked for from the menu.
///
/// A check made at start says nothing: a newer version only adds the download
/// item to the menu, so the readout stays quiet.
unsafe fn on_update(p: *mut App) {
    if !crate::update::take_announcement() {
        return;
    }
    match crate::update::answer() {
        Some(crate::update::Answer::Newer(tag)) => notice(
            p,
            "Update available",
            &format!(
                "Version {tag} is available. Choose Download update in the menu to open its page."
            ),
        ),
        Some(crate::update::Answer::Current(tag)) => {
            notice(p, "Up to date", &format!("You have the newest version ({tag})."))
        }
        Some(crate::update::Answer::Failed(problem)) => notice(
            p,
            "Check for updates",
            &format!("Could not check for updates. {problem}"),
        ),
        None => {}
    }
}

unsafe fn on_tray(p: *mut App, event: u32) {
    // Either button on the tray icon opens the menu; "Refresh now" lives there.
    if event == WM_LBUTTONUP || event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
        open_menu(p);
    }
}

/// One From or To menu for the tray: every currency in one list, the pair and
/// the majors first. Windows scrolls a menu that is taller than the screen.
/// `blocked` is the other side's code, greyed out.
unsafe fn code_menu(
    codes: &[String],
    current: &str,
    first_id: usize,
    blocked: Option<&str>,
) -> HMENU {
    let menu = CreatePopupMenu();
    if is_null(menu) {
        return menu;
    }
    for (index, code) in codes.iter().enumerate() {
        add_code(menu, code, index, current, first_id, blocked);
    }
    menu
}

/// One currency row. The id follows the position in the whole list, so the
/// second menu needs no table of its own.
unsafe fn add_code(
    parent: HMENU,
    code: &str,
    index: usize,
    current: &str,
    first_id: usize,
    blocked: Option<&str>,
) {
    let label = widget::wide(code);
    let mut flags = MF_STRING;
    if current == code {
        flags |= MF_CHECKED;
    }
    if blocked == Some(code) {
        flags |= MF_GRAYED;
    }
    AppendMenuW(parent, flags, first_id + index, label.as_ptr());
}

/// The uxtheme module, or null when the system has none. Every themed process
/// has it loaded, so it is only opened when Windows has not.
unsafe fn uxtheme() -> HINSTANCE {
    let name = widget::wide("uxtheme.dll");
    let lib = GetModuleHandleW(name.as_ptr());
    if lib.is_null() {
        LoadLibraryW(name.as_ptr())
    } else {
        lib
    }
}

/// Ask the session to announce when it locks and unlocks.
///
/// wtsapi32 is not in the GNU import libraries this project links against, so
/// the one call needed is looked up in the DLL, as for dwmapi. Without it the
/// app simply keeps its timer, so a missing DLL costs freshness, not function.
unsafe fn watch_session(hwnd: HWND) {
    let name = widget::wide("wtsapi32.dll");
    let lib = GetModuleHandleW(name.as_ptr());
    let lib = if lib.is_null() {
        LoadLibraryW(name.as_ptr())
    } else {
        lib
    };
    if lib.is_null() {
        return;
    }
    let proc: FARPROC = GetProcAddress(lib, b"WTSRegisterSessionNotification\0".as_ptr());
    if proc.is_null() {
        return;
    }
    let call: unsafe extern "system" fn(HWND, u32) -> BOOL = std::mem::transmute(proc);
    call(hwnd, NOTIFY_FOR_THIS_SESSION);
}

/// Compute the window rectangle for a wanted client size at `dpi`.
pub(crate) unsafe fn adjust_window_rect_for_dpi(
    rect: &mut RECT,
    style: u32,
    menu: BOOL,
    ex_style: u32,
    dpi: u32,
) -> bool {
    let name = widget::wide("user32.dll");
    let lib = GetModuleHandleW(name.as_ptr());
    let lib = if lib.is_null() {
        LoadLibraryW(name.as_ptr())
    } else {
        lib
    };
    if lib.is_null() {
        return false;
    }
    let proc: FARPROC = GetProcAddress(lib, b"AdjustWindowRectExForDpi\0".as_ptr());
    if proc.is_null() {
        return false;
    }
    let call: unsafe extern "system" fn(*mut RECT, u32, BOOL, u32, u32) -> BOOL =
        std::mem::transmute(proc);
    call(rect, style, menu, ex_style, dpi) != 0
}

/// Give a window's title bar the dark caption.
///
/// dwmapi is not in the GNU import libraries this project links against, so the
/// one call needed is looked up in the DLL.
pub(crate) unsafe fn dark_caption(hwnd: HWND) {
    let name = widget::wide("dwmapi.dll");
    let lib = GetModuleHandleW(name.as_ptr());
    let lib = if lib.is_null() {
        LoadLibraryW(name.as_ptr())
    } else {
        lib
    };
    if lib.is_null() {
        return;
    }
    let proc: FARPROC = GetProcAddress(lib, b"DwmSetWindowAttribute\0".as_ptr());
    if proc.is_null() {
        return;
    }
    let call: unsafe extern "system" fn(HWND, u32, *const c_void, u32) -> i32 =
        std::mem::transmute(proc);
    let on: i32 = 1;
    call(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        &on as *const i32 as *const c_void,
        4,
    );
}

/// Give a window's standard scrollbar the dark Explorer theme.
pub(crate) unsafe fn dark_scrollbar(hwnd: HWND) {
    let lib = uxtheme();
    if lib.is_null() {
        return;
    }
    let theme: FARPROC = GetProcAddress(lib, b"SetWindowTheme\0".as_ptr());
    if theme.is_null() {
        return;
    }
    let set: unsafe extern "system" fn(HWND, PCWSTR, PCWSTR) -> i32 = std::mem::transmute(theme);
    let name = widget::wide("DarkMode_Explorer");
    set(hwnd, name.as_ptr(), null());
}

/// Put a window and its controls in Windows' dark theme.
///
/// There is no documented call for this either: the theme engine reads a
/// per-window flag, set by an entry point exported by ordinal, and the class is
/// then asked for its dark variant. Controls keep a theme of their own, so each
/// one is done in turn.
pub(crate) unsafe fn darken_window(hwnd: HWND) {
    let lib = uxtheme();
    if lib.is_null() {
        return;
    }
    let allow: FARPROC = GetProcAddress(lib, 133usize as PCSTR);
    let theme: FARPROC = GetProcAddress(lib, b"SetWindowTheme\0".as_ptr());
    if allow.is_null() || theme.is_null() {
        return;
    }
    // The window itself keeps the default theme, and no dark flag: a top-level
    // window with either hands its theme to the menus it owns, and those come up
    // light. Only the controls need the dark theme.
    let mut child = GetWindow(hwnd, GW_CHILD);
    while !child.is_null() {
        darken_tree(child, allow, theme);
        child = GetWindow(child, GW_HWNDNEXT);
    }
}

unsafe fn darken_tree(hwnd: HWND, allow: FARPROC, theme: FARPROC) {
    let flag: unsafe extern "system" fn(HWND, BOOL) -> BOOL = std::mem::transmute(allow);
    let set: unsafe extern "system" fn(HWND, PCWSTR, PCWSTR) -> i32 = std::mem::transmute(theme);
    // A control looks its dark colours up under the name its own class asks
    // for. One name for every class left boxes and buttons in their light
    // colours on a dark fill.
    let mut class = [0u16; 64];
    let length = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
    let class = String::from_utf16_lossy(&class[..length.min(class.len())]);
    if class.eq_ignore_ascii_case("Button") {
        // Push buttons, check boxes and radio buttons take the dark look from
        // the Explorer theme on a current Windows 11. A radio button left on
        // the empty theme draws the old square, grey circle; the themed one
        // draws the round accent dot the rest of Windows uses.
        let style = GetWindowLongW(hwnd, GWL_STYLE) & 0x0f;
        let dark = matches!(style, 0 | 1 | 3 | 4 | 5 | 6 | 9);
        let name = widget::wide(if dark { "DarkMode_Explorer" } else { "" });
        let second = if dark { null() } else { name.as_ptr() };
        set(hwnd, name.as_ptr(), second);
    } else if class.eq_ignore_ascii_case("ComboBox") || class.eq_ignore_ascii_case("Edit") {
        let name = widget::wide("DarkMode_CFD");
        set(hwnd, name.as_ptr(), null());
    } else {
        let name = widget::wide("DarkMode_Explorer");
        set(hwnd, name.as_ptr(), null());
    }
    flag(hwnd, 1);
    SendMessageW(hwnd, WM_THEMECHANGED, 0, 0);
    let mut child = GetWindow(hwnd, GW_CHILD);
    while !child.is_null() {
        darken_tree(child, allow, theme);
        child = GetWindow(child, GW_HWNDNEXT);
    }
}

/// The effective DPI of a monitor, when the system exposes it.
pub(crate) unsafe fn dpi_for_monitor(monitor: HMONITOR) -> Option<u32> {
    let name = widget::wide("shcore.dll");
    let lib = GetModuleHandleW(name.as_ptr());
    let lib = if lib.is_null() {
        LoadLibraryW(name.as_ptr())
    } else {
        lib
    };
    if lib.is_null() {
        return None;
    }
    let proc: FARPROC = GetProcAddress(lib, b"GetDpiForMonitor\0".as_ptr());
    if proc.is_null() {
        return None;
    }
    let call: unsafe extern "system" fn(HMONITOR, u32, *mut u32, *mut u32) -> i32 =
        std::mem::transmute(proc);
    let mut x: u32 = 0;
    let mut y: u32 = 0;
    if call(monitor, 0, &mut x, &mut y) == 0 && x != 0 {
        Some(x)
    } else {
        None
    }
}

unsafe fn corner_preference(hwnd: HWND, preference: i32) {
    let name = widget::wide("dwmapi.dll");
    let lib = GetModuleHandleW(name.as_ptr());
    let lib = if lib.is_null() {
        LoadLibraryW(name.as_ptr())
    } else {
        lib
    };
    if lib.is_null() {
        return;
    }
    let proc: FARPROC = GetProcAddress(lib, b"DwmSetWindowAttribute\0".as_ptr());
    if proc.is_null() {
        return;
    }
    let call: unsafe extern "system" fn(HWND, u32, *const c_void, u32) -> i32 =
        std::mem::transmute(proc);
    call(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE,
        &preference as *const i32 as *const c_void,
        4,
    );
}

/// Round the corners of a window on Windows 11. On an older Windows the call
/// fails and the window keeps its square frame.
pub(crate) unsafe fn rounded_corners(hwnd: HWND) {
    // DWMWCP_ROUND: the rounded corners of every Windows 11 window.
    corner_preference(hwnd, 2);
}

pub(crate) unsafe fn square_corners(hwnd: HWND) {
    // DWMWCP_DONOTROUND: a snapshot must cover its whole rectangle.
    corner_preference(hwnd, 1);
}

/// Wait for DWM to finish composing what is queued, so a covering snapshot is
/// removed only after the window under it is already in the composed frame.
pub(crate) unsafe fn flush_composition() {
    let name = widget::wide("dwmapi.dll");
    let lib = GetModuleHandleW(name.as_ptr());
    let lib = if lib.is_null() {
        LoadLibraryW(name.as_ptr())
    } else {
        lib
    };
    if lib.is_null() {
        return;
    }
    let proc: FARPROC = GetProcAddress(lib, b"DwmFlush\0".as_ptr());
    if proc.is_null() {
        return;
    }
    let call: unsafe extern "system" fn() -> i32 = std::mem::transmute(proc);
    call();
}

/// Tell the theme engine whether the app's menus are dark.
///
/// A Win32 menu has no documented dark switch. These are the uxtheme entry
/// points Windows itself uses, exported by ordinal only; if they are missing
/// the menu stays exactly as Windows draws it.
unsafe fn set_menu_theme(dark: bool) {
    let lib = uxtheme();
    if lib.is_null() {
        return;
    }
    let prefer: FARPROC = GetProcAddress(lib, 135usize as PCSTR);
    if !prefer.is_null() {
        let call: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(prefer);
        // 2 is ForceDark and 3 ForceLight.
        call(if dark { 2 } else { 3 });
    }
    // Menu themes are cached by handle, so the cache is dropped after the change.
    let flush: FARPROC = GetProcAddress(lib, 136usize as PCSTR);
    if !flush.is_null() {
        let call: unsafe extern "system" fn() = std::mem::transmute(flush);
        call();
    }
}

/// How long ago the rate on screen changed, in words.
fn age_label(age: u64) -> String {
    if age < 60 {
        "just now".to_string()
    } else if age < 3600 {
        format!("{} min ago", age / 60)
    } else if age < 86_400 {
        format!("{} h ago", age / 3600)
    } else {
        format!("{} days ago", age / 86_400)
    }
}

unsafe fn open_menu(p: *mut App) {
    let cfg = (*p).cfg.clone();
    let host = (*p).host;
    let link = (*p).shared.link();
    let age = (*p).shared.age_secs();
    let menu = CreatePopupMenu();
    if is_null(menu) {
        return;
    }

    let refresh = widget::wide("Refresh now");
    AppendMenuW(menu, MF_STRING, ID_REFRESH, refresh.as_ptr());
    let swap = widget::wide(&format!("Swap to {}/{}", cfg.to, cfg.from));
    AppendMenuW(menu, MF_STRING, ID_SWAP, swap.as_ptr());

    // A disabled row: where the link to the feed stands, and how old the number
    // is. There is no timer behind the readout, so this is where it is explained.
    let status = if (*p).shared.has_rate() {
        format!("Feed: {} · changed {}", link.status(), age_label(age))
    } else {
        format!("Feed: {}", link.status())
    };
    let status_row = widget::wide(&status);
    AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, status_row.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());

    // The pair in use and the majors first, then everything Wise trades, in one
    // scrolling list: no second level to open.
    let codes = (*p).shared.codes();
    (*p).menu_codes = codes.clone();

    let froms = code_menu(&codes, &cfg.from, ID_FROM_FIRST, None);
    let from_label = widget::wide(&format!("From: {}", cfg.from));
    AppendMenuW(menu, MF_POPUP, froms as usize, from_label.as_ptr());

    let tos = code_menu(&codes, &cfg.to, ID_TO_FIRST, None);
    let to_label = widget::wide(&format!("To: {}", cfg.to));
    AppendMenuW(menu, MF_POPUP, tos as usize, to_label.as_ptr());

    let settings = widget::wide("Settings...");
    AppendMenuW(menu, MF_STRING, ID_SETTINGS, settings.as_ptr());

    // The page the feed serves, built from the same address: the watched pairs
    // and the time of the last check, so the cron can be checked without the
    // Cloudflare dashboard. Grey with no address, since there is nothing to open.
    let status_page = widget::wide("Feed status in browser");
    let status_flags = if cfg.feed_url.trim().is_empty() {
        MF_STRING | MF_GRAYED
    } else {
        MF_STRING
    };
    AppendMenuW(menu, status_flags, ID_FEED_STATUS, status_page.as_ptr());

    let copy = widget::wide(&format!("Copy {}/{}", cfg.from, cfg.to));
    AppendMenuW(menu, MF_STRING, ID_COPY, copy.as_ptr());
    let startup = widget::wide("Start with Windows");
    let startup_flags = if autostart_enabled() {
        MF_STRING | MF_CHECKED
    } else {
        MF_STRING
    };
    AppendMenuW(menu, startup_flags, ID_AUTOSTART, startup.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    let about = widget::wide("About");
    AppendMenuW(menu, MF_STRING, ID_ABOUT, about.as_ptr());
    let update = widget::wide("Check for updates");
    AppendMenuW(menu, MF_STRING, ID_UPDATE, update.as_ptr());
    // Only when GitHub has said there is a newer release. The menu item opens
    // the release page, where the single exe is downloaded.
    if let Some(tag) = crate::update::available() {
        let download = widget::wide(&format!("Download update (v{tag})"));
        AppendMenuW(menu, MF_STRING, ID_DOWNLOAD, download.as_ptr());
    }
    let exit = widget::wide("Exit");
    AppendMenuW(menu, MF_STRING, ID_EXIT, exit.as_ptr());

    let mut point: POINT = std::mem::zeroed();
    GetCursorPos(&mut point);
    SetForegroundWindow(host);
    TrackPopupMenu(
        menu,
        TPM_RIGHTBUTTON | TPM_LEFTALIGN | TPM_BOTTOMALIGN,
        point.x,
        point.y,
        0,
        host,
        null(),
    );
    DestroyMenu(menu);
    PostMessageW(host, WM_NULL, 0, 0);
}

/// Save the settings, hand them to the worker and lay the readout out again.
///
/// The worker's state version is what tells the readout its text is out of date,
/// so every settings change goes through `set_config` rather than clearing the
/// render cache from each menu branch.
pub(crate) unsafe fn settings_changed(a: &mut App) {
    a.cfg.save();
    a.shared.set_config(a.cfg.clone());
    a.geo = None;
    relayout(a);
}

/// Apply a pair picked in the menu, saving and redrawing only if it changed.
unsafe fn apply_pair(a: &mut App, next_from: Option<String>, next_to: Option<String>) {
    let mut changed = false;
    for (slot, next) in [(&mut a.cfg.from, next_from), (&mut a.cfg.to, next_to)] {
        if let Some(code) = next {
            if *slot != code {
                *slot = code;
                changed = true;
            }
        }
    }
    if changed {
        // The pair is part of the feed address, so the connection is remade.
        a.net.poke();
        settings_changed(a);
    }
}

unsafe fn on_command(p: *mut App, id: usize) {
    match id {
        ID_REFRESH => {
            // Ask the feed for the current number again; no timer is involved.
            (*p).net.poke();
        }
        ID_SWAP => {
            let a = &mut *p;
            a.cfg.swap();
            a.shared.forget_prev();
            a.net.poke();
            settings_changed(a);
        }
        ID_COPY => {
            let text = {
                let a = &mut *p;
                a.shared.describe(&a.cfg).tooltip
            };
            copy_text(&text);
        }
        ID_SETTINGS => crate::ui::settings::open_settings(p),
        ID_FEED_STATUS => {
            // The feed address already holds the key, so the page needs no more.
            match status_url(&(*p).cfg.feed_url) {
                Ok(url) => {
                    let operation = widget::wide("open");
                    let page = widget::wide(&url);
                    ShellExecuteW(
                        no_hwnd(),
                        operation.as_ptr(),
                        page.as_ptr(),
                        null(),
                        null(),
                        SW_SHOWNORMAL,
                    );
                }
                Err(problem) => notice(p, "Feed status page", &problem),
            }
        }
        ID_AUTOSTART => set_autostart(!autostart_enabled()),
        ID_ABOUT => {
            crate::ui::prompt::about(p, "About Exchange Tray", &about_text());
        }
        ID_UPDATE => crate::update::check_now((*p).host),
        ID_DOWNLOAD => crate::update::open_download(),
        ID_EXIT => {
            let host = (*p).host;
            DestroyWindow(host);
        }
        _ => {
            let a = &mut *p;
            let from = id
                .checked_sub(ID_FROM_FIRST)
                .and_then(|index| a.menu_codes.get(index).cloned());
            let to = id
                .checked_sub(ID_TO_FIRST)
                .and_then(|index| a.menu_codes.get(index).cloned());
            apply_pair(a, from, to);
        }
    }
}

pub(crate) unsafe fn system_is_light() -> bool {
    let key = widget::wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let value = widget::wide("SystemUsesLightTheme");
    let mut data: u32 = 1;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let status = RegGetValueW(
        HKEY_CURRENT_USER,
        key.as_ptr(),
        value.as_ptr(),
        RRF_RT_REG_DWORD,
        std::ptr::null_mut(),
        &mut data as *mut u32 as *mut c_void,
        &mut size,
    );
    if status == 0 {
        data != 0
    } else {
        true
    }
}

pub(crate) unsafe fn autostart_enabled() -> bool {
    let key = widget::wide(RUN_KEY);
    let name = widget::wide(RUN_NAME);
    let mut buffer = [0u16; 1024];
    let mut size: u32 = std::mem::size_of_val(&buffer) as u32;
    let status = RegGetValueW(
        HKEY_CURRENT_USER,
        key.as_ptr(),
        name.as_ptr(),
        RRF_RT_REG_SZ,
        std::ptr::null_mut(),
        buffer.as_mut_ptr() as *mut c_void,
        &mut size,
    );
    status == 0 && size > 2
}

pub(crate) unsafe fn set_autostart(enabled: bool) {
    let key = widget::wide(RUN_KEY);
    let name = widget::wide(RUN_NAME);
    if enabled {
        if let Ok(exe) = std::env::current_exe() {
            let command = widget::wide(&format!("\"{}\"", exe.display()));
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                command.as_ptr() as *const c_void,
                (command.len() * 2) as u32,
            );
        }
    } else {
        RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr());
    }
}

pub(crate) unsafe fn copy_text(text: &str) {
    if text.is_empty() || OpenClipboard(no_hwnd()) == 0 {
        return;
    }
    EmptyClipboard();
    let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = utf16.len() * 2;
    let handle = GlobalAlloc(GMEM_MOVEABLE, bytes);
    if !is_null(handle) {
        let target = GlobalLock(handle);
        if !target.is_null() {
            std::ptr::copy_nonoverlapping(utf16.as_ptr() as *const u8, target as *mut u8, bytes);
            GlobalUnlock(handle);
            if SetClipboardData(CF_UNICODETEXT, handle).is_null() {
                GlobalFree(handle);
            }
        }
    }
    CloseClipboard();
}

unsafe fn cleanup(p: *mut App) {
    let a = &mut *p;
    let mut data: NOTIFYICONDATAW = std::mem::zeroed();
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = a.host;
    data.uID = TRAY_UID;
    Shell_NotifyIconW(NIM_DELETE, &data);
    // Close the connection cleanly rather than letting the process end it.
    a.net.stop();

    KillTimer(a.host, TIMER_ID);
    KillTimer(a.host, TIMER_STATE);
    if !is_null(a.mem_dc) {
        DeleteDC(a.mem_dc);
        a.mem_dc = no_hdc();
    }
    if !is_null(a.mem_bmp) {
        DeleteObject(a.mem_bmp as HGDIOBJ);
        a.mem_bmp = no_hbitmap();
    }
    if !is_null(a.measure_dc) {
        DeleteDC(a.measure_dc);
        a.measure_dc = no_hdc();
    }
    if !is_null(a.font) {
        DeleteObject(a.font as HGDIOBJ);
        a.font = no_hfont();
    }
    if !is_null(a.tooltip) {
        DestroyWindow(a.tooltip);
        a.tooltip = no_hwnd();
    }
    a.tray_added = false;
}

#[cfg(test)]
mod tests {
    use super::{
        age_label, arrow_at, class_is, covers_monitor, ends_with_ignore_case,
        fullscreen_candidate, notification_state_fullscreen,
    };
    use crate::win32::{RECT, QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN};

    #[test]
    fn the_menu_says_how_long_ago_the_rate_changed() {
        assert_eq!(age_label(0), "just now");
        assert_eq!(age_label(20), "just now");
        assert_eq!(age_label(300), "5 min ago");
        assert_eq!(age_label(3 * 3600 + 120), "3 h ago");
        assert_eq!(age_label(50 * 3600), "2 days ago");
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn the_trend_arrow_is_found_with_or_without_the_stale_mark() {
        let mut rising = utf16("USD/PHP 64.31 ↗");
        rising.push(0);
        assert_eq!(arrow_at(&rising), Some((14, true)));

        let mut falling = utf16("USD/PHP 64.31 ↘");
        falling.push(0);
        assert_eq!(arrow_at(&falling), Some((14, false)));

        // The stale mark is pushed after the arrow, so it must not hide it.
        let mut stale = utf16("USD/PHP 64.31 ↘·");
        stale.push(0);
        assert_eq!(arrow_at(&stale), Some((14, false)));
    }

    #[test]
    fn a_line_without_an_arrow_draws_none() {
        let mut plain = utf16("USD/PHP 64.31");
        plain.push(0);
        assert_eq!(arrow_at(&plain), None);
        assert_eq!(arrow_at(&[0]), None);
        // A stale reading with no direction has nothing to redraw.
        let mut unmarked = utf16("—·");
        unmarked.push(0);
        assert_eq!(arrow_at(&unmarked), None);
    }

    #[test]
    fn class_names_match_regardless_of_case_and_length() {
        assert!(class_is(&utf16("Shell_TrayWnd"), "Shell_TrayWnd"));
        assert!(class_is(&utf16("shell_traywnd"), "Shell_TrayWnd"));
        assert!(!class_is(
            &utf16("Shell_TrayWnd"),
            "Shell_SecondaryTrayWnd"
        ));
        assert!(!class_is(&utf16("Shell_TrayWnd!"), "Shell_TrayWnd"));
        assert!(!class_is(&[], "Shell_TrayWnd"));
    }

    #[test]
    fn a_shell_path_is_recognised_by_its_file_name() {
        assert!(ends_with_ignore_case(
            &utf16(r"C:\Windows\explorer.exe"),
            "explorer.exe"
        ));
        assert!(ends_with_ignore_case(
            &utf16(r"C:\WINDOWS\Explorer.EXE"),
            "explorer.exe"
        ));
        // A path that only looks similar is not the shell.
        assert!(!ends_with_ignore_case(
            &utf16(r"C:\Games\explore.exe"),
            "explorer.exe"
        ));
        assert!(!ends_with_ignore_case(
            &utf16(r"C:\Windows\explorer.exe.bak"),
            "explorer.exe"
        ));
        assert!(!ends_with_ignore_case(&[], "explorer.exe"));
    }

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn a_fullscreen_window_covers_its_monitor_not_another() {
        let primary = rect(0, 0, 1920, 1200);
        let full = rect(0, 0, 1920, 1200);
        let second = rect(1920, 113, 3840, 1193);

        assert!(covers_monitor(&full, &primary));
        assert!(covers_monitor(&rect(-8, -8, 1928, 1208), &primary));
        assert!(!covers_monitor(&second, &primary));
        // A maximized window stops at the work area (0,0,1920,1140 here).
        assert!(!covers_monitor(&rect(0, 0, 1920, 1140), &primary));
    }

    #[test]
    fn hidden_cloaked_shell_and_own_windows_do_not_count() {
        assert!(fullscreen_candidate(true, false, false, false, false));
        assert!(!fullscreen_candidate(false, false, false, false, false));
        assert!(!fullscreen_candidate(true, true, false, false, false));
        assert!(!fullscreen_candidate(true, false, true, false, false));
        assert!(!fullscreen_candidate(true, false, false, true, false));
        assert!(!fullscreen_candidate(true, false, false, false, true));
    }

    #[test]
    fn the_shell_busy_states_are_the_fullscreen_states() {
        assert!(notification_state_fullscreen(QUNS_BUSY));
        assert!(notification_state_fullscreen(QUNS_RUNNING_D3D_FULL_SCREEN));
        assert!(!notification_state_fullscreen(0));
        assert!(!notification_state_fullscreen(1));
        assert!(!notification_state_fullscreen(4));
    }
}
