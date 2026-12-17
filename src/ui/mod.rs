//! The app's own windows: Settings, the currency picker and the small prompt.
//!
//! Everything here draws with the Windows design guidelines: one font and a
//! small type ramp, two corner sizes, a 4 px space grid, one accent colour for
//! the primary action, the on state and the selected row, and a focus colour
//! that stays visible on each theme's surfaces.
//!
//! Two drawing rules keep small marks consistent. A lone symbol glyph (a math
//! sign or a standalone arrow) goes through `controls::draw_symbol`, which
//! applies the optical lift those font glyphs need. Anything that previews the
//! tray label goes through `gfx::draw_tray_label`, so its trend arrow matches
//! the real tray arrow in size and alignment.

pub mod controls;
pub mod gfx;
pub mod picker;
pub mod prompt;
pub mod settings;
pub mod theme;
