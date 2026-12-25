//! The slice of Win32 this app needs, declared by hand.
//!
//! Rust's `x86_64-pc-windows-gnu` toolchain ships import libraries for the
//! system DLLs but no `dlltool`, which the `windows-sys` gnu path requires.
//! Declaring the handful of calls used here keeps the build self-contained.

// FFI names deliberately mirror the Win32 ABI so signatures can be checked
// against the SDK documentation line by line.
#![allow(non_snake_case)]
#![allow(clippy::upper_case_acronyms)]

use std::ffi::c_void;

pub type BOOL = i32;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;
pub type COLORREF = u32;
pub type ATOM = u16;
pub type PCWSTR = *const u16;

pub type HWND = *mut c_void;
pub type HINSTANCE = *mut c_void;
pub type HICON = *mut c_void;
pub type HCURSOR = *mut c_void;
pub type HFONT = *mut c_void;
pub type HBRUSH = *mut c_void;
pub type HBITMAP = *mut c_void;
pub type HDC = *mut c_void;
pub type HMENU = *mut c_void;
pub type HGDIOBJ = *mut c_void;
pub type HRGN = *mut c_void;
pub type HPEN = *mut c_void;
pub type HKEY = *mut c_void;
pub type HGLOBAL = *mut c_void;
pub type HANDLE = *mut c_void;
pub type FARPROC = *mut c_void;
pub type PCSTR = *const u8;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

pub type HMONITOR = *mut c_void;

#[repr(C)]
pub struct MONITORINFO {
    pub cbSize: u32,
    pub rcMonitor: RECT,
    pub rcWork: RECT,
    pub dwFlags: u32,
}

#[repr(C)]
pub struct WINDOWPOS {
    pub hwnd: HWND,
    pub hwndInsertAfter: HWND,
    pub x: i32,
    pub y: i32,
    pub cx: i32,
    pub cy: i32,
    pub flags: u32,
}

#[repr(C)]
pub struct SCROLLINFO {
    pub cbSize: u32,
    pub fMask: u32,
    pub nMin: i32,
    pub nMax: i32,
    pub nPage: u32,
    pub nPos: i32,
    pub nTrackPos: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SIZE {
    pub cx: i32,
    pub cy: i32,
}

#[repr(C)]
pub struct BITMAPINFOHEADER {
    pub biSize: u32,
    pub biWidth: i32,
    pub biHeight: i32,
    pub biPlanes: u16,
    pub biBitCount: u16,
    pub biCompression: u32,
    pub biSizeImage: u32,
    pub biXPelsPerMeter: i32,
    pub biYPelsPerMeter: i32,
    pub biClrUsed: u32,
    pub biClrImportant: u32,
}

#[repr(C)]
pub struct BITMAPINFO {
    pub bmiHeader: BITMAPINFOHEADER,
    pub bmiColors: [u32; 3],
}

/// How `UpdateLayeredWindow` combines a 32-bit source with what is underneath.
#[repr(C)]
pub struct BLENDFUNCTION {
    pub BlendOp: u8,
    pub BlendFlags: u8,
    pub SourceConstantAlpha: u8,
    pub AlphaFormat: u8,
}

#[repr(C)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: u32,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub time: u32,
    pub pt: POINT,
}

pub type WNDPROC = Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>;
pub type WNDENUMPROC = Option<unsafe extern "system" fn(HWND, LPARAM) -> BOOL>;

#[repr(C)]
pub struct WNDCLASSW {
    pub style: u32,
    pub lpfnWndProc: WNDPROC,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: HICON,
    pub hCursor: HCURSOR,
    pub hbrBackground: HBRUSH,
    pub lpszMenuName: PCWSTR,
    pub lpszClassName: PCWSTR,
}

#[repr(C)]
pub struct DRAWITEMSTRUCT {
    pub CtlType: u32,
    pub CtlID: u32,
    pub itemID: u32,
    pub itemAction: u32,
    pub itemState: u32,
    pub hwndItem: HWND,
    pub hDC: HDC,
    pub rcItem: RECT,
    pub itemData: usize,
}

#[repr(C)]
pub struct TRACKMOUSEEVENT {
    pub cbSize: u32,
    pub dwFlags: u32,
    pub hwndTrack: HWND,
    pub dwHoverTime: u32,
}

