//! Sort operands resolved once for a pair of distinct input words.
use crate::compare::types::WholeNumber;

/// Decoded spelling used by natural-order comparisons.
#[derive(PartialEq, Eq)]
pub(super) struct SortText(pub Box<str>);

/// Owned spelling before selecting byte or natural ordering.
pub(super) struct ResolvedBytes(pub Vec<u8>);

/// Raw spelling used by lexical byte order, including invalid UTF-8.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct SortBytes(pub Box<[u8]>);

/// One cached operand in the declared mode of a sort column.
pub(super) enum Key {
    /// Missing value, ordered before all present operands.
    Null,
    /// Signed whole-number order.
    Number(WholeNumber),
    /// Exact lexical byte order.
    Text(SortBytes),
    /// Natural character and decimal-run order.
    Natural(SortText),
    /// Lowercase natural order, with original-case ties for identical folded spellings.
    Folded {
        /// Lowercase spelling.
        lower: SortText,
        /// Original spelling used for case ties.
        original: SortText,
    },
}
