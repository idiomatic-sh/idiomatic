//! Borrowed UTF-8 symbol text outcome.

use ryo_relations::table::types::NameText;

/// Outcome of borrowing the UTF-8 text of a source span or symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolText<'a> {
    /// Valid UTF-8 spelling borrowed from validated source bytes.
    Text(NameText<'a>),
    /// No byte slice exists for this span or handle.
    NoBytes,
    /// Underlying bytes exist but are not valid UTF-8.
    NotUtf8,
}
