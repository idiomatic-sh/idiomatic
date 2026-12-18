//! Data exchanged by the fact and word projection passes.
use crate::screen::concepts::compile::types::{
    FactScalarTest, PatternSlot, Polarity, WitnessProgram,
};
use ryo_relations::catalog::types::Relation;
use ryo_table::table::schema::ColumnNumber;
#[derive(Clone, Copy)]
/// Constraint applied to the rows of a node domain.
pub(super) enum NodeDomainPredicate {
    /// Retain every key.
    All,
    /// Compare a typed field.
    Scalar(ColumnNumber, FactScalarTest),
    /// Check a dictionary field.
    Pattern(ColumnNumber, PatternSlot, Polarity),
}
/// Result of requesting a filled relation.
pub(super) enum CachedFactReader<R> {
    /// No rows.
    Empty,
    /// Complete reader.
    Rows(R),
    /// Unavailable relation.
    Unknown,
}
/// Pair a projected relation with its node key.
pub(super) struct ProjectedFactKey {
    /// Projected relation.
    pub(super) relation: Relation,
    /// Node identity column.
    pub(super) key_col: ColumnNumber,
}
#[derive(Clone, Copy, PartialEq, Eq)]
/// Result of inserting into the seen set.
pub(super) enum SeenMark {
    /// First occurrence.
    Fresh,
    /// Already tested.
    Duplicate,
    /// Identifier exceeds the bounded set.
    OutOfRange,
}
#[derive(Clone, Copy)]
/// Inputs shared by projected and stored words.
pub(super) struct FactWordTarget<'a> {
    /// Compiled instructions.
    pub(super) program: &'a WitnessProgram,
    /// Selected pattern ordinal.
    pub(super) pattern: PatternSlot,
    /// Relation being read.
    pub(super) relation: Relation,
    /// Word column.
    pub(super) column: ColumnNumber,
}
#[derive(Clone, Copy, PartialEq, Eq)]
/// How much of a column to retain.
pub(super) enum ScanPolicy {
    /// Stop after the first hit.
    First,
    /// Collect every distinct identifier.
    Complete,
    /// Scan without retaining words.
    Direct,
}
