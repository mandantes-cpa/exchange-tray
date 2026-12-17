//! The app's own windows: Settings, the currency picker and the small prompt.
//!
//! Everything here draws with the Windows design guidelines: one font and a
//! small type ramp, two corner sizes, a 4 px space grid, one accent colour for
//! the primary action, the on state and the selected row, and a focus colour
//! that stays visible on each theme's surfaces.

pub mod controls;
pub mod gfx;
pub mod picker;
pub mod prompt;
pub mod settings;
pub mod theme;
