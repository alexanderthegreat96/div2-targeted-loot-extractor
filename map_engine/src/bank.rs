//! Dimensions of the icon template bank. `build.rs` writes the bank and the engine reads it, so
//! both include this file. It must not depend on the rest of the crate.

/// Every icon is drawn at each of these sizes, in the middle of a SIDE x SIDE template.
pub const SIZES: [u32; 7] = [32, 34, 36, 38, 40, 42, 44];
pub const SIDE: usize = 40;
/// Side of the extra template that is cropped to the glyph, for matching at unknown size.
pub const TIGHT: usize = 20;
