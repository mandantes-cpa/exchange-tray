//! Colour tokens, the type ramp and the design-pixel scale, in one place.

use crate::win32::*;

fn rgb(r: u32, g: u32, b: u32) -> COLORREF {
    r | (g << 8) | (b << 16)
}

/// Design pixels (96 dpi) to device pixels, rounded.
pub fn scale(px: i32, dpi: u32) -> i32 {
    (px * dpi as i32 + 48) / 96
}

/// The colour roles of the window. Dark and light sets live side by side, so
/// every surface and mark in the app comes from one of these names.
#[derive(Clone, Copy)]
pub struct Theme {
    pub window: COLORREF,
    pub card: COLORREF,
    pub card_line: COLORREF,
    pub control: COLORREF,
    pub control_hover: COLORREF,
    pub control_pressed: COLORREF,
    pub control_line: COLORREF,
    pub text: COLORREF,
    pub text_secondary: COLORREF,
    pub text_disabled: COLORREF,
    pub accent: COLORREF,
    pub accent_hover: COLORREF,
    pub accent_pressed: COLORREF,
    pub on_accent: COLORREF,
    pub row_hover: COLORREF,
    pub row_selected: COLORREF,
    pub focus: COLORREF,
    pub ok: COLORREF,
    pub problem: COLORREF,
}

impl Theme {
    pub fn of(dark: bool) -> Theme {
        if dark {
            // The Wise dark set: obsidian page, charcoal cards, white text,
            // one lime action button with forest-green text on it.
            Theme {
                window: rgb(14, 15, 12),        // #0E0F0C
                card: rgb(26, 28, 24),          // #1A1C18
                card_line: rgb(46, 49, 43),     // #2E312B
                control: rgb(26, 28, 24),       // #1A1C18
                control_hover: rgb(35, 38, 32),
                control_pressed: rgb(20, 22, 18),
                control_line: rgb(46, 49, 43),  // #2E312B
                text: rgb(255, 255, 255),       // #FFFFFF
                text_secondary: rgb(168, 171, 166), // #A8ABA6
                text_disabled: rgb(110, 114, 106),
                accent: rgb(159, 232, 112),     // #9FE870
                accent_hover: rgb(178, 238, 139),
                accent_pressed: rgb(140, 217, 94),
                on_accent: rgb(22, 51, 0),      // #163300
                row_hover: rgb(35, 38, 32),
                row_selected: rgb(43, 47, 40),
                focus: rgb(159, 232, 112),      // #9FE870
                ok: rgb(159, 232, 112),         // #9FE870
                problem: rgb(255, 138, 138),
            }
        } else {
            // The Wise light set: the same lime button and forest-green text,
            // with #0E0F0C as the main text colour.
            Theme {
                window: rgb(255, 255, 255),
                card: rgb(246, 247, 244),
                card_line: rgb(226, 228, 222),
                control: rgb(242, 244, 239),
                control_hover: rgb(233, 236, 229),
                control_pressed: rgb(223, 227, 218),
                control_line: rgb(213, 217, 208),
                text: rgb(14, 15, 12),          // #0E0F0C
                text_secondary: rgb(69, 71, 69),
                text_disabled: rgb(140, 144, 136),
                accent: rgb(159, 232, 112),     // #9FE870
                accent_hover: rgb(178, 238, 139),
                accent_pressed: rgb(140, 217, 94),
                on_accent: rgb(22, 51, 0),      // #163300
                row_hover: rgb(236, 239, 233),
                row_selected: rgb(230, 234, 226),
                focus: rgb(14, 15, 12),         // #0E0F0C
                ok: rgb(22, 107, 0),
                problem: rgb(179, 38, 30),
            }
        }
    }
}

/// One face and the weight to ask GDI for. The Segoe UI Variable semibold
/// instances are separate families, so they are asked for at normal weight;
/// plain Segoe UI picks its semibold face from the weight.
#[derive(Clone, Copy)]
struct Face {
    name: &'static str,
    weight: u32,
}

/// Whether Windows has a font family with this exact name.
unsafe fn has_face(name: &str) -> bool {
    let dc = CreateCompatibleDC(std::ptr::null_mut());
    if dc.is_null() {
        return false;
    }
    let wide = crate::widget::wide(name);
    let font = CreateFontW(
        -12,
        0,
        0,
        0,
        FW_NORMAL as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_TT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        CLEARTYPE_QUALITY,
        DEFAULT_PITCH | FF_DONTCARE,
        wide.as_ptr(),
    );
    if font.is_null() {
        DeleteDC(dc);
        return false;
    }
    let old = SelectObject(dc, font as HGDIOBJ);
    let mut buffer = [0u16; 64];
    let length = GetTextFaceW(dc, buffer.len() as i32, buffer.as_mut_ptr());
    SelectObject(dc, old);
    DeleteObject(font as HGDIOBJ);
    DeleteDC(dc);
    if length <= 1 {
        return false;
    }
    let found = String::from_utf16_lossy(&buffer[..(length as usize - 1).min(buffer.len())]);
    found.eq_ignore_ascii_case(name)
}

