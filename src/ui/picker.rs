//! The currency picker: a small popup under the From or To button with a
//! search box and a scrolling list, so a long currency list is typed through,
//! not paged through.

use std::sync::atomic::{AtomicIsize, AtomicPtr, AtomicU32, Ordering};

use crate::currencies;
use crate::ui::controls;
use crate::ui::gfx::{self, r};
use crate::ui::settings::{self, Settings};
use crate::ui::theme::{scale, Fonts, Theme};
use crate::win::{darken_window, is_null, no_hmenu, rounded_corners};
use crate::win32::*;
use crate::widget;

const PICKER_CLASS: &str = "ExchangeTrayPicker";
/// The currency picker's controls.
const IDP_SEARCH: usize = 360;
const IDP_LIST: usize = 361;
const IDP_EMPTY: usize = 362;
/// Rows the picker shows before the list scrolls.
const PICKER_ROWS: usize = 8;

static PICKER: AtomicPtr<Picker> = AtomicPtr::new(std::ptr::null_mut());
/// The button whose picker just closed, and when: a click on it closes the
/// picker and would otherwise open it again on the way up.
static DISMISSED: AtomicIsize = AtomicIsize::new(0);
static DISMISSED_AT: AtomicU32 = AtomicU32::new(0);

/// One currency row of the picker: the code, its name and its main country.
struct PickRow {
    code: String,
    name: String,
    country: String,
    /// Folded search text: the code, the name and every country that uses it.
    hay: String,
    blocked: bool,
}

struct Picker {
    hwnd: HWND,
    edit: HWND,
    list: HWND,
    empty: HWND,
    owner: HWND,
    focus_back: HWND,
    from: bool,
    dpi: u32,
    theme: Theme,
    fonts: Fonts,
    brush_surface: HBRUSH,
    brush_field: HBRUSH,
    rows: Vec<PickRow>,
    /// Rows that match the search, in the order the list shows them.
    shown: Vec<usize>,
    current: String,
    /// Position in `shown` under the pointer, when it can be picked.
    hover: Option<usize>,
    edit_focused: bool,
    edit_proc: isize,
    list_proc: isize,
}

struct PickerLayout {
    width: i32,
    height: i32,
    field: RECT,
    list: RECT,
}

fn layout(dpi: u32) -> PickerLayout {
    let u = |px: i32| scale(px, dpi);
    PickerLayout {
        width: u(360),
        height: u(352),
        field: r(u(12), u(12), u(348), u(44)),
        list: r(u(12), u(52), u(348), u(340)),
    }
}

