//! Syntax element vocabulary codes and parser acceptance verdicts.

use ryo_table::table::types::Count;

/// Native representation of child ordinals across the four-byte range.
type ChildOrdinalStorage = u32;
/// Packed grammar word storing kind, field, and scalar property codes.
type GrammarWord = u16;

/// Zero-based position of an element among its parent's children.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChildOrdinal(pub ChildOrdinalStorage);

impl From<u32> for ChildOrdinal {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<ChildOrdinal> for u32 {
    fn from(value: ChildOrdinal) -> Self {
        value.0
    }
}

/// Grammar code naming the field an element fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FieldCode(pub GrammarWord);

impl FieldCode {
    /// A field absent from the grammar.
    pub const NO_FIELD: Self = Self(0);
}

impl From<u16> for FieldCode {
    fn from(value: u16) -> Self {
        Self(value)
    }
}

impl From<FieldCode> for u16 {
    fn from(value: FieldCode) -> Self {
        value.0
    }
}

/// Numeric grammar kind of a node or token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KindBits(pub GrammarWord);

impl KindBits {
    /// Zero grammar kind code.
    pub const ZERO: Self = Self(0);
    /// Maximum parser vocabulary budget.
    pub const KIND_LIMIT: Count = Count(1024);
}

impl From<u16> for KindBits {
    fn from(value: u16) -> Self {
        Self(value)
    }
}

impl From<KindBits> for u16 {
    fn from(value: KindBits) -> Self {
        value.0
    }
}

/// Parser vocabulary code for a scalar node property.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PropertyId(pub GrammarWord);

impl From<u16> for PropertyId {
    fn from(value: u16) -> Self {
        Self(value)
    }
}

impl From<PropertyId> for u16 {
    fn from(value: PropertyId) -> Self {
        value.0
    }
}

/// Parser verdict for a parsed file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SyntaxAcceptance {
    /// The parser accepted the input.
    Accepted,
    /// The parser refused the input.
    Rejected,
    /// The parser supplied no verdict.
    Undetermined,
}
