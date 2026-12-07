use crate::win32::*;

/// The primary taskbar, and the one the shell creates on every other display
/// once "Show my taskbar on all displays" is on.
pub const PRIMARY_BAR: &str = "Shell_TrayWnd";
pub const SECONDARY_BAR: &str = "Shell_SecondaryTrayWnd";
const MAX_BARS: usize = 16;

/// How far left of the notification area the probe looks for a gadget, and how
/// coarsely it steps. A gadget is much wider than the step, and the walk only has
/// to *find* one: its rectangle then gives the exact edge.
const PROBE_SPAN: i32 = 600;
const PROBE_STEP: i32 = 12;

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Where the widget sits. Two identical placements mean a reposition would be a
/// no-op.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Placement {
    pub taskbar: HWND,
    pub x: i32,
    pub y: i32,
    pub horizontal: bool,
    /// Thickness of the taskbar band (height when horizontal).
    pub thickness: i32,
}

/// What the band left of the notification area holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    /// A docked gadget is painted there, with this left edge.
    Taken(i32),
    /// Something that is not a docked gadget covers the band, so the slot cannot
    /// be read: task view, a large shell flyout.
    Covered,
    /// Only the taskbar is painted there.
    Free,
}

fn is_null(h: HWND) -> bool {
    h as isize == 0
}

/// A taskbar window that is on screen, with its screen rectangle.
unsafe fn usable(bar: HWND) -> Option<RECT> {
    if is_null(bar) || IsWindowVisible(bar) == 0 {
        return None;
    }
    let mut rect: RECT = std::mem::zeroed();
    if GetWindowRect(bar, &mut rect) == 0 {
        return None;
    }
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return None;
    }
    Some(rect)
}

/// Top-level windows of one class, e.g. every secondary taskbar.
unsafe fn bars_of(class: &str) -> Vec<HWND> {
    let name = wide(class);
    let mut found: Vec<HWND> = Vec::new();
    let mut after: HWND = std::ptr::null_mut();
    while found.len() < MAX_BARS {
        let next = FindWindowExW(
            std::ptr::null_mut(),
            after,
            name.as_ptr(),
            std::ptr::null(),
        );
        if is_null(next) {
            break;
        }
        found.push(next);
        after = next;
    }
    found
}

fn contains(rect: &RECT, x: i32, y: i32) -> bool {
    x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
}

/// Pick the taskbar to dock to: the one we already sit on, else the one the
/// pointer is over, so starting the app from a secondary monitor's taskbar
/// docks there instead of on the primary one. `preferred` is a null handle when
/// there is nothing to keep.
unsafe fn choose_bar(preferred: HWND) -> Option<(HWND, RECT)> {
    if let Some(rect) = usable(preferred) {
        return Some((preferred, rect));
    }

    let mut handles = bars_of(PRIMARY_BAR);
    handles.extend(bars_of(SECONDARY_BAR));
    let bars: Vec<(HWND, RECT)> = handles
        .into_iter()
        .filter_map(|bar| usable(bar).map(|rect| (bar, rect)))
        .collect();

    let mut point: POINT = std::mem::zeroed();
    if GetCursorPos(&mut point) != 0 {
        if let Some(hit) = bars
            .iter()
            .find(|(_, rect)| contains(rect, point.x, point.y))
        {
            return Some(*hit);
        }
    }
    bars.into_iter().next()
}

/// Whether a window is a gadget docked in the taskbar band rather than a shell
/// flyout that merely pokes into it.
///
/// `band` is the taskbar's top and bottom edge, `thickness` its height, `bar_left`
/// its left edge and `tray_left` the left edge of the notification area. A docked
/// gadget spans the band (so it is no taller than the band, give or take the pixel
/// or two a themed taskbar can add) and lies in the part of the band left of the
/// tray, where the next free slot is. Start, the tray overflow and the media card
/// are all much taller, so they never qualify however they are positioned.
fn docked_in_band(
    rect: &RECT,
    band: (i32, i32),
    thickness: i32,
    bar_left: i32,
    tray_left: i32,
) -> bool {
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width <= 0 || height <= 0 {
        return false;
    }
    if height > thickness + 4 {
        return false;
    }
    let middle = (rect.top + rect.bottom) / 2;
    if middle < band.0 || middle > band.1 {
        return false;
    }
    rect.left >= bar_left && rect.left < tray_left
}