/// A lower-case search key: accents folded to ASCII, "&" read as "and", and
/// every other punctuation mark turned into a space.
fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 4);
    for ch in text.chars() {
        let mapped: Option<char> = if ch == '&' {
            for letter in " and ".chars() {
                out.push(letter);
            }
            None
        } else if ch.is_ascii_alphanumeric() {
            Some(ch.to_ascii_lowercase())
        } else if let Some(letter) = fold_accent(ch) {
            Some(letter)
        } else if !ch.is_ascii() && ch.is_alphabetic() {
            ch.to_lowercase().next()
        } else {
            None
        };
        match mapped {
            Some(letter) => out.push(letter),
            None => {
                if !out.is_empty() && !out.ends_with(' ') {
                    out.push(' ');
                }
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The ASCII letter behind an accented Latin letter, or None when `ch` is not one.
fn fold_accent(ch: char) -> Option<char> {
    let lower = ch.to_lowercase().next().unwrap_or(ch);
    Some(match lower {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' | 'ĉ' | 'ċ' => 'c',
        'ď' | 'đ' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'ĺ' | 'ļ' | 'ľ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'ţ' | 'ť' | 'ŧ' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        'ß' => 's',
        _ => return None,
    })
}

/// How well `query` names one currency: lower is a better match, and None means
/// a word of the query is not in the code, the name or any country.
fn rank(row: &PickRow, query: &str) -> Option<u8> {
    if query.is_empty() {
        return Some(0);
    }
    if !query.split_whitespace().all(|word| row.hay.contains(word)) {
        return None;
    }
    let code = fold(&row.code);
    let name = fold(&row.name);
    let country = fold(&row.country);
    if query == code {
        return Some(0);
    }
    if code.starts_with(query) {
        return Some(1);
    }
    if name.starts_with(query) {
        return Some(2);
    }
    if country.starts_with(query) {
        return Some(3);
    }
    if row.hay.split_whitespace().any(|word| word.starts_with(query)) {
        return Some(4);
    }
    Some(5)
}

/// Fill the list with the rows that match `query`, best match first.
unsafe fn picker_filter(pk: &mut Picker, query: &str) {
    let mut order: Vec<(u8, usize)> = pk
        .rows
        .iter()
        .enumerate()
        .filter_map(|(index, row)| rank(row, query).map(|score| (score, index)))
        .collect();
    order.sort_by_key(|(score, _)| *score);
    pk.shown = order.into_iter().map(|(_, index)| index).collect();

    SendMessageW(pk.list, WM_SETREDRAW, 0, 0);
    SendMessageW(pk.list, LB_RESETCONTENT, 0, 0);
    for index in &pk.shown {
        let row = &pk.rows[*index];
        let label = if row.country.is_empty() {
            format!("{}, {}", row.code, row.name)
        } else {
            format!("{}, {}, {}", row.code, row.name, row.country)
        };
        let wide = widget::wide(&label);
        let position = SendMessageW(pk.list, LB_ADDSTRING, 0, wide.as_ptr() as isize);
        if position >= 0 {
            SendMessageW(pk.list, LB_SETITEMDATA, position as usize, *index as isize);
        }
    }
    SendMessageW(pk.list, WM_SETREDRAW, 1, 0);
    pk.hover = None;
    InvalidateRect(pk.list, std::ptr::null(), 0);
    ShowWindow(
        pk.empty,
        if pk.shown.is_empty() { SW_SHOW } else { SW_HIDE },
    );

    // Enter takes the first match; an empty search starts on the code in use.
    let mut choice = None;
    if query.is_empty() {
        choice = pk
            .shown
            .iter()
            .position(|&index| pk.rows[index].code == pk.current);
    }
    if choice.is_none() {
        choice = pk.shown.iter().position(|&index| !pk.rows[index].blocked);
    }
    match choice {
        Some(position) => {
            SendMessageW(pk.list, LB_SETCURSEL, position, 0);
            if query.is_empty() {
                SendMessageW(pk.list, LB_SETTOPINDEX, position.saturating_sub(3), 0);
            } else {
                SendMessageW(pk.list, LB_SETTOPINDEX, 0, 0);
            }
        }
        None => {
            SendMessageW(pk.list, LB_SETCURSEL, usize::MAX, 0);
        }
    }
}

/// The row under the list's mark, when it can be picked.
unsafe fn picker_selected(pk: &Picker) -> Option<usize> {
    let position = SendMessageW(pk.list, LB_GETCURSEL, 0, 0);
    if position < 0 || position as usize >= pk.shown.len() {
        return None;
    }
    let data = SendMessageW(pk.list, LB_GETITEMDATA, position as usize, 0);
    if data < 0 {
        return None;
    }
    let index = data as usize;
    match pk.rows.get(index) {
        Some(row) if !row.blocked => Some(index),
        _ => None,
    }
}

/// Scroll the list just enough to show `position`.
unsafe fn picker_reveal(pk: &Picker, position: usize) {
    let top = SendMessageW(pk.list, LB_GETTOPINDEX, 0, 0).max(0) as usize;
    if position < top {
        SendMessageW(pk.list, LB_SETTOPINDEX, position, 0);
    } else if position >= top + PICKER_ROWS {
        SendMessageW(pk.list, LB_SETTOPINDEX, position + 1 - PICKER_ROWS, 0);
    }
}

/// Move the mark one row, skipping rows that cannot be picked.
unsafe fn picker_step(pk: &Picker, direction: isize) -> bool {
    let count = pk.shown.len() as isize;
    if count == 0 {
        return false;
    }
    let current = SendMessageW(pk.list, LB_GETCURSEL, 0, 0) as isize;
    let mut position = if current < 0 {
        if direction > 0 {
            -1
        } else {
            count
        }
    } else {
        current
    };
    loop {
        position += direction;
        if position < 0 || position >= count {
            return false;
        }
        if !pk.rows[pk.shown[position as usize]].blocked {
            break;
        }
    }
    SendMessageW(pk.list, LB_SETCURSEL, position as usize, 0);
    picker_reveal(pk, position as usize);
    true
}

unsafe fn picker_move(pk: &Picker, step: isize) {
    let direction = step.signum();
    for _ in 0..step.abs() {
        if !picker_step(pk, direction) {
            break;
        }
    }
}

/// Close the picker and put the caret back on the button that opened it.
unsafe fn picker_close(pk: &Picker, dismissed: bool) {
    let hwnd = pk.hwnd;
    let back = pk.focus_back;
    let owner = pk.owner;
    if dismissed {
        DISMISSED.store(back as isize, Ordering::Relaxed);
        DISMISSED_AT.store(GetTickCount(), Ordering::Relaxed);
    } else {
        DISMISSED.store(0, Ordering::Relaxed);
    }
    DestroyWindow(hwnd);
    if !is_null(back) && IsWindow(back) != 0 {
        SetFocus(back);
    } else if !is_null(owner) && IsWindow(owner) != 0 {
        SetFocus(owner);
    }
}

/// Take the row under the mark as the new code, then close.
unsafe fn picker_commit(pk: &Picker) -> bool {
    let Some(index) = picker_selected(pk) else {
        return false;
    };
    let code = pk.rows[index].code.clone();
    let from = pk.from;
    settings::picker_pick(from, &code);
    picker_close(pk, false);
    true
}

/// Draw one row: a rounded, slightly lighter fill when selected or hovered,
/// inset from both sides so the corners show against the card, then the code
/// in a fixed column, the name and the main country in grey. The corner radius
/// matches the search field above. No accent stripe is drawn, because a row
/// has no status or warning to show.
unsafe fn picker_draw_row(pk: &Picker, item: &DRAWITEMSTRUCT) {
    let Some(row) = pk.rows.get(item.itemData) else {
        return;
    };
    let dc = item.hDC;
    let rc = item.rcItem;
    let dpi = pk.dpi;
    let theme = &pk.theme;
    let selected = item.itemState & ODS_SELECTED != 0 && !row.blocked;
    let hovered = pk.hover == Some(item.itemID as usize) && !row.blocked;

    let background = if selected {
        theme.row_selected
    } else if hovered {
        theme.row_hover
    } else {
        theme.card
    };
    gfx::fill(dc, rc, theme.card);
    if selected || hovered {
        let margin = scale(4, dpi);
        let pill = r(rc.left + margin, rc.top, rc.right - margin, rc.bottom);
        if pill.right > pill.left {
            gfx::fill_round(dc, pill, scale(4, dpi), background);
        }
    }

    let (main, sub) = if row.blocked {
        (theme.text_disabled, theme.text_disabled)
    } else {
        (theme.text, theme.text_secondary)
    };
    let pad = scale(12, dpi);
    let code_w = scale(44, dpi);
    let gap = scale(8, dpi);
    let right = rc.right - pad;

    let code_rect = r(
        rc.left + pad,
        rc.top,
        (rc.left + pad + code_w).min(right),
        rc.bottom,
    );
    gfx::text_fit(dc, pk.fonts.body_strong, &row.code, code_rect, main, background, DT_LEFT);

    let name_x = rc.left + pad + code_w + gap;
    if name_x >= right {
        return;
    }
    let avail = right - name_x;
    let name_w = gfx::text_width(dc, pk.fonts.body, &row.name);
    let mut x = name_x;
    if name_w <= avail {
        let name_rect = r(x, rc.top, (x + name_w + scale(4, dpi)).min(right), rc.bottom);
        gfx::text_fit(dc, pk.fonts.body, &row.name, name_rect, main, background, DT_LEFT);
        x += name_w + gap;
    } else {
        let name_rect = r(x, rc.top, right, rc.bottom);
        gfx::text_fit(
            dc,
            pk.fonts.body,
            &row.name,
            name_rect,
            main,
            background,
            DT_LEFT | DT_END_ELLIPSIS,
        );
        return;
    }
    if !row.country.is_empty() && x < right {
        let country = format!("\u{00B7} {}", row.country);
        let country_rect = r(x, rc.top, right, rc.bottom);
        gfx::text_fit(
            dc,
            pk.fonts.caption,
            &country,
            country_rect,
            sub,
            background,
            DT_LEFT | DT_END_ELLIPSIS,
        );
    }
}

/// Keys in the search box drive the list, so the caret never leaves the box and
/// the next letter typed still filters.
unsafe extern "system" fn picker_edit_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    let ptr = PICKER.load(Ordering::Relaxed);
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, w, l);
    }
    if msg == WM_KEYDOWN {
        let pk = &*ptr;
        match w as u32 {
            VK_RETURN => {
                picker_commit(pk);
                return 0;
            }
            VK_ESCAPE => {
                picker_close(pk, true);
                return 0;
            }
            VK_DOWN => {
                picker_move(pk, 1);
                return 0;
            }
            VK_UP => {
                picker_move(pk, -1);
                return 0;
            }
            VK_NEXT => {
                picker_move(pk, PICKER_ROWS as isize);
                return 0;
            }
            VK_PRIOR => {
                picker_move(pk, -(PICKER_ROWS as isize));
                return 0;
            }
            VK_TAB => {
                controls::set_keyboard_nav(true);
                InvalidateRect(pk.hwnd, std::ptr::null(), 0);
                InvalidateRect(hwnd, std::ptr::null(), 0);
                return 0;
            }
            _ => {}
        }
    } else if msg == WM_LBUTTONDOWN || msg == WM_LBUTTONDBLCLK {
        let pk = &*ptr;
        if controls::keyboard_nav() {
            controls::set_keyboard_nav(false);
            InvalidateRect(pk.hwnd, std::ptr::null(), 0);
        }
    } else if msg == WM_MOUSEWHEEL {
        let pk = &*ptr;
        SendMessageW(pk.list, WM_MOUSEWHEEL, w, l);
        return 0;
    } else if msg == WM_PAINT {
        let previous = (*ptr).edit_proc;
        let result = CallWindowProcW(previous, hwnd, msg, w, l);
        let again = PICKER.load(Ordering::Relaxed);
        if !again.is_null() {
            let pk = &*again;
            if gfx::control_text(pk.edit).is_empty() {
                let dc = GetDC(pk.edit);
                if !dc.is_null() {
                    let mut client: RECT = std::mem::zeroed();
                    GetClientRect(pk.edit, &mut client);
                    let pad = scale(9, pk.dpi);
                    let rect = r(
                        client.left + pad,
                        client.top,
                        client.right - pad,
                        client.bottom,
                    );
                    gfx::text_fit(
                        dc,
                        pk.fonts.body,
                        "Type a code, country or currency",
                        rect,
                        pk.theme.text_secondary,
                        pk.theme.control,
                        DT_LEFT,
                    );
                    ReleaseDC(pk.edit, dc);
                }
            }
        }
        return result;
    } else if msg == WM_SETFOCUS || msg == WM_KILLFOCUS {
        let previous = (*ptr).edit_proc;
        let result = CallWindowProcW(previous, hwnd, msg, w, l);
        let again = PICKER.load(Ordering::Relaxed);
        if !again.is_null() {
            let pk = &mut *again;
            pk.edit_focused = msg == WM_SETFOCUS;
            InvalidateRect(pk.hwnd, std::ptr::null(), 0);
        }
        return result;
    }
    CallWindowProcW((*ptr).edit_proc, hwnd, msg, w, l)
}

