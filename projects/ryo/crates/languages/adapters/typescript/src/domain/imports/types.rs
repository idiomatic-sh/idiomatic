//! Plain data types for `imports` with no inherent impl.

use ryo_language::Symbol;

/// Module source symbol resolved from an import declaration, `import(..)`, or `require(..)`, or absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImportSource {
    /// Interned module source symbol.
    Present(Symbol),
    /// The node is not an import with a source specifier.
    Absent,
}

impl From<Option<Symbol>> for ImportSource {
    fn from(value: Option<Symbol>) -> Self {
        match value {
            Some(symbol) => Self::Present(symbol),
            None => Self::Absent,
        }
    }
}

impl From<ImportSource> for Option<Symbol> {
    fn from(value: ImportSource) -> Self {
        match value {
            ImportSource::Present(symbol) => Some(symbol),
            ImportSource::Absent => None,
        }
    }
}
