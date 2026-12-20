//! Nominal lookup outcomes for Rust syntax navigation.

use ryo_language::Position;
use ryo_language::Symbol;

/// Result of locating a single syntax element position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FoundPosition {
    /// Located at this preorder position.
    Found(Position),
    /// No matching element exists.
    Absent,
}

impl From<Option<Position>> for FoundPosition {
    fn from(value: Option<Position>) -> Self {
        match value {
            Some(position) => Self::Found(position),
            None => Self::Absent,
        }
    }
}

impl From<FoundPosition> for Option<Position> {
    fn from(value: FoundPosition) -> Self {
        match value {
            FoundPosition::Found(position) => Some(position),
            FoundPosition::Absent => None,
        }
    }
}

/// Result of reading the token symbol of a name node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FoundSymbol {
    /// Located this interned token symbol.
    Found(Symbol),
    /// The node carries no token symbol.
    Absent,
}

impl From<Option<Symbol>> for FoundSymbol {
    fn from(value: Option<Symbol>) -> Self {
        match value {
            Some(symbol) => Self::Found(symbol),
            None => Self::Absent,
        }
    }
}

impl From<FoundSymbol> for Option<Symbol> {
    fn from(value: FoundSymbol) -> Self {
        match value {
            FoundSymbol::Found(symbol) => Some(symbol),
            FoundSymbol::Absent => None,
        }
    }
}