/// A click on the list leaves the caret in the search box, so typing keeps
/// filtering after a click on a row that cannot be picked or on the scrollbar.
unsafe extern "system" fn picker_list_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    if msg == WM_MOUSEMOVE {
        let hit = SendMessageW(hwnd, LB_ITEMFROMPOINT, 0, l);
        let index = (hit & 0xffff) as usize;
        let outside = ((hit >> 16) & 0xffff) != 0;
        let ptr = PICKER.load(Ordering::Relaxed);
        if !ptr.is_null() {
            let pk = &mut *ptr;
            let next = if outside || index >= pk.shown.len() || pk.rows[pk.shown[index]].blocked {
                None
            } else {
                Some(index)
            };
            if next != pk.hover {
                pk.hover = next;
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
        }
        let mut track = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        TrackMouseEvent(&mut track);
    } else if msg == WM_MOUSELEAVE {
        let ptr = PICKER.load(Ordering::Relaxed);
        if !ptr.is_null() {
            let pk = &mut *ptr;
            if pk.hover.take().is_some() {
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
        }
        return 0;
    }
    let ptr = PICKER.load(Ordering::Relaxed);
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, w, l);
    }
    let previous = (*ptr).list_proc;
    let result = CallWindowProcW(previous, hwnd, msg, w, l);
    if matches!(msg, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_NCLBUTTONDOWN) {
        controls::set_keyboard_nav(false);
        let again = PICKER.load(Ordering::Relaxed);
        if !again.is_null() {
            InvalidateRect((*again).hwnd, std::ptr::null(), 0);
            SetFocus((*again).edit);
        }
    }
    result
}

