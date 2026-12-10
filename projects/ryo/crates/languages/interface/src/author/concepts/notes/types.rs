//! Types reporting whether per-file note words were recorded.

/// Whether a reader has noted any words while reading the current file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Noted {
    /// At least one word has been noted.
    Words,
    /// No words have been noted.
    Nothing,
}
