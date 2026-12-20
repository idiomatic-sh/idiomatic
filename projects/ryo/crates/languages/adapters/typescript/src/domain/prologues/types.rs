//! Plain data types for `prologues` with no inherent impl.

use ryo_language::Symbol;

/// Interned text of a prologue directive, or absent when a statement is not a prologue directive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PrologueDirective {
    /// Interned text of the directive literal.
    Present(Symbol),
    /// Statement is not a prologue directive.
    Absent,
}

impl From<Option<Symbol>> for PrologueDirective {
    fn from(value: Option<Symbol>) -> Self {
        match value {
            Some(symbol) => Self::Present(symbol),
            None => Self::Absent,
        }
    }
}

impl From<PrologueDirective> for Option<Symbol> {
    fn from(value: PrologueDirective) -> Self {
        match value {
            PrologueDirective::Present(symbol) => Some(symbol),
            PrologueDirective::Absent => None,
        }
    }
}