unsafe fn paint_popup(pk: &Picker, target: HDC) {
    let mut client: RECT = std::mem::zeroed();
    GetClientRect(pk.hwnd, &mut client);
    let Some(buffer) = gfx::Buffer::new(target, client.right, client.bottom) else {
        return;
    };
    let dc = buffer.dc();
    gfx::fill(dc, client, pk.theme.card);
    let l = layout(pk.dpi);
    let focused = pk.edit_focused && controls::keyboard_nav();
    controls::draw_field(dc, l.field, focused, &pk.theme, pk.dpi);
    buffer.flush(target);
}

unsafe extern "system" fn picker_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_NCDESTROY {
        let raw = PICKER.swap(std::ptr::null_mut(), Ordering::Relaxed);
        if !raw.is_null() {
            let pk = Box::from_raw(raw);
            pk.fonts.free();
            for brush in [pk.brush_surface, pk.brush_field] {
                if !is_null(brush) {
                    DeleteObject(brush as HGDIOBJ);
                }
            }
        }
        return DefWindowProcW(hwnd, msg, w, l);
    }

    let ptr = PICKER.load(Ordering::Relaxed);
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, w, l);
    }
    let pk = &mut *ptr;
    match msg {
        WM_COMMAND => {
            let id = w & 0xffff;
            let notification = ((w >> 16) & 0xffff) as u32;
            if id == IDP_SEARCH && notification == EN_CHANGE {
                let query = fold(&gfx::control_text(pk.edit));
                picker_filter(pk, &query);
                InvalidateRect(pk.edit, std::ptr::null(), 0);
            } else if id == IDP_LIST
                && (notification == LBN_SELCHANGE || notification == LBN_DBLCLK)
            {
                if picker_selected(pk).is_some() {
                    picker_commit(pk);
                } else if notification == LBN_SELCHANGE {
                    // A greyed row cannot be picked: put the mark back on one that can.
                    match pk.shown.iter().position(|&index| !pk.rows[index].blocked) {
                        Some(position) => {
                            SendMessageW(pk.list, LB_SETCURSEL, position, 0);
                            picker_reveal(pk, position);
                        }
                        None => {
                            SendMessageW(pk.list, LB_SETCURSEL, usize::MAX, 0);
                        }
                    }
                }
            }
            0
        }
        WM_DRAWITEM => {
            let item = &*(l as *const DRAWITEMSTRUCT);
            if item.CtlID == IDP_LIST as u32 {
                picker_draw_row(pk, item);
            }
            1
        }
        WM_ERASEBKGND => {
            let mut rect: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rect);
            FillRect(w as HDC, &rect, pk.brush_surface);
            1
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            if controls::keyboard_nav() {
                controls::set_keyboard_nav(false);
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            paint_popup(pk, dc);
            EndPaint(hwnd, &ps);
            0
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORSTATIC => {
            let dc = w as HDC;
            if msg == WM_CTLCOLOREDIT {
                SetTextColor(dc, pk.theme.text);
                SetBkColor(dc, pk.theme.control);
                pk.brush_field as LRESULT
            } else {
                let text = if msg == WM_CTLCOLORSTATIC {
                    pk.theme.text_secondary
                } else {
                    pk.theme.text
                };
                SetTextColor(dc, text);
                SetBkColor(dc, pk.theme.card);
                pk.brush_surface as LRESULT
            }
        }
        WM_ACTIVATE => {
            if (w & 0xffff) as u32 == WA_INACTIVE {
                picker_close(pk, true);
            }
            0
        }
        WM_CLOSE => {
            picker_close(pk, true);
            0
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

/// Open the currency picker under the From or To button: a search box and a
/// scrolling list, so a long currency list is typed through, not paged through.
pub(crate) unsafe fn open_picker(s: &Settings, from: bool) {
    if !PICKER.load(Ordering::Relaxed).is_null() {
        return;
    }
    let button = if from { s.from } else { s.to };
    // A click on the button that opened the picker closes it on the way down and
    // would open it again on the way up; that click is not a second open.
    if DISMISSED.load(Ordering::Relaxed) == button as isize
        && GetTickCount().wrapping_sub(DISMISSED_AT.load(Ordering::Relaxed)) < 300
    {
        DISMISSED.store(0, Ordering::Relaxed);
        return;
    }

    let dpi = s.dpi;
    let dark = s.dark;
    let theme = Theme::of(dark);
    let place = layout(dpi);

    let hinst = GetModuleHandleW(std::ptr::null());
    let class = widget::wide(PICKER_CLASS);
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = Some(picker_proc);
    wc.hInstance = hinst;
    wc.lpszClassName = class.as_ptr();
    RegisterClassW(&wc);

    let title = widget::wide("Currencies");
    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        class.as_ptr(),
        title.as_ptr(),
        WS_POPUP | WS_CLIPCHILDREN,
        0,
        0,
        place.width,
        place.height,
        s.hwnd,
        no_hmenu(),
        hinst,
        std::ptr::null(),
    );
    if is_null(hwnd) {
        return;
    }

    let edit = gfx::create_child(
        hwnd,
        "EDIT",
        "",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
        0,
        IDP_SEARCH,
        hinst,
    );
    let list = gfx::create_child(
        hwnd,
        "LISTBOX",
        "",
        WS_CHILD
            | WS_VISIBLE
            | WS_VSCROLL
            | LBS_OWNERDRAWFIXED
            | LBS_HASSTRINGS
            | LBS_NOTIFY
            | LBS_NOINTEGRALHEIGHT,
        0,
        IDP_LIST,
        hinst,
    );
    let empty = gfx::create_child(
        hwnd,
        "STATIC",
        "No currency matches",
        WS_CHILD | SS_CENTER | SS_CENTERIMAGE,
        0,
        IDP_EMPTY,
        hinst,
    );

    let fonts = Fonts::new(dpi);
    for control in [edit, list, empty] {
        SendMessageW(control, WM_SETFONT, fonts.body as usize, 1);
    }
    controls::place_field(edit, place.field, dpi, fonts.body);
    gfx::place(list, place.list);
    gfx::place(empty, place.list);
    SendMessageW(list, LB_SETITEMHEIGHT, 0, scale(36, dpi) as isize);

    let blocked = if from {
        s.to_code.clone()
    } else {
        s.from_code.clone()
    };
    let current = if from {
        s.from_code.clone()
    } else {
        s.to_code.clone()
    };
    let mut rows = Vec::with_capacity(s.codes.len());
    for code in &s.codes {
        let name = currencies::name(code);
        let countries = currencies::countries(code);
        let mut hay = fold(code);
        if !name.is_empty() {
            hay.push(' ');
            hay.push_str(&fold(name));
        }
        for country in countries {
            hay.push(' ');
            hay.push_str(&fold(country));
        }
        rows.push(PickRow {
            code: code.clone(),
            name: name.to_string(),
            country: countries.first().copied().unwrap_or("").to_string(),
            hay,
            blocked: *code == blocked,
        });
    }

    let state = Box::new(Picker {
        hwnd,
        edit,
        list,
        empty,
        owner: s.hwnd,
        focus_back: button,
        from,
        dpi,
        theme,
        fonts,
        brush_surface: CreateSolidBrush(theme.card),
        brush_field: CreateSolidBrush(theme.control),
        rows,
        shown: Vec::new(),
        current,
        hover: None,
        edit_focused: false,
        edit_proc: 0,
        list_proc: 0,
    });
    PICKER.store(Box::into_raw(state), Ordering::Relaxed);

    let raw = PICKER.load(Ordering::Relaxed);
    let pk = &mut *raw;
    pk.edit_proc = SetWindowLongPtrW(
        edit,
        GWLP_WNDPROC,
        picker_edit_proc as *const () as usize as isize,
    );
    pk.list_proc = SetWindowLongPtrW(
        list,
        GWLP_WNDPROC,
        picker_list_proc as *const () as usize as isize,
    );
    picker_filter(pk, "");

    if dark {
        darken_window(hwnd);
    }
    rounded_corners(hwnd);

    // Under the button, or above it when the screen ends first.
    let mut rect: RECT = std::mem::zeroed();
    GetWindowRect(button, &mut rect);
    let mut x = rect.left;
    let mut y = rect.bottom + scale(4, dpi);
    let monitor = MonitorFromWindow(button, MONITOR_DEFAULTTONEAREST);
    let mut info: MONITORINFO = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if !monitor.is_null() && GetMonitorInfoW(monitor, &mut info) != 0 {
        let work = info.rcWork;
        if x + place.width > work.right {
            x = work.right - place.width;
        }
        if x < work.left {
            x = work.left;
        }
        if y + place.height > work.bottom {
            y = rect.top - scale(4, dpi) - place.height;
        }
        if y < work.top {
            y = work.top;
        }
    }
    SetWindowPos(
        hwnd,
        crate::win::no_hwnd(),
        x,
        y,
        place.width,
        place.height,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
    ShowWindow(hwnd, SW_SHOWNORMAL);
    SetForegroundWindow(hwnd);
    SetFocus(edit);
}

#[cfg(test)]
mod tests {
    use super::{fold, rank, PickRow};

    fn row(code: &str, name: &str, country: &str, countries: &str) -> PickRow {
        PickRow {
            code: code.to_string(),
            name: name.to_string(),
            country: country.to_string(),
            hay: fold(&format!("{code} {name} {countries}")),
            blocked: false,
        }
    }

    #[test]
    fn the_search_finds_a_currency_by_code_name_or_country() {
        let php = row("PHP", "Philippine Peso", "Philippines", "Philippines");
        let usd = row(
            "USD",
            "US Dollar",
            "United States",
            "United States American Samoa Ecuador",
        );
        assert_eq!(rank(&php, &fold("php")), Some(0), "the code itself");
        assert_eq!(rank(&php, &fold("phil")), Some(2), "the name");
        assert_eq!(rank(&php, &fold("philippines")), Some(3), "the country");
        assert_eq!(rank(&php, &fold("peso")), Some(4), "a word of the name");
        assert_eq!(rank(&usd, &fold("php")), None, "another currency");
        assert!(
            rank(&usd, &fold("ecuador")).is_some(),
            "a country further down the list"
        );
        assert!(
            rank(&usd, &fold("dollar us")).is_some(),
            "the words in any order"
        );
    }

    #[test]
    fn folding_ignores_case_accents_and_punctuation() {
        assert_eq!(fold("Côte d’Ivoire"), "cote d ivoire");
        assert_eq!(fold("Turks & Caicos"), "turks and caicos");
        assert_eq!(fold("  U.S. Dollar "), "u s dollar");
        assert_eq!(fold("PHP"), "php");
    }
}