/// The Windows font stack: Segoe UI Variable with the optical face for each
/// size (Small for captions, Text for body and section headers, Display for the
/// title), then plain Segoe UI on systems without the variable family. Returns
/// the title, the semibold text, the regular text and the caption face.
unsafe fn stack() -> (Face, Face, Face, Face) {
    let normal = |name: &'static str| Face {
        name,
        weight: FW_NORMAL,
    };
    let semibold = |name: &'static str| Face {
        name,
        weight: FW_SEMIBOLD,
    };
    let variable_display = has_face("Segoe UI Variable Display");
    let variable_text = has_face("Segoe UI Variable Text");
    let variable_small = has_face("Segoe UI Variable Small");

    let title = if variable_display && has_face("Segoe UI Variable Display Semibold") {
        normal("Segoe UI Variable Display Semibold")
    } else if variable_display {
        semibold("Segoe UI Variable Display")
    } else {
        semibold("Segoe UI")
    };
    let strong = if variable_text && has_face("Segoe UI Variable Text Semibold") {
        normal("Segoe UI Variable Text Semibold")
    } else if variable_text {
        semibold("Segoe UI Variable Text")
    } else {
        semibold("Segoe UI")
    };
    let body = if variable_text {
        normal("Segoe UI Variable Text")
    } else {
        normal("Segoe UI")
    };
    let caption = if variable_small {
        normal("Segoe UI Variable Small")
    } else if variable_text {
        normal("Segoe UI Variable Text")
    } else {
        normal("Segoe UI")
    };
    (title, strong, body, caption)
}

/// A font at a size in effective pixels, with ClearType smoothing.
unsafe fn px_font(px: i32, dpi: u32, face: Face) -> HFONT {
    let height = -scale(px, dpi);
    let name = crate::widget::wide(face.name);
    CreateFontW(
        height,
        0,
        0,
        0,
        face.weight as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_TT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        CLEARTYPE_QUALITY,
        DEFAULT_PITCH | FF_DONTCARE,
        name.as_ptr(),
    )
}

/// The Windows type ramp as this app uses it: 20/28 display semibold title,
/// 14/20 text semibold section headers and strong labels, 14/20 text regular
/// body, 12/16 small regular captions. Segoe UI Variable gives each size its
/// optical face; plain Segoe UI is the fallback.
#[derive(Clone, Copy)]
pub struct Fonts {
    pub title: HFONT,
    pub header: HFONT,
    pub body: HFONT,
    pub body_strong: HFONT,
    pub caption: HFONT,
    /// The taskbar readout's own face, for the preview.
    pub preview: HFONT,
}

impl Fonts {
    pub unsafe fn new(dpi: u32) -> Fonts {
        let (title, strong, body, caption) = stack();
        Fonts {
            title: px_font(20, dpi, title),
            header: px_font(14, dpi, strong),
            body: px_font(14, dpi, body),
            body_strong: px_font(14, dpi, strong),
            caption: px_font(12, dpi, caption),
            preview: crate::win::make_widget_font(dpi),
        }
    }

    pub unsafe fn free(self) {
        for font in [
            self.title,
            self.header,
            self.body,
            self.body_strong,
            self.caption,
            self.preview,
        ] {
            if !font.is_null() {
                DeleteObject(font as HGDIOBJ);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{scale, Theme};

    #[test]
    fn the_scale_stays_on_the_design_pixels() {
        assert_eq!(scale(24, 96), 24);
        assert_eq!(scale(24, 120), 30);
        assert_eq!(scale(24, 144), 36);
        assert_eq!(scale(24, 192), 48);
        // Every length used by the windows sits on the 4 px grid.
        for px in [
            4, 8, 12, 16, 20, 24, 28, 32, 36, 40, 44, 48, 64, 72, 96, 104, 132, 352, 520,
        ] {
            assert_eq!(px % 4, 0, "{px} is not on the 4 px grid");
        }
    }

    #[test]
    fn the_token_set_flips_with_the_theme() {
        let dark = Theme::of(true);
        let light = Theme::of(false);
        assert_ne!(dark.window, light.window);
        // The lime button and its text are the same in both themes.
        assert_eq!(dark.accent, light.accent);
        assert_eq!(dark.on_accent, light.on_accent);
        // The window and the card are two different layers in both themes.
        assert_ne!(dark.window, dark.card);
        assert_ne!(light.window, light.card);
        // The accent carries its own text colour.
        assert_ne!(dark.on_accent, dark.accent);
        assert_ne!(light.on_accent, light.accent);
        // Focus is lime on dark and ink on light, so both rings stand out.
        assert_eq!(dark.focus, dark.accent);
        assert_eq!(light.focus, light.text);
        assert_ne!(dark.row_hover, dark.card);
        assert_ne!(light.row_hover, light.card);
    }

    #[test]
    fn the_dark_set_is_the_wise_palette() {
        let dark = Theme::of(true);
        let rgb = super::rgb;
        assert_eq!(dark.window, rgb(14, 15, 12));
        assert_eq!(dark.card, rgb(26, 28, 24));
        assert_eq!(dark.card_line, rgb(46, 49, 43));
        assert_eq!(dark.control_line, rgb(46, 49, 43));
        assert_eq!(dark.text, rgb(255, 255, 255));
        assert_eq!(dark.text_secondary, rgb(168, 171, 166));
        assert_eq!(dark.accent, rgb(159, 232, 112));
        assert_eq!(dark.on_accent, rgb(22, 51, 0));
        // Light mode uses the same near-black for its main text.
        assert_eq!(Theme::of(false).text, rgb(14, 15, 12));
    }
}