#[repr(C)]
pub struct PAINTSTRUCT {
    pub hdc: HDC,
    pub fErase: BOOL,
    pub rcPaint: RECT,
    pub fRestore: BOOL,
    pub fIncUpdate: BOOL,
    pub rgbReserved: [u8; 32],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GUID {
    pub data: [u8; 16],
}

#[repr(C)]
pub struct NOTIFYICONDATAW {
    pub cbSize: u32,
    pub hWnd: HWND,
    pub uID: u32,
    pub uFlags: u32,
    pub uCallbackMessage: u32,
    pub hIcon: HICON,
    pub szTip: [u16; 128],
    pub dwState: u32,
    pub dwStateMask: u32,
    pub szInfo: [u16; 256],
    pub uVersion: u32,
    pub szInfoTitle: [u16; 64],
    pub dwInfoFlags: u32,
    pub guidItem: GUID,
    pub hBalloonIcon: HICON,
}

#[repr(C)]
pub struct TOOLINFOW {
    pub cbSize: u32,
    pub uFlags: u32,
    pub hwnd: HWND,
    pub uId: usize,
    pub rect: RECT,
    pub hinst: HINSTANCE,
    pub lpszText: *mut u16,
    pub lParam: LPARAM,
    pub lpReserved: *mut c_void,
}

/// `GetLocaleInfoEx` selector for the ISO 4217 code of a locale (e.g. "PHP").
pub const LOCALE_SINTLSYMBOL: u32 = 0x0000_0015;
pub const LOCALE_NAME_MAX_LENGTH: usize = 85;

/// `SHQueryUserNotificationState`: a fullscreen application is running.
pub const QUNS_BUSY: u32 = 2;
/// `SHQueryUserNotificationState`: a D3D fullscreen application is running.
pub const QUNS_RUNNING_D3D_FULL_SCREEN: u32 = 3;

pub const WM_NULL: u32 = 0x0000;
pub const WM_DESTROY: u32 = 0x0002;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_WINDOWPOSCHANGING: u32 = 0x0046;
pub const WM_SETTINGCHANGE: u32 = 0x001A;
pub const WM_CONTEXTMENU: u32 = 0x007B;
pub const WM_DISPLAYCHANGE: u32 = 0x007E;
pub const WM_ACTIVATE: u32 = 0x0006;
pub const WM_DRAWITEM: u32 = 0x002B;
pub const WM_NCDESTROY: u32 = 0x0082;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_SETFOCUS: u32 = 0x0007;
pub const WM_KILLFOCUS: u32 = 0x0008;
pub const WM_COMMAND: u32 = 0x0111;
pub const WA_INACTIVE: u32 = 0;
pub const WM_NCLBUTTONDOWN: u32 = 0x00A1;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONDBLCLK: u32 = 0x0203;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_MOUSEWHEEL: u32 = 0x020A;
pub const WM_VSCROLL: u32 = 0x0115;
pub const SB_LINEUP: u32 = 0;
pub const SB_LINEDOWN: u32 = 1;
pub const SB_PAGEUP: u32 = 2;
pub const SB_PAGEDOWN: u32 = 3;
pub const SB_THUMBPOSITION: u32 = 4;
pub const SB_THUMBTRACK: u32 = 5;
pub const SB_TOP: u32 = 6;
pub const SB_BOTTOM: u32 = 7;
pub const SB_VERT: i32 = 1;
pub const SIF_RANGE: u32 = 0x0001;
pub const SIF_PAGE: u32 = 0x0002;
pub const SIF_POS: u32 = 0x0004;
pub const WM_MOUSELEAVE: u32 = 0x02A3;
/// Track the pointer leaving a window, for `TrackMouseEvent`.
pub const TME_LEAVE: u32 = 2;
pub const VK_TAB: u32 = 0x09;
pub const VK_RETURN: u32 = 0x0D;
pub const VK_ESCAPE: u32 = 0x1B;
pub const VK_PRIOR: u32 = 0x21;
pub const VK_NEXT: u32 = 0x22;
pub const VK_LEFT: u32 = 0x25;
pub const VK_UP: u32 = 0x26;
pub const VK_RIGHT: u32 = 0x27;
pub const VK_DOWN: u32 = 0x28;
pub const EN_CHANGE: u32 = 0x0300;
pub const LBN_SELCHANGE: u32 = 1;
pub const LBN_DBLCLK: u32 = 2;
pub const LB_ADDSTRING: u32 = 0x0180;
pub const LB_RESETCONTENT: u32 = 0x0184;
pub const LB_SETCURSEL: u32 = 0x0186;
pub const LB_GETCURSEL: u32 = 0x0188;
pub const LB_GETTOPINDEX: u32 = 0x018E;
pub const LB_SETTOPINDEX: u32 = 0x0197;
pub const LB_GETITEMDATA: u32 = 0x0199;
pub const LB_SETITEMDATA: u32 = 0x019A;
pub const LB_SETITEMHEIGHT: u32 = 0x01A0;
pub const LB_ITEMFROMPOINT: u32 = 0x01A9;
pub const ODS_SELECTED: u32 = 0x0001;
pub const ODS_DISABLED: u32 = 0x0004;
pub const WM_SETREDRAW: u32 = 0x000B;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_POWERBROADCAST: u32 = 0x0218;
/// A lock, unlock or other session change, from `WTSRegisterSessionNotification`.
pub const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
pub const PBT_APMRESUMEAUTOMATIC: u32 = 0x0012;
pub const PBT_APMRESUMESUSPEND: u32 = 0x0007;
pub const WTS_SESSION_UNLOCK: usize = 0x8;
pub const NOTIFY_FOR_THIS_SESSION: u32 = 0;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_RBUTTONUP: u32 = 0x0205;
pub const WM_DPICHANGED: u32 = 0x02E0;
pub const WM_THEMECHANGED: u32 = 0x031A;
pub const WM_APP: u32 = 0x8000;
pub const WM_USER: u32 = 0x0400;
pub const WM_CTLCOLOREDIT: u32 = 0x0133;
pub const WM_CTLCOLORSTATIC: u32 = 0x0138;

/// `DwmSetWindowAttribute`: the dark caption of a window.
pub const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
/// `DwmSetWindowAttribute`: the rounded corners of a window on Windows 11.
pub const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
/// `DwmGetWindowAttribute`: the window is cloaked by DWM, e.g. another virtual
/// desktop or a suspended UWP view.
pub const DWMWA_CLOAKED: u32 = 14;
pub const GW_CHILD: u32 = 5;
pub const GWL_STYLE: i32 = -16;
pub const GWL_EXSTYLE: i32 = -20;
pub const GWLP_WNDPROC: i32 = -4;
pub const GWLP_USERDATA: i32 = -21;
pub const WM_SETICON: u32 = 0x0080;
pub const IMAGE_ICON: u32 = 1;
pub const LR_DEFAULTCOLOR: u32 = 0;
pub const ICON_SMALL: usize = 0;
pub const ICON_BIG: usize = 1;
pub const SM_CXICON: i32 = 11;
pub const SM_CXSMICON: i32 = 49;
pub const GW_HWNDNEXT: u32 = 2;

pub const WS_POPUP: u32 = 0x8000_0000;
pub const WS_EX_TOPMOST: u32 = 0x0000_0008;
pub const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
pub const WS_EX_APPWINDOW: u32 = 0x0004_0000;
pub const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
pub const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
pub const CS_VREDRAW: u32 = 0x0001;
pub const CS_HREDRAW: u32 = 0x0002;
pub const SW_HIDE: i32 = 0;
pub const SW_SHOWNORMAL: i32 = 1;
pub const SW_SHOW: i32 = 5;
pub const SW_SHOWNOACTIVATE: i32 = 4;

pub const WS_CHILD: u32 = 0x4000_0000;
pub const WS_VISIBLE: u32 = 0x1000_0000;
pub const WS_TABSTOP: u32 = 0x0001_0000;
pub const WS_CAPTION: u32 = 0x00C0_0000;
pub const WS_SYSMENU: u32 = 0x0008_0000;
pub const WS_CLIPCHILDREN: u32 = 0x0200_0000;
pub const WS_VSCROLL: u32 = 0x0020_0000;
/// List box styles: each row is drawn by the window, and the box scrolls.
pub const LBS_NOTIFY: u32 = 0x0001;
pub const LBS_OWNERDRAWFIXED: u32 = 0x0010;
pub const LBS_HASSTRINGS: u32 = 0x0040;
pub const LBS_NOINTEGRALHEIGHT: u32 = 0x0100;
pub const WS_EX_LAYERED: u32 = 0x0008_0000;
pub const ES_AUTOHSCROLL: u32 = 0x0080;
pub const ES_MULTILINE: u32 = 0x0004;
pub const ES_READONLY: u32 = 0x0800;
pub const ES_NOHIDESEL: u32 = 0x0100;
/// The window draws the whole button in `WM_DRAWITEM`.
pub const BS_OWNERDRAW: u32 = 0x0000_000B;
pub const SS_CENTER: u32 = 0x0000_0001;
pub const SS_NOPREFIX: u32 = 0x0000_0080;
pub const SS_CENTERIMAGE: u32 = 0x0000_0200;
pub const WM_GETTEXT: u32 = 0x000D;
pub const WM_SETTEXT: u32 = 0x000C;
pub const WM_SETFONT: u32 = 0x0030;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_CTLCOLORLISTBOX: u32 = 0x0134;
/// `EM_SETMARGINS`: the left and right padding inside a single-line edit.
pub const EM_SETMARGINS: u32 = 0x00D3;
pub const EM_GETLINECOUNT: u32 = 0x00BA;
pub const EC_LEFTMARGIN: usize = 0x0001;
pub const EC_RIGHTMARGIN: usize = 0x0002;
pub const BN_CLICKED: u32 = 0;
pub const IDOK: usize = 1;
pub const IDCANCEL: usize = 2;
pub const MONITOR_DEFAULTTONEAREST: u32 = 2;
pub const MONITOR_DEFAULTTONULL: u32 = 0;
pub const GA_ROOT: u32 = 2;
pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

pub const SWP_NOZORDER: u32 = 0x0004;
pub const SWP_NOSIZE: u32 = 0x0001;
pub const SWP_NOMOVE: u32 = 0x0002;
pub const SWP_NOACTIVATE: u32 = 0x0010;
pub const SWP_SHOWWINDOW: u32 = 0x0040;

pub const NIM_ADD: u32 = 0;
pub const NIM_MODIFY: u32 = 1;
pub const NIM_DELETE: u32 = 2;
pub const NIF_MESSAGE: u32 = 0x0000_0001;
pub const NIF_ICON: u32 = 0x0000_0002;
pub const NIF_TIP: u32 = 0x0000_0004;

pub const MF_STRING: u32 = 0x0000_0000;
pub const MF_GRAYED: u32 = 0x0000_0001;
pub const MF_CHECKED: u32 = 0x0000_0008;
pub const MF_POPUP: u32 = 0x0000_0010;
pub const MF_SEPARATOR: u32 = 0x0000_0800;
pub const TPM_LEFTALIGN: u32 = 0x0000;
pub const TPM_RIGHTBUTTON: u32 = 0x0002;
pub const TPM_BOTTOMALIGN: u32 = 0x0020;
pub const RDW_INVALIDATE: u32 = 0x0001;
pub const RDW_ERASE: u32 = 0x0004;
pub const RDW_ALLCHILDREN: u32 = 0x0080;
pub const RDW_UPDATENOW: u32 = 0x0100;

pub const DT_LEFT: u32 = 0x0000;
pub const DT_CENTER: u32 = 0x0001;
pub const DT_RIGHT: u32 = 0x0002;
pub const DT_VCENTER: u32 = 0x0004;
pub const DT_SINGLELINE: u32 = 0x0020;
pub const DT_NOPREFIX: u32 = 0x0800;
pub const DT_WORDBREAK: u32 = 0x0010;
pub const DT_CALCRECT: u32 = 0x0400;
pub const DT_END_ELLIPSIS: u32 = 0x0000_8000;

pub const TRANSPARENT: i32 = 1;
pub const OPAQUE: i32 = 2;

pub const FW_NORMAL: u32 = 400;
pub const FW_SEMIBOLD: u32 = 600;
pub const DEFAULT_CHARSET: u32 = 1;
pub const OUT_TT_PRECIS: u32 = 3;
pub const CLIP_DEFAULT_PRECIS: u32 = 0;
pub const CLEARTYPE_QUALITY: u32 = 5;
/// Grayscale smoothing, which is what a transparent surface needs.
pub const ANTIALIASED_QUALITY: u32 = 4;
pub const PS_SOLID: i32 = 0;
pub const NULL_PEN: i32 = 8;
pub const HOLLOW_BRUSH: i32 = 5;
pub const SRCCOPY: u32 = 0x00CC_0020;

pub const BI_RGB: u32 = 0;
pub const DIB_RGB_COLORS: u32 = 0;
pub const ULW_ALPHA: u32 = 2;
pub const AC_SRC_OVER: u8 = 0;
pub const AC_SRC_ALPHA: u8 = 1;
pub const DEFAULT_PITCH: u32 = 0;
pub const FF_DONTCARE: u32 = 0;

pub const TTS_ALWAYSTIP: u32 = 0x01;
pub const TTS_NOPREFIX: u32 = 0x02;
pub const TTF_IDISHWND: u32 = 0x0001;
pub const TTF_SUBCLASS: u32 = 0x0010;
pub const TTM_SETMAXTIPWIDTH: u32 = WM_USER + 24;
pub const TTM_ADDTOOLW: u32 = WM_USER + 50;
pub const TTM_UPDATETIPTEXTW: u32 = WM_USER + 57;

pub const RRF_RT_REG_SZ: u32 = 0x0000_0002;
pub const RRF_RT_REG_DWORD: u32 = 0x0000_0010;
pub const REG_SZ: u32 = 1;
pub const GMEM_MOVEABLE: u32 = 0x0002;
pub const ERROR_ALREADY_EXISTS: u32 = 183;

pub const HKEY_CURRENT_USER: HKEY = 0x8000_0001usize as HKEY;
pub const IDI_APPLICATION: PCWSTR = 32512usize as PCWSTR;
pub const IDC_HAND: PCWSTR = 32649usize as PCWSTR;
pub const HWND_TOPMOST: HWND = -1isize as HWND;
pub const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: *mut c_void = -4isize as *mut c_void;

#[link(name = "user32")]
extern "system" {
    pub fn RegisterClassW(class: *const WNDCLASSW) -> ATOM;
    pub fn CreateWindowExW(
        ex_style: u32,
        class_name: PCWSTR,
        window_name: PCWSTR,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: HWND,
        menu: HMENU,
        instance: HINSTANCE,
        param: *const c_void,
    ) -> HWND;
    pub fn DefWindowProcW(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    pub fn GetMessageW(msg: *mut MSG, hwnd: HWND, filter_min: u32, filter_max: u32) -> BOOL;
    pub fn TranslateMessage(msg: *const MSG) -> BOOL;
    pub fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    pub fn PostQuitMessage(code: i32);
    pub fn PostMessageW(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> BOOL;
    pub fn SendMessageW(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    pub fn FindWindowW(class_name: PCWSTR, window_name: PCWSTR) -> HWND;
    pub fn FindWindowExW(
        parent: HWND,
        after: HWND,
        class_name: PCWSTR,
        window_name: PCWSTR,
    ) -> HWND;
    pub fn IsWindow(hwnd: HWND) -> BOOL;
    pub fn IsWindowVisible(hwnd: HWND) -> BOOL;
    pub fn IsIconic(hwnd: HWND) -> BOOL;
    pub fn EnumWindows(proc: WNDENUMPROC, lparam: LPARAM) -> BOOL;
    pub fn WindowFromPoint(point: POINT) -> HWND;
    pub fn GetAncestor(hwnd: HWND, flags: u32) -> HWND;
    pub fn GetClassNameW(hwnd: HWND, buffer: *mut u16, length: i32) -> i32;
    pub fn GetWindow(hwnd: HWND, cmd: u32) -> HWND;
    pub fn GetWindowThreadProcessId(hwnd: HWND, pid: *mut u32) -> u32;
    pub fn DestroyWindow(hwnd: HWND) -> BOOL;
    pub fn GetParent(hwnd: HWND) -> HWND;
    pub fn SetWindowPos(
        hwnd: HWND,
        insert_after: HWND,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> BOOL;
    pub fn GetWindowRect(hwnd: HWND, rect: *mut RECT) -> BOOL;
    pub fn UpdateLayeredWindow(
        hwnd: HWND,
        dst: HDC,
        dst_point: *const POINT,
        size: *const SIZE,
        src: HDC,
        src_point: *const POINT,
        key: u32,
        blend: *const BLENDFUNCTION,
        flags: u32,
    ) -> BOOL;
    pub fn GetClientRect(hwnd: HWND, rect: *mut RECT) -> BOOL;
    pub fn GetDC(hwnd: HWND) -> HDC;
    pub fn ReleaseDC(hwnd: HWND, hdc: HDC) -> i32;
    pub fn InvalidateRect(hwnd: HWND, rect: *const RECT, erase: BOOL) -> BOOL;
    pub fn BeginPaint(hwnd: HWND, paint: *mut PAINTSTRUCT) -> HDC;
    pub fn EndPaint(hwnd: HWND, paint: *const PAINTSTRUCT) -> BOOL;
    pub fn SetTimer(hwnd: HWND, id: usize, elapse: u32, func: *const c_void) -> usize;
    pub fn KillTimer(hwnd: HWND, id: usize) -> BOOL;
    pub fn RegisterWindowMessageW(name: PCWSTR) -> u32;
    pub fn LoadIconW(instance: HINSTANCE, name: PCWSTR) -> HICON;
    pub fn LoadImageW(
        instance: HINSTANCE,
        name: PCWSTR,
        kind: u32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> HANDLE;
    pub fn DestroyIcon(icon: HICON) -> BOOL;
    pub fn LoadCursorW(instance: HINSTANCE, name: PCWSTR) -> HCURSOR;
    pub fn SetForegroundWindow(hwnd: HWND) -> BOOL;
    pub fn GetCursorPos(point: *mut POINT) -> BOOL;
    pub fn CreatePopupMenu() -> HMENU;
    pub fn DestroyMenu(menu: HMENU) -> BOOL;
    pub fn AppendMenuW(menu: HMENU, flags: u32, item: usize, text: PCWSTR) -> BOOL;
    pub fn TrackPopupMenu(
        menu: HMENU,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        hwnd: HWND,
        rect: *const RECT,
    ) -> BOOL;
    pub fn OpenClipboard(hwnd: HWND) -> BOOL;
    pub fn EmptyClipboard() -> BOOL;
    pub fn SetClipboardData(format: u32, data: HANDLE) -> HANDLE;
    pub fn CloseClipboard() -> BOOL;
    pub fn ShowWindow(hwnd: HWND, cmd: i32) -> BOOL;
    pub fn IsDialogMessageW(hwnd: HWND, msg: *mut MSG) -> BOOL;
    pub fn GetSystemMetrics(index: i32) -> i32;
    pub fn SetScrollInfo(hwnd: HWND, bar: i32, info: *const SCROLLINFO, redraw: BOOL) -> i32;
    pub fn ShowScrollBar(hwnd: HWND, bar: i32, show: BOOL) -> BOOL;
    pub fn SetWindowRgn(hwnd: HWND, region: HRGN, redraw: BOOL) -> i32;
    pub fn MapWindowPoints(from: HWND, to: HWND, points: *mut POINT, count: u32) -> i32;
    pub fn MonitorFromWindow(hwnd: HWND, flags: u32) -> HMONITOR;
    pub fn MonitorFromRect(rect: *const RECT, flags: u32) -> HMONITOR;
    pub fn MonitorFromPoint(point: POINT, flags: u32) -> HMONITOR;
    pub fn EnumDisplayMonitors(
        hdc: HDC,
        clip: *const RECT,
        proc: Option<unsafe extern "system" fn(HMONITOR, HDC, *mut RECT, LPARAM) -> BOOL>,
        data: LPARAM,
    ) -> BOOL;
    pub fn GetMonitorInfoW(monitor: HMONITOR, info: *mut MONITORINFO) -> BOOL;
    pub fn GetUserDefaultLocaleName(name: *mut u16, length: i32) -> i32;
    pub fn GetLocaleInfoEx(locale: PCWSTR, kind: u32, data: *mut u16, length: i32) -> i32;
    pub fn SetFocus(hwnd: HWND) -> HWND;
    pub fn EnableWindow(hwnd: HWND, enable: BOOL) -> BOOL;
    pub fn GetWindowLongW(hwnd: HWND, index: i32) -> i32;
    pub fn SetWindowLongW(hwnd: HWND, index: i32, value: i32) -> i32;
    pub fn RedrawWindow(hwnd: HWND, rect: *const RECT, region: *mut c_void, flags: u32) -> BOOL;
    pub fn SetWindowLongPtrW(hwnd: HWND, index: i32, value: isize) -> isize;
    pub fn CallWindowProcW(prev: isize, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    pub fn SetProcessDpiAwarenessContext(context: *mut c_void) -> BOOL;
    pub fn GetDpiForWindow(hwnd: HWND) -> u32;
    pub fn GetFocus() -> HWND;
    pub fn GetWindowLongPtrW(hwnd: HWND, index: i32) -> isize;
    pub fn TrackMouseEvent(track: *mut TRACKMOUSEEVENT) -> BOOL;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn CreateCompatibleDC(hdc: HDC) -> HDC;
    pub fn CreateDIBSection(
        hdc: HDC,
        info: *const BITMAPINFO,
        usage: u32,
        bits: *mut *mut c_void,
        section: HANDLE,
        offset: u32,
    ) -> HBITMAP;
    pub fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike_out: u32,
        charset: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_and_family: u32,
        face: PCWSTR,
    ) -> HFONT;
    pub fn DeleteDC(hdc: HDC) -> BOOL;
    pub fn DeleteObject(object: HGDIOBJ) -> BOOL;
    pub fn SelectObject(hdc: HDC, object: HGDIOBJ) -> HGDIOBJ;
    pub fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    pub fn SetTextColor(hdc: HDC, color: COLORREF) -> COLORREF;
    pub fn SetBkColor(hdc: HDC, color: COLORREF) -> COLORREF;
    pub fn CreateSolidBrush(color: COLORREF) -> HBRUSH;
    pub fn FillRect(hdc: HDC, rect: *const RECT, brush: HBRUSH) -> i32;
    pub fn DrawTextW(hdc: HDC, text: PCWSTR, count: i32, rect: *mut RECT, format: u32) -> i32;
    pub fn RoundRect(hdc: HDC, left: i32, top: i32, right: i32, bottom: i32, width: i32, height: i32) -> BOOL;
    pub fn GetStockObject(index: i32) -> HGDIOBJ;
    pub fn GetTextExtentPoint32W(hdc: HDC, text: PCWSTR, count: i32, size: *mut SIZE) -> BOOL;
    pub fn GetTextFaceW(hdc: HDC, count: i32, face: *mut u16) -> i32;
    pub fn CreatePen(style: i32, width: i32, color: COLORREF) -> HPEN;
    pub fn CreateCompatibleBitmap(hdc: HDC, width: i32, height: i32) -> HBITMAP;
    pub fn BitBlt(
        dst: HDC,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        src: HDC,
        src_x: i32,
        src_y: i32,
        rop: u32,
    ) -> BOOL;
    pub fn CreateRectRgn(left: i32, top: i32, right: i32, bottom: i32) -> HRGN;
    pub fn IntersectClipRect(hdc: HDC, left: i32, top: i32, right: i32, bottom: i32) -> i32;
    pub fn SetViewportOrgEx(hdc: HDC, x: i32, y: i32, old: *mut POINT) -> BOOL;
    pub fn SaveDC(hdc: HDC) -> i32;
    pub fn RestoreDC(hdc: HDC, saved: i32) -> BOOL;
}

#[link(name = "shell32")]
extern "system" {
    pub fn Shell_NotifyIconW(message: u32, data: *const NOTIFYICONDATAW) -> BOOL;
    /// The shell's own "is the user busy with a fullscreen app" answer, the one
    /// Windows uses to hold back notifications.
    pub fn SHQueryUserNotificationState(state: *mut u32) -> i32;
    pub fn ShellExecuteW(
        hwnd: HWND,
        operation: PCWSTR,
        file: PCWSTR,
        parameters: PCWSTR,
        directory: PCWSTR,
        show: i32,
    ) -> HINSTANCE;
}

#[link(name = "advapi32")]
extern "system" {
    pub fn RegGetValueW(
        key: HKEY,
        sub_key: PCWSTR,
        value: PCWSTR,
        flags: u32,
        value_type: *mut u32,
        data: *mut c_void,
        data_size: *mut u32,
    ) -> i32;
    pub fn RegSetKeyValueW(
        key: HKEY,
        sub_key: PCWSTR,
        value: PCWSTR,
        value_type: u32,
        data: *const c_void,
        data_size: u32,
    ) -> i32;
    pub fn RegDeleteKeyValueW(key: HKEY, sub_key: PCWSTR, value: PCWSTR) -> i32;
}

pub type HINTERNET = *mut c_void;

pub const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
pub const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
pub const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
pub const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;
/// Turn the pending request into a WebSocket handshake.
pub const WINHTTP_OPTION_UPGRADE_TO_WEB_SOCKET: u32 = 114;
/// How often WinHTTP sends the protocol's own keep-alive frame.
pub const WINHTTP_OPTION_WEB_SOCKET_KEEPALIVE_INTERVAL: u32 = 116;

#[link(name = "winhttp")]
extern "system" {
    pub fn WinHttpOpen(
        agent: PCWSTR,
        access_type: u32,
        proxy: PCWSTR,
        bypass: PCWSTR,
        flags: u32,
    ) -> HINTERNET;
    pub fn WinHttpConnect(
        session: HINTERNET,
        server: PCWSTR,
        port: u16,
        reserved: u32,
    ) -> HINTERNET;
    pub fn WinHttpOpenRequest(
        connect: HINTERNET,
        verb: PCWSTR,
        object: PCWSTR,
        version: PCWSTR,
        referrer: PCWSTR,
        accept_types: *const PCWSTR,
        flags: u32,
    ) -> HINTERNET;
    pub fn WinHttpSetTimeouts(
        session: HINTERNET,
        resolve: i32,
        connect: i32,
        send: i32,
        receive: i32,
    ) -> BOOL;
    pub fn WinHttpSendRequest(
        request: HINTERNET,
        headers: PCWSTR,
        headers_len: u32,
        optional: *const c_void,
        optional_len: u32,
        total_len: u32,
        context: usize,
    ) -> BOOL;
    pub fn WinHttpReceiveResponse(request: HINTERNET, reserved: *mut c_void) -> BOOL;
    pub fn WinHttpQueryHeaders(
        request: HINTERNET,
        info_level: u32,
        name: PCWSTR,
        buffer: *mut c_void,
        buffer_len: *mut u32,
        index: *mut u32,
    ) -> BOOL;
    pub fn WinHttpSetOption(
        handle: HINTERNET,
        option: u32,
        buffer: *const c_void,
        length: u32,
    ) -> BOOL;
    /// How many bytes of the answer are ready to read.
    pub fn WinHttpQueryDataAvailable(handle: HINTERNET, available: *mut u32) -> BOOL;
    /// Read part of the answer body.
    pub fn WinHttpReadData(
        handle: HINTERNET,
        buffer: *mut c_void,
        length: u32,
        read: *mut u32,
    ) -> BOOL;
    /// Take the connection over as a WebSocket after the server answered 101.
    pub fn WinHttpWebSocketCompleteUpgrade(request: HINTERNET, context: usize) -> HINTERNET;
    /// Block until one frame, fragment or close arrives.
    pub fn WinHttpWebSocketReceive(
        socket: HINTERNET,
        buffer: *mut c_void,
        length: u32,
        read: *mut u32,
        kind: *mut u32,
    ) -> u32;
    pub fn WinHttpWebSocketShutdown(
        socket: HINTERNET,
        status: u16,
        reason: *const c_void,
        length: u32,
    ) -> u32;
    pub fn WinHttpCloseHandle(handle: HINTERNET) -> BOOL;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn CreateMutexW(attributes: *const c_void, initial_owner: BOOL, name: PCWSTR) -> HANDLE;
    pub fn GetLastError() -> u32;
    pub fn GetTickCount() -> u32;
    pub fn GetModuleHandleW(name: PCWSTR) -> HINSTANCE;
    pub fn LoadLibraryW(name: PCWSTR) -> HINSTANCE;
    pub fn GetProcAddress(module: HINSTANCE, name: PCSTR) -> FARPROC;
    pub fn GlobalAlloc(flags: u32, bytes: usize) -> HGLOBAL;
    pub fn GlobalLock(memory: HGLOBAL) -> *mut c_void;
    pub fn GlobalUnlock(memory: HGLOBAL) -> BOOL;
    pub fn GlobalFree(memory: HGLOBAL) -> HGLOBAL;
    pub fn OpenProcess(access: u32, inherit: BOOL, pid: u32) -> HANDLE;
    pub fn QueryFullProcessImageNameW(
        process: HANDLE,
        flags: u32,
        buffer: *mut u16,
        size: *mut u32,
    ) -> BOOL;
    pub fn CloseHandle(object: HANDLE) -> BOOL;
}
