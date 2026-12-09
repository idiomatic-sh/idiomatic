//! Data contract distinguishing literal and row-dependent pattern bindings.

/// A bad pattern can first be discovered while reading a row.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PatternBinding {
    /// Static text is compiled during preparation.
    Literal,
    /// A row supplies the text to be compiled.
    PerRow,
}
