use std::ffi::c_void;
use std::ptr::null;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{mpsc, Arc};

use crate::win32::*;

use crate::config::Config;
use crate::token;
use crate::widget::{self, Placement};
use crate::worker::{provider_name, Msg, Shared};

const HOST_CLASS: &str = "ExchangeTrayHost";
const WIDGET_CLASS: &str = "ExchangeTrayWidget";
const MUTEX_NAME: &str = "Local\\ExchangeTray.SingleInstance";
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_NAME: &str = "ExchangeTray";
const CF_UNICODETEXT: u32 = 13;

const WM_APP_REFRESH: u32 = WM_APP + 1;
const WM_APP_TRAY: u32 = WM_APP + 2;
const WM_APP_MENU: u32 = WM_APP + 3;

const TRAY_UID: u32 = 1;
const TIMER_ID: usize = 1;
const TIMER_MS: u32 = 2000;
/// Fullscreen comes and goes in under a second, so the window state is checked
/// more often than the rate; the call is local and cheaper than a redraw.
const TIMER_STATE: usize = 2;
const TIMER_STATE_MS: u32 = 500;
/// Opening the menu is looking at the number, so a value older than this is
/// replaced right away instead of at the next tick.
const MENU_REFRESH_AFTER: u64 = 120;

const ID_REFRESH: usize = 100;
const ID_SWAP: usize = 101;
const ID_COPY: usize = 102;
const ID_CONFIG: usize = 103;
const ID_AUTOSTART: usize = 104;
const ID_ABOUT: usize = 105;
const ID_EXIT: usize = 106;
const ID_SOURCE_ECB: usize = 107;
const ID_SOURCE_WISE: usize = 108;
const ID_TOKEN: usize = 109;
const ID_TOKEN_HELP: usize = 110;
const ID_SYMBOLS: usize = 111;
/// The app's own rate feed, and where its address is typed in.
const ID_SOURCE_FEED: usize = 112;
const ID_FEED_URL: usize = 113;

const PROMPT_CLASS: &str = "ExchangeTrayPrompt";
const TOKEN_URL: &str = "https://wise.com/settings/api-tokens";
const ID_FROM_FIRST: usize = 1000;
const ID_TO_FIRST: usize = 2000;

/// The app's own icon, at the size asked for. It is a resource of the exe, so
/// the file, the tray and the dialogs all show the same picture.
unsafe fn app_icon(size: i32) -> HICON {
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
        "Exchange Tray {}\n\nSource ECB: euro foreign exchange reference rates \
(eurofxref-daily.xml), published around 16:00 CET on TARGET working days. Reference rates only; \
the ECB discourages using them for transactions. Pairs without the euro are crosses via EUR.\n\n\
Source Wise: the mid-market rate for the selected pair at the time shown in the tooltip - \
api.wise.com when a free personal token is set, otherwise Wise's public rate feed. Mid-market is \
the rate before any fee, not what a transfer would fetch. The token is kept in Windows Credential \
Manager (ExchangeTray/WiseToken), never in config.toml.\n\n\
Source Feed: your own rate feed - a small Worker you deploy, which reads the Wise rate and answers \"not changed\" while it holds. Set its address with \"Rate feed address...\"; the key in that address is a secret, so keep it to yourself.\n\n\
Config: %APPDATA%\\ExchangeTray\\config.toml\nLog: %LOCALAPPDATA%\\ExchangeTray\\exchange-tray.log",
        env!("CARGO_PKG_VERSION")
    )
}

static APP: AtomicPtr<App> = AtomicPtr::new(std::ptr::null_mut());
static PROMPT: AtomicPtr<Prompt> = AtomicPtr::new(std::ptr::null_mut());
static INSTANCE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

fn no_hwnd() -> HWND {
    unsafe { std::mem::zeroed() }
}

fn no_hinstance() -> HINSTANCE {
    unsafe { std::mem::zeroed() }
}

fn no_hmenu() -> HMENU {
    unsafe { std::mem::zeroed() }
}

fn no_hbrush() -> HBRUSH {
    unsafe { std::mem::zeroed() }
}

fn is_null(handle: *mut c_void) -> bool {
    handle.is_null()
}

#[derive(Clone, Copy, PartialEq)]
struct Geo {
    placement: Placement,
    size: (i32, i32),
    dpi: u32,
}

