//! Nominal lookup outcomes for Rust syntax navigation.

use crate::domain::spelling::types::RustSpelling;
use ryo_language::Position;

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
    Found(RustSpelling),
    /// The node carries no token symbol.
    Absent,
}

impl From<Option<RustSpelling>> for FoundSymbol {
    fn from(value: Option<RustSpelling>) -> Self {
        match value {
            Some(symbol) => Self::Found(symbol),
            None => Self::Absent,
        }
    }
}

impl From<FoundSymbol> for Option<RustSpelling> {
    fn from(value: FoundSymbol) -> Self {
        match value {
            FoundSymbol::Found(symbol) => Some(symbol),
            FoundSymbol::Absent => None,
        }
    }
}