/// Ask the window manager what is painted in the band, leftwards from the tray.
///
/// The window enumeration cannot answer this reliably: NetSpeedTray's gadget is a
/// normal, visible, clickable window that `EnumWindows` leaves out for minutes at a
/// time, which is how the readout ended up parked on top of it. `WindowFromPoint`
/// runs the same code the mouse does, so it sees what the user sees.
unsafe fn painted(
    tray_left: i32,
    band: (i32, i32),
    thickness: i32,
    bar_left: i32,
    exclude: HWND,
    host: HWND,
    bar: HWND,
) -> Slot {
    let middle = (band.0 + band.1) / 2;
    let floor = (tray_left - PROBE_SPAN).max(bar_left);
    let mut covered = false;
    let mut x = tray_left - 3;
    while x > floor {
        let hit = WindowFromPoint(POINT { x, y: middle });
        if !is_null(hit) && hit != exclude && hit != bar {
            let root = GetAncestor(hit, GA_ROOT);
            // Our own tooltip and menu are owned by the host window; the taskbar's
            // children (the tray, its buttons) belong to the band itself.
            let ours = !is_null(host) && GetParent(hit) == host;
            if !ours && !is_null(root) && root != bar {
                let mut rect: RECT = std::mem::zeroed();
                if GetWindowRect(hit, &mut rect) != 0
                    && docked_in_band(&rect, band, thickness, bar_left, tray_left)
                {
                    return Slot::Taken(rect.left);
                }
                // A flyout tall enough to reach this point hides whatever is under
                // it, so carry on looking but remember that the band is covered.
                covered = true;
            }
        }
        x -= PROBE_STEP;
    }
    if covered {
        Slot::Covered
    } else {
        Slot::Free
    }
}

/// Where the readout currently is, but only while that is a place in the band: a
/// window that has just been created sits at 0,0 and must not stay there.
unsafe fn current_in_band(exclude: HWND, bar: &RECT) -> Option<(i32, i32)> {
    if is_null(exclude) {
        return None;
    }
    let mut rect: RECT = std::mem::zeroed();
    if GetWindowRect(exclude, &mut rect) == 0 || rect.right <= rect.left || rect.bottom <= rect.top {
        return None;
    }
    let in_band = rect.left >= bar.left + 4 && rect.top >= bar.top && rect.bottom <= bar.bottom;
    if in_band {
        Some((rect.left, rect.top))
    } else {
        None
    }
}

/// The left edge the readout docks against: the gadget holding the slot, or the
/// tray when the slot reads free. A covered band is handled by staying put and
/// lands here only when there is no position in the band to stay at.
fn slot_anchor(slot: Slot, tray_left: i32) -> i32 {
    match slot {
        Slot::Taken(left) => left,
        Slot::Covered | Slot::Free => tray_left,
    }
}

/// Place a `w`x`h` widget next to the notification area, `gap` pixels away from it
/// and from any gadget already docked there. `exclude` is our own window and `host`
/// the window that owns our popups; neither counts as an obstacle. `preferred` is
/// the taskbar we are docked to now, kept while it still exists so the widget does
/// not hop between monitors.
pub unsafe fn place(
    w: i32,
    h: i32,
    gap: i32,
    exclude: HWND,
    host: HWND,
    preferred: HWND,
) -> Option<Placement> {
    let (taskbar, bar) = choose_bar(preferred)?;

    let bar_w = bar.right - bar.left;
    let bar_h = bar.bottom - bar.top;
    let horizontal = bar_w >= bar_h;

    // The notification area is a *child* of the taskbar, so it needs
    // FindWindowExW; FindWindowW only ever sees top-level windows.
    let tray_class = wide("TrayNotifyWnd");
    let tray = FindWindowExW(
        taskbar,
        std::ptr::null_mut(),
        tray_class.as_ptr(),
        std::ptr::null(),
    );
    let mut tray_rect: RECT = std::mem::zeroed();
    let anchored = !is_null(tray) && GetWindowRect(tray, &mut tray_rect) != 0;

    // If a shell ever hides that child, anchor near the far end of the band and
    // keep clear of the clock instead of sliding off screen.
    let (tray_left, tray_y) = if anchored {
        (tray_rect.left, tray_rect.top)
    } else if horizontal {
        (bar.right - bar_h * 3, bar.top)
    } else {
        (bar.left, bar.bottom - bar_w * 3)
    };

    // Only a horizontal band has a row of gadgets beside the tray, and only against
    // a real tray is there a slot to read.
    let slot = if horizontal && anchored {
        painted(
            tray_left,
            (bar.top, bar.bottom),
            bar_h,
            bar.left,
            exclude,
            host,
            taskbar,
        )
    } else {
        Slot::Free
    };

    // A covered band is the one case where the readout does not move at all, which
    // keeps its slot reserved for as long as the flyout is up; a band that reads
    // free hands the space back on this very pass.
    let stay = if slot == Slot::Covered {
        current_in_band(exclude, &bar)
    } else {
        None
    };
    let (x, y) = match stay {
        Some(position) => position,
        None if horizontal => (
            slot_anchor(slot, tray_left) - w - gap,
            bar.top + (bar_h - h).max(0) / 2,
        ),
        None => (bar.left + (bar_w - w).max(0) / 2, tray_y - h - gap),
    };

    // Never park the widget outside the band, even on an unusual shell.
    let left = bar.left + 4;
    let right = (bar.right - w - 4).max(left);
    let top = bar.top + 4;
    let bottom = (bar.bottom - h - 4).max(top);

    Some(Placement {
        taskbar,
        x: x.clamp(left, right),
        y: y.clamp(top, bottom),
        horizontal,
        thickness: if horizontal { bar_h } else { bar_w },
    })
}

