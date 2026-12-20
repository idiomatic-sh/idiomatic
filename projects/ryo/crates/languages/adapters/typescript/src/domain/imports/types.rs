//! Plain data types for `imports` with no inherent impl.

use ryo_language::Symbol;

/// Module source symbol resolved from an import declaration, `import(..)`, or `require(..)`, or absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TypeScriptImportSource {
    /// Interned module source symbol.
    Present(Symbol),
    /// The node is not an import with a source specifier.
    Absent,
}

impl From<Option<Symbol>> for TypeScriptImportSource {
    fn from(value: Option<Symbol>) -> Self {
        match value {
            Some(symbol) => Self::Present(symbol),
            None => Self::Absent,
        }
    }
}

impl From<TypeScriptImportSource> for Option<Symbol> {
    fn from(value: TypeScriptImportSource) -> Self {
        match value {
            TypeScriptImportSource::Present(symbol) => Some(symbol),
            TypeScriptImportSource::Absent => None,
        }
    }
}