struct App {
    host: HWND,
    widget: HWND,
    hinst: HINSTANCE,
    cfg: Config,
    shared: Arc<Shared>,
    tx: mpsc::Sender<Msg>,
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
    /// Out of the way because the shell says a fullscreen app is up.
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

pub unsafe fn run(cfg: Config, shared: Arc<Shared>, tx: mpsc::Sender<Msg>) {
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
        tx,
    }));
    APP.store(app, Ordering::Relaxed);

    recreate_widget(app, no_hwnd());
    relayout(&mut *app);
    tray_update(&mut *app);
    SetTimer(host, TIMER_ID, TIMER_MS, null());
    SetTimer(host, TIMER_STATE, TIMER_STATE_MS, null());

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
            let _ = (*p).tx.send(Msg::Refresh);
            0
        }
        WM_APP_MENU => {
            open_menu(p);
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
                let _ = (*p).tx.send(Msg::Refresh);
            }
            0
        }
        WM_WTSSESSION_CHANGE => {
            let a = &mut *p;
            match w {
                WTS_SESSION_LOCK => a.shared.locked.store(true, Ordering::Relaxed),
                WTS_SESSION_UNLOCK => {
                    a.shared.locked.store(false, Ordering::Relaxed);
                    // The unlock is also when the user looks again, and the
                    // timer was quiet while the screen was locked.
                    let _ = a.tx.send(Msg::Refresh);
                }
                _ => {}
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

/// The trend arrow at the end of the line: where it is, and whether it points up.
/// A stale mark is pushed after it, so look past that.
fn arrow_at(text: &[u16]) -> Option<(usize, bool)> {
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

/// Width of the first `count` UTF-16 units of `text` in the DC's selected font.
unsafe fn extent(dc: HDC, text: &[u16], count: usize) -> i32 {
    if is_null(dc) || count == 0 {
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

/// Distance from a point to a line segment, which is all an antialiased stroke is.
fn distance(px: f32, py: f32, from: (f32, f32), to: (f32, f32)) -> f32 {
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

/// Redraw the trend arrow over the glyph GDI painted.
///
/// The widget font has no arrows, so U+2197 and U+2198 come from a fallback symbol
/// font: at this size that is a small, thin mark dropped on the baseline while the
/// digits are a full cap height tall, which reads as misaligned beside the number.
/// The glyph is cleared from the surface and the arrow drawn into the same advance,
/// sized and centred on the digits' own ink and at the stroke weight of the text.
unsafe fn draw_arrow(
    dc: HDC,
    pixels: &mut [u32],
    width: i32,
    height: i32,
    text: &[u16],
    at: usize,
    rising: bool,
) {
    if width <= 0 || height <= 0 || at == 0 || text.len() < at + 2 {
        return;
    }
    let left = (width - extent(dc, text, text.len() - 1)) / 2;
    let advance = (
        left + extent(dc, text, at),
        left + extent(dc, text, at + 1),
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
            if ink(pixels[(y * width + x) as usize]) != 0 {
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
                .map(|(from, to)| distance(cx, cy, *from, *to))
                .fold(f32::MAX, f32::min);
            let coverage = (half + 0.5 - nearest).clamp(0.0, 1.0);
            if coverage <= 0.0 {
                continue;
            }
            let index = (py * width + px) as usize;
            let shown = ink(pixels[index]) as f32 / 255.0;
            pixels[index] = 0x0100_0000 | ((shown.max(coverage) * 255.0).round() as u32);
        }
    }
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
        draw_arrow(a.mem_dc, pixels, width, height, &a.text, at, rising);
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

/// The token dialog draws on an opaque panel, so it gets ClearType. It is a normal
/// Win32 panel rather than taskbar text, so it keeps the plain system face.
unsafe fn make_font(dpi: u32) -> HFONT {
    make_font_with(dpi, CLEARTYPE_QUALITY, FW_NORMAL as i32, "Segoe UI")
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
unsafe fn make_widget_font(dpi: u32) -> HFONT {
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
fn tray_tip_text(line: &[u16], provider: &str) -> Vec<u16> {
    let readout = String::from_utf16_lossy(line);
    widget::wide(&format!(
        "Exchange Tray · {} · {provider}",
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
        let tip = tray_tip_text(&a.text, provider_name(&a.cfg));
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

/// Whether the foreground window covers a whole monitor. Two window calls at about
/// 1.6 us, against 117 us for the shell's answer below, so this decides whether
/// the question is worth asking at all. A maximized window stops at the work area
/// and does not count; a fullscreen one, video or game, covers the monitor.
unsafe fn foreground_fills_monitor(a: &App) -> bool {
    let foreground = GetForegroundWindow();
    if is_null(foreground) || foreground == a.host || foreground == a.widget {
        return false;
    }
    let mut window: RECT = std::mem::zeroed();
    if GetWindowRect(foreground, &mut window) == 0 {
        return false;
    }
    let monitor = MonitorFromWindow(foreground, MONITOR_DEFAULTTONEAREST);
    if is_null(monitor) {
        return false;
    }
    let mut info: MONITORINFO = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(monitor, &mut info) == 0 {
        return false;
    }
    window.left <= info.rcMonitor.left
        && window.top <= info.rcMonitor.top
        && window.right >= info.rcMonitor.right
        && window.bottom >= info.rcMonitor.bottom
}

/// Windows' answer to "is a fullscreen app on top right now", the same one it
/// uses to hold back notifications. The taskbar itself stays visible behind a
/// fullscreen window, so the widget cannot learn this from its own placement.
unsafe fn shell_fullscreen(a: &App) -> bool {
    if !foreground_fills_monitor(a) {
        return false;
    }
    // Start, Search, task view and the input flyout are full-monitor windows in the
    // shell's own processes, and the shell calls the user busy while they are open.
    // Together that reads exactly like a fullscreen app, so the readout used to hide
    // itself whenever the user opened Start or the notification area. Nothing that
    // runs in one of those processes is the game or video this is meant to dodge.
    if is_shell_process(GetForegroundWindow()) {
        return false;
    }
    let mut state: u32 = 0;
    if SHQueryUserNotificationState(&mut state) != 0 {
        return false;
    }
    state == QUNS_BUSY || state == QUNS_RUNNING_D3D_FULL_SCREEN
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
    let full = shell_fullscreen(a);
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

struct Prompt {
    label: HWND,
    edit: HWND,
    save: HWND,
    cancel: HWND,
    font: HFONT,
    /// The dark fill, or null when the dialog is light.
    brush: HBRUSH,
    dpi: u32,
    text: Vec<u16>,
    answer: Option<String>,
}

/// Design pixels to device pixels, rounded: every box in the dialog is written in
/// the 96 dpi numbers it was drawn with and scaled from there.
fn scaled(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

unsafe fn place(control: HWND, x: i32, y: i32, width: i32, height: i32) {
    SetWindowPos(
        control,
        no_hwnd(),
        x,
        y,
        width,
        height,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
}

/// Lay the dialog out for its own DPI. The label's height is what its own font needs
/// at the dialog's own width, measured before anything is drawn, and the window then
/// grows to the client area the controls ask for: text cannot be cut off at a scale
/// the fixed 480x264 box was never sized for.
unsafe fn layout_prompt(hwnd: HWND, state: &Prompt) {
    let dpi = state.dpi;
    let margin = scaled(16, dpi);
    let gap = scaled(8, dpi);
    let width = scaled(472, dpi);
    let text_width = width - margin * 2;

    let mut text_rect = RECT {
        left: 0,
        top: 0,
        right: text_width,
        bottom: 0,
    };
    let dc = GetDC(hwnd);
    if !is_null(dc) {
        let previous = SelectObject(dc, state.font as HGDIOBJ);
        DrawTextW(
            dc,
            state.text.as_ptr(),
            -1,
            &mut text_rect,
            DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
        );
        SelectObject(dc, previous);
        ReleaseDC(hwnd, dc);
    }
    let text_height = (text_rect.bottom - text_rect.top).max(scaled(16, dpi));

    let label_y = scaled(12, dpi);
    let edit_y = label_y + text_height + gap;
    let edit_height = scaled(26, dpi);
    let button_y = if is_null(state.edit) {
        label_y + text_height + scaled(16, dpi)
    } else {
        edit_y + edit_height + scaled(16, dpi)
    };
    let button_width = scaled(80, dpi);
    let button_height = scaled(28, dpi);

    place(state.label, margin, label_y, text_width, text_height);
    if !is_null(state.edit) {
        place(state.edit, margin, edit_y, text_width, edit_height);
    }
    let cancel_x = width - margin - button_width;
    if is_null(state.cancel) {
        place(state.save, cancel_x, button_y, button_width, button_height);
    } else {
        place(state.cancel, cancel_x, button_y, button_width, button_height);
        place(
            state.save,
            cancel_x - gap - button_width,
            button_y,
            button_width,
            button_height,
        );
    }

    // The caption and border belong to the window, not the client area: ask this
    // window how much it adds at this scale rather than guessing a frame size.
    let mut client: RECT = std::mem::zeroed();
    let mut window: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut client);
    GetWindowRect(hwnd, &mut window);
    let frame_w = (window.right - window.left) - (client.right - client.left);
    let frame_h = (window.bottom - window.top) - (client.bottom - client.top);
    let client_height = button_y + button_height + margin;
    SetWindowPos(
        hwnd,
        no_hwnd(),
        0,
        0,
        width + frame_w,
        client_height + frame_h,
        SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
    );
}

unsafe extern "system" fn prompt_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = w & 0xffff;
            if id == IDOK {
                let state = PROMPT.load(Ordering::Relaxed);
                if !state.is_null() && !is_null((*state).edit) {
                    let mut buffer = vec![0u16; 2048];
                    let length = SendMessageW(
                        (*state).edit,
                        WM_GETTEXT,
                        buffer.len(),
                        buffer.as_mut_ptr() as isize,
                    ) as usize;
                    buffer.truncate(length.min(buffer.len()));
                    (*state).answer = Some(String::from_utf16_lossy(&buffer).trim().to_string());
                }
                DestroyWindow(hwnd);
            } else if id == IDCANCEL {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_ERASEBKGND => {
            let state = PROMPT.load(Ordering::Relaxed);
            if state.is_null() || is_null((*state).brush) {
                return DefWindowProcW(hwnd, msg, w, l);
            }
            let mut rect: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rect);
            FillRect(w as HDC, &rect, (*state).brush);
            1
        }
        // The label and the field ask their parent for their colours; without
        // these they stay black on the dark fill.
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => {
            let state = PROMPT.load(Ordering::Relaxed);
            if state.is_null() || is_null((*state).brush) {
                return DefWindowProcW(hwnd, msg, w, l);
            }
            let dc = w as HDC;
            SetTextColor(dc, rgb(240, 240, 240));
            SetBkColor(dc, rgb(44, 44, 44));
            (*state).brush as LRESULT
        }
        WM_DPICHANGED => {
            // Dragged onto a monitor at another scale: rebuild the font and the boxes
            // for it instead of keeping the sizes measured at the old DPI.
            let dpi = (w & 0xffff) as u32;
            let state = PROMPT.load(Ordering::Relaxed);
            if !state.is_null() && dpi != 0 && dpi != (*state).dpi {
                (*state).dpi = dpi;
                let previous = (*state).font;
                (*state).font = make_font(dpi);
                for control in [
                    (*state).label,
                    (*state).edit,
                    (*state).save,
                    (*state).cancel,
                ] {
                    SendMessageW(control, WM_SETFONT, (*state).font as usize, 1);
                }
                if !is_null(previous) {
                    DeleteObject(previous as HGDIOBJ);
                }
                layout_prompt(hwnd, &*state);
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

/// What the token dialog says.
const TOKEN_PROMPT: &str = "Paste your Wise personal API token (a long JWT) below.\n\n\
     Get one free at wise.com -> Settings -> API tokens (2-step verification required).\n\
     It is stored in Windows Credential Manager, not in config.toml;\n\
     leave the box empty and press Save to remove it.";

/// What the feed address dialog says.
const FEED_PROMPT: &str = concat!(
    "Paste the full address of your rate feed, with the key in it.\n\n",
    "It looks like\n",
    "https://exchange-tray-feed.your-name.workers.dev/v1/YOUR_KEY/rate\n",
    "and it starts with the address the Cloudflare dashboard showed you.\n\n",
    "Leave the box empty to keep the address that is already set.",
);

/// A small window with a title, some text and one button, and a field when
/// `field` is set. Returns the trimmed text (empty means "remove the token") or
/// None when cancelled.
unsafe fn prompt(p: *mut App, title: &str, text: &str, field: bool) -> Option<String> {
    let class = widget::wide(PROMPT_CLASS);
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = Some(prompt_proc);
    wc.hInstance = (*p).hinst;
    wc.hbrBackground = COLOR_BTNFACE_BRUSH;
    wc.lpszClassName = class.as_ptr();
    RegisterClassW(&wc);

    let title = widget::wide(title);
    // Placeholder size, hidden: layout_prompt measures the label and sets the real one.
    let hwnd = CreateWindowExW(
        0,
        class.as_ptr(),
        title.as_ptr(),
        WS_POPUP | WS_CAPTION | WS_SYSMENU,
        0,
        0,
        480,
        264,
        (*p).host,
        no_hmenu(),
        (*p).hinst,
        null(),
    );
    if is_null(hwnd) {
        return None;
    }

    // The window carries the app's own icon, as the installer shows it.
    let big = app_icon(GetSystemMetrics(SM_CXICON));
    let small = app_icon(GetSystemMetrics(SM_CXSMICON));
    if !is_null(big) {
        SendMessageW(hwnd, WM_SETICON, ICON_BIG, big as isize);
    }
    if !is_null(small) {
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL, small as isize);
    }

    // Everything is sized from the dialog's own DPI and font, so 100 %, 125 %, 150 %
    // and any other scale get boxes measured for the text they hold.
    let dpi = match GetDpiForWindow(hwnd) {
        0 => 96,
        found => found,
    };
    let font = make_font(dpi);

    // A dark dialog paints its own fill and text; the system colours stay light.
    let dark = !system_is_light();
    let brush = if dark {
        CreateSolidBrush(rgb(44, 44, 44))
    } else {
        no_hbrush()
    };

    let label = widget::wide(text);
    let static_class = widget::wide("STATIC");
    let edit_class = widget::wide("EDIT");
    let button_class = widget::wide("BUTTON");

    let label_box = CreateWindowExW(
        0,
        static_class.as_ptr(),
        label.as_ptr(),
        WS_CHILD | WS_VISIBLE,
        0,
        0,
        0,
        0,
        hwnd,
        no_hmenu(),
        (*p).hinst,
        null(),
    );
    let edit = if field {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            edit_class.as_ptr(),
            null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
            0,
            0,
            0,
            0,
            hwnd,
            no_hmenu(),
            (*p).hinst,
            null(),
        )
    } else {
        no_hwnd()
    };
    let save = widget::wide(if field { "Save" } else { "OK" });
    let save_box = CreateWindowExW(
        0,
        button_class.as_ptr(),
        save.as_ptr(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON,
        0,
        0,
        0,
        0,
        hwnd,
        IDOK as HMENU,
        (*p).hinst,
        null(),
    );
    let cancel = widget::wide("Cancel");
    let cancel_box = if field {
        CreateWindowExW(
            0,
            button_class.as_ptr(),
            cancel.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            0,
            0,
            0,
            0,
            hwnd,
            IDCANCEL as HMENU,
            (*p).hinst,
            null(),
        )
    } else {
        no_hwnd()
    };

    // The controls draw in the font their boxes were measured with; a system default
    // would stay at 96 dpi beside DPI-scaled text.
    for control in [label_box, edit, save_box, cancel_box] {
        if !is_null(control) {
            SendMessageW(control, WM_SETFONT, font as usize, 1);
        }
    }

    let state = Box::new(Prompt {
        label: label_box,
        edit,
        save: save_box,
        cancel: cancel_box,
        font,
        brush,
        dpi,
        text: label,
        answer: None,
    });
    layout_prompt(hwnd, &state);

    // Centred once its size is known: the height follows the wrapped label.
    let mut window: RECT = std::mem::zeroed();
    if GetWindowRect(hwnd, &mut window) != 0 {
        let x = (GetSystemMetrics(SM_CXSCREEN) - (window.right - window.left)).max(0) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - (window.bottom - window.top)).max(0) / 2;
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

    PROMPT.store(Box::into_raw(state), Ordering::Relaxed);
    if !is_null(brush) {
        darken_window(hwnd);
        dark_caption(hwnd);
    }

    ShowWindow(hwnd, SW_SHOWNORMAL);
    SetForegroundWindow(hwnd);
    if !is_null(edit) {
        SetFocus(edit);
    }

    let mut msg: MSG = std::mem::zeroed();
    while IsWindow(hwnd) != 0 && GetMessageW(&mut msg, no_hwnd(), 0, 0) > 0 {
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
        if !is_null(font) {
            DeleteObject(font as HGDIOBJ);
        }
        if !is_null(brush) {
            DeleteObject(brush as HGDIOBJ);
        }
        None
    } else {
        let state = Box::from_raw(raw);
        // The font may have been replaced by a WM_DPICHANGED, so free what is held now.
        if !is_null(state.font) {
            DeleteObject(state.font as HGDIOBJ);
        }
        if !is_null(state.brush) {
            DeleteObject(state.brush as HGDIOBJ);
        }
        state.answer.clone()
    }
}

unsafe fn ask_for_token(p: *mut App) -> Option<String> {
    prompt(p, "Wise API token", TOKEN_PROMPT, true)
}

/// A window with a title, some text and one button, in the app's own theme.
unsafe fn notice(p: *mut App, title: &str, text: &str) {
    let _ = prompt(p, title, text, false);
}

unsafe fn on_tray(p: *mut App, event: u32) {
    // Either button on the tray icon opens the menu; "Refresh now" lives there.
    if event == WM_LBUTTONUP || event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
        open_menu(p);
    }
}

/// One From or To menu: the pair and the majors at the top, the rest of the
/// list one level down, so neither a long Wise list nor a file edit is needed
/// to change the pair.
unsafe fn code_menu(codes: &[String], head: usize, current: &str, first_id: usize) -> HMENU {
    let menu = CreatePopupMenu();
    if is_null(menu) {
        return menu;
    }
    for (index, code) in codes.iter().take(head).enumerate() {
        add_code(menu, code, index, current, first_id);
    }
    if head < codes.len() {
        let more = CreatePopupMenu();
        if !is_null(more) {
            for (index, code) in codes.iter().enumerate().skip(head) {
                add_code(more, code, index, current, first_id);
            }
            let label = widget::wide("More currencies");
            AppendMenuW(menu, MF_POPUP, more as usize, label.as_ptr());
        }
    }
    menu
}

/// One currency row. The id follows the position in the whole list, so the
/// second menu needs no table of its own.
unsafe fn add_code(parent: HMENU, code: &str, index: usize, current: &str, first_id: usize) {
    let label = widget::wide(code);
    let flags = if current == code {
        MF_STRING | MF_CHECKED
    } else {
        MF_STRING
    };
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

/// Give a window's title bar the dark caption.
///
/// dwmapi is not in the GNU import libraries this project links against, so the
/// one call needed is looked up in the DLL.
unsafe fn dark_caption(hwnd: HWND) {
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

/// Put a window and its controls in Windows' dark theme.
///
/// There is no documented call for this either: the theme engine reads a
/// per-window flag, set by an entry point exported by ordinal, and the class is
/// then asked for its dark variant. Controls keep a theme of their own, so each
/// one is done in turn.
unsafe fn darken_window(hwnd: HWND) {
    let lib = uxtheme();
    if lib.is_null() {
        return;
    }
    let allow: FARPROC = GetProcAddress(lib, 133usize as PCSTR);
    let theme: FARPROC = GetProcAddress(lib, b"SetWindowTheme\0".as_ptr());
    if allow.is_null() || theme.is_null() {
        return;
    }
    darken_tree(hwnd, allow, theme);
}

unsafe fn darken_tree(hwnd: HWND, allow: FARPROC, theme: FARPROC) {
    let flag: unsafe extern "system" fn(HWND, BOOL) -> BOOL = std::mem::transmute(allow);
    flag(hwnd, 1);
    let dark = widget::wide("DarkMode_Explorer");
    let set: unsafe extern "system" fn(HWND, PCWSTR, PCWSTR) -> i32 = std::mem::transmute(theme);
    set(hwnd, dark.as_ptr(), null());
    let mut child = GetWindow(hwnd, GW_CHILD);
    while !child.is_null() {
        darken_tree(child, allow, theme);
        child = GetWindow(child, GW_HWNDNEXT);
    }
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

/// "Refresh now", with how old the number is, so a slow timer is honest.
fn refresh_label(age: u64) -> String {
    if age == 0 {
        return "Refresh now".to_string();
    }
    let text = if age < 60 {
        "just now".to_string()
    } else if age < 3600 {
        format!("{} min ago", age / 60)
    } else if age < 86_400 {
        format!("{} h ago", age / 3600)
    } else {
        format!("{} days ago", age / 86_400)
    };
    format!("Refresh now ({text})")
}

unsafe fn open_menu(p: *mut App) {
    let cfg = (*p).cfg.clone();
    let host = (*p).host;
    // The menu is where the user reads the number, so a stale value is replaced
    // now rather than at the next tick. With the app's own feed the count comes
    // from the feed's last answer: a flat rate answers "not changed" all day,
    // and that is not an old number.
    let age = if cfg.source == "feed" {
        (*p).shared.answer_age_secs()
    } else {
        (*p).shared.age_secs()
    };
    if age > MENU_REFRESH_AFTER {
        let _ = (*p).tx.send(Msg::Refresh);
    }
    let menu = CreatePopupMenu();
    if is_null(menu) {
        return;
    }

    let refresh = widget::wide(&refresh_label(age));
    AppendMenuW(menu, MF_STRING, ID_REFRESH, refresh.as_ptr());
    let swap = widget::wide(&format!("Swap to {}/{}", cfg.to, cfg.from));
    AppendMenuW(menu, MF_STRING, ID_SWAP, swap.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());

    // The pair in use and the majors first, then the rest one level down, so
    // neither a long Wise list nor a file edit is needed to change the pair.
    let (codes, head) = (*p).shared.codes();
    (*p).menu_codes = codes.clone();

    let froms = code_menu(&codes, head, &cfg.from, ID_FROM_FIRST);
    let from_label = widget::wide(&format!("From: {}", cfg.from));
    AppendMenuW(menu, MF_POPUP, froms as usize, from_label.as_ptr());

    let tos = code_menu(&codes, head, &cfg.to, ID_TO_FIRST);
    let to_label = widget::wide(&format!("To: {}", cfg.to));
    AppendMenuW(menu, MF_POPUP, tos as usize, to_label.as_ptr());

    let sources = CreatePopupMenu();
    let ecb_flags = if cfg.source == "ecb" {
        MF_STRING | MF_CHECKED
    } else {
        MF_STRING
    };
    let ecb = widget::wide("ECB reference rates (daily)");
    AppendMenuW(sources, ecb_flags, ID_SOURCE_ECB, ecb.as_ptr());
    let wise_flags = if cfg.source == "wise" {
        MF_STRING | MF_CHECKED
    } else {
        MF_STRING
    };
    let wise = widget::wide("Wise mid-market rate (recommended)");
    AppendMenuW(sources, wise_flags, ID_SOURCE_WISE, wise.as_ptr());
    AppendMenuW(sources, MF_SEPARATOR, 0, null());
    let feed_flags = if cfg.source == "feed" {
        MF_STRING | MF_CHECKED
    } else {
        MF_STRING
    };
    let feed = widget::wide("Rate feed (your own Worker)");
    AppendMenuW(sources, feed_flags, ID_SOURCE_FEED, feed.as_ptr());
    let feed_url = widget::wide("Rate feed address...");
    AppendMenuW(sources, MF_STRING, ID_FEED_URL, feed_url.as_ptr());
    let provider = provider_name(&cfg);
    let source_label = widget::wide(&format!("Source: {provider}"));
    AppendMenuW(menu, MF_POPUP, sources as usize, source_label.as_ptr());

    // A token Wise has turned down is called out where the token is managed,
    // not only in the tooltip.
    let token_label = widget::wide(if (*p).shared.token_rejected() {
        "Wise token... (rejected)"
    } else if token::current().is_some() {
        "Wise token... (set)"
    } else {
        "Wise token... (not set)"
    });
    AppendMenuW(menu, MF_STRING, ID_TOKEN, token_label.as_ptr());
    let help_label = widget::wide("How to get a Wise token...");
    AppendMenuW(menu, MF_STRING, ID_TOKEN_HELP, help_label.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());

    let signs = widget::wide("Show currency signs");
    let signs_flags = if cfg.symbols {
        MF_STRING | MF_CHECKED
    } else {
        MF_STRING
    };
    AppendMenuW(menu, signs_flags, ID_SYMBOLS, signs.as_ptr());

    let copy = widget::wide(&format!("Copy {}/{}", cfg.from, cfg.to));
    AppendMenuW(menu, MF_STRING, ID_COPY, copy.as_ptr());
    let config = widget::wide("Open config.toml");
    AppendMenuW(menu, MF_STRING, ID_CONFIG, config.as_ptr());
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
unsafe fn settings_changed(a: &mut App) {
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
        // Wise only returns the pair that was asked for, so fetch it now.
        let _ = a.tx.send(Msg::Refresh);
        settings_changed(a);
    }
}

unsafe fn on_command(p: *mut App, id: usize) {
    match id {
        ID_REFRESH => {
            let _ = (*p).tx.send(Msg::Refresh);
        }
        ID_SWAP => {
            let a = &mut *p;
            a.cfg.swap();
            settings_changed(a);
        }
        ID_SYMBOLS => {
            let a = &mut *p;
            a.cfg.symbols = !a.cfg.symbols;
            // A sign is not the width of a code, so measure the line again.
            settings_changed(a);
        }
        ID_COPY => {
            let text = {
                let a = &mut *p;
                a.shared.describe(&a.cfg).tooltip
            };
            copy_text(&text);
        }
        ID_CONFIG => {
            let operation = widget::wide("open");
            let file = widget::wide(&Config::path().display().to_string());
            ShellExecuteW(
                no_hwnd(),
                operation.as_ptr(),
                file.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            );
        }
        ID_FEED_URL => {
            let Some(url) = prompt(p, "Rate feed address", FEED_PROMPT, true) else {
                return;
            };
            if url.is_empty() {
                return;
            }
            let a = &mut *p;
            a.cfg.feed_url = url;
            // The address only means something to the feed source, and the
            // menu shows which source is now in use.
            a.cfg.source = "feed".to_string();
            a.shared.forget_previous();
            let _ = a.tx.send(Msg::Refresh);
            settings_changed(a);
        }
        ID_SOURCE_ECB | ID_SOURCE_WISE | ID_SOURCE_FEED => {
            let a = &mut *p;
            let wanted = if id == ID_SOURCE_WISE {
                "wise"
            } else if id == ID_SOURCE_FEED {
                "feed"
            } else {
                "ecb"
            };
            if a.cfg.source != wanted {
                a.cfg.source = wanted.to_string();
                a.shared.forget_previous();
                let _ = a.tx.send(Msg::Refresh);
                settings_changed(a);
            }
        }
        ID_TOKEN => {
            let Some(token) = ask_for_token(p) else {
                return;
            };
            let a = &mut *p;
            if !token::save(&token) {
                notice(
                    p,
                    "Wise API token",
                    "Windows Credential Manager refused to store the token.",
                );
                return;
            }
            // A token only means anything to the Wise source, and the menu says
            // what happened, so nothing else needs confirming.
            a.cfg.source = "wise".to_string();
            a.shared.forget_previous();
            let _ = a.tx.send(Msg::Refresh);
            settings_changed(a);
        }
        ID_TOKEN_HELP => {
            let operation = widget::wide("open");
            let url = widget::wide(TOKEN_URL);
            ShellExecuteW(
                no_hwnd(),
                operation.as_ptr(),
                url.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            );
        }
        ID_AUTOSTART => set_autostart(!autostart_enabled()),
        ID_ABOUT => {
            notice(p, "About Exchange Tray", &about_text());
        }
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

unsafe fn system_is_light() -> bool {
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

unsafe fn autostart_enabled() -> bool {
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

unsafe fn set_autostart(enabled: bool) {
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

unsafe fn copy_text(text: &str) {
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
    use super::{arrow_at, class_is, ends_with_ignore_case, refresh_label};

    #[test]
    fn the_refresh_row_says_how_old_the_number_is() {
        assert_eq!(refresh_label(0), "Refresh now");
        assert_eq!(refresh_label(20), "Refresh now (just now)");
        assert_eq!(refresh_label(300), "Refresh now (5 min ago)");
        assert_eq!(refresh_label(3 * 3600 + 120), "Refresh now (3 h ago)");
        assert_eq!(refresh_label(50 * 3600), "Refresh now (2 days ago)");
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
}
