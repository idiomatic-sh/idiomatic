//! Closed const-matching helper types used by the `kinds!` vocabulary numbering macro.

/// Closed const-matching probe slot avoiding bare `Option` in `kinds!` discriminant resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KindProbe<T> {
    /// Discriminant resolved to a concrete variant.
    Present(T),
    /// Discriminant lies beyond the enum's contiguous variant range.
    OutOfRange,
}
