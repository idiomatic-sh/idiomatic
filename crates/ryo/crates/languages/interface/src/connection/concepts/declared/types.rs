//! Sealed marker trait implemented by the `reads!` macro.

/// Marker implemented by `reads!` for every declared manifest reader item.
pub trait Manifest {}