#[cfg(test)]
mod tests {
    use super::{contains, docked_in_band, slot_anchor, wide, Slot};
    use crate::win32::RECT;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn wide_strings_are_nul_terminated() {
        let w = wide("USD");
        assert_eq!(w, vec![b'U' as u16, b'S' as u16, b'D' as u16, 0]);
    }

    #[test]
    fn a_bar_only_claims_its_own_pixels() {
        // Two taskbars side by side, each 1536x48, bottom edges aligned.
        let first = rect(0, 1032, 1536, 1080);
        let second = rect(1536, 1032, 3072, 1080);

        assert!(contains(&first, 0, 1032));
        assert!(contains(&first, 1535, 1079));
        assert!(!contains(&first, 1536, 1040));

        assert!(contains(&second, 1536, 1040));
        assert!(!contains(&second, 1535, 1040));
        assert!(!contains(&second, 1600, 1080));
    }

    // A 125 % taskbar band: y 1140..1200, tray starting at x 1580.
    const BAND: (i32, i32) = (1140, 1200);
    const THICKNESS: i32 = 60;
    const BAR_LEFT: i32 = 0;
    const TRAY_LEFT: i32 = 1580;

    #[test]
    fn a_gadget_in_the_band_takes_the_slot_to_its_left() {
        // NetSpeedTray's own window, as it is on a 125 % taskbar.
        let gadget = rect(1459, 1140, 1570, 1200);
        assert!(docked_in_band(
            &gadget,
            BAND,
            THICKNESS,
            BAR_LEFT,
            TRAY_LEFT
        ));
    }

    #[test]
    fn a_gadget_may_overhang_the_band_by_a_pixel() {
        // A themed taskbar can make a gadget two pixels taller than the band.
        assert!(docked_in_band(
            &rect(1459, 1138, 1570, 1202),
            BAND,
            THICKNESS,
            BAR_LEFT,
            TRAY_LEFT
        ));
        // Ten pixels is not rounding: that is a window of another size.
        assert!(!docked_in_band(
            &rect(1459, 1130, 1570, 1210),
            BAND,
            THICKNESS,
            BAR_LEFT,
            TRAY_LEFT
        ));
    }

    #[test]
    fn shell_flyouts_are_not_gadgets() {
        // The tray overflow sits on the band but reaches up the screen.
        let overflow = rect(1200, 800, 1580, 1200);
        assert!(!docked_in_band(
            &overflow,
            BAND,
            THICKNESS,
            BAR_LEFT,
            TRAY_LEFT
        ));
        // The media card and the volume flyout look the same from here.
        assert!(!docked_in_band(
            &rect(1400, 900, 1580, 1198),
            BAND,
            THICKNESS,
            BAR_LEFT,
            TRAY_LEFT
        ));
    }

    #[test]
    fn only_windows_left_of_the_tray_take_the_slot() {
        // The tray itself and anything inside it are not obstacles to its left.
        assert!(!docked_in_band(
            &rect(1580, 1140, 1920, 1200),
            BAND,
            THICKNESS,
            BAR_LEFT,
            TRAY_LEFT
        ));
        // Something starting exactly at the tray's left edge owns the slot.
        assert!(docked_in_band(
            &rect(1580 - 1, 1140, 1580, 1200),
            BAND,
            THICKNESS,
            BAR_LEFT,
            TRAY_LEFT
        ));
    }

    #[test]
    fn a_window_outside_the_band_is_not_a_gadget() {
        // The same size, but floating above the taskbar.
        assert!(!docked_in_band(
            &rect(1459, 1140, 1570, 1200),
            (1000, 1060),
            THICKNESS,
            BAR_LEFT,
            TRAY_LEFT
        ));
    }

    #[test]
    fn a_taken_slot_anchors_on_the_gadget_and_a_free_one_on_the_tray() {
        assert_eq!(slot_anchor(Slot::Taken(1459), 1580), 1459);
        assert_eq!(slot_anchor(Slot::Free, 1580), 1580);
        // Only reached when there is no position in the band to stay at.
        assert_eq!(slot_anchor(Slot::Covered, 1580), 1580);
    }
}
