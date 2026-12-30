//! Nominal canonical encoding atom types and unified worklist state for Stage-1 `MatchPlan` trees.

use ryo_plan::pattern_plan::types::{
    BoundInstructionSelector, BoundPathQuery, CaptureMode, EmissionPolicy, MatchClause,
    MatchCondition, MatchExtent, MatchPlan, MatchValue, OrBranches, Series, StructuralEdge,
    StructuralMatch, StructuralTest, WrapperBranch,
};
use ryo_relations::description::types::WordText;

mod conversions;

/// Nominal single unsigned byte written verbatim to a canonical digest stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CanonicalByte(pub(crate) u8);

/// Nominal unsigned 16-bit integer written in canonical little-endian order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CanonicalU16(pub(crate) u16);

/// Nominal unsigned 32-bit integer written in canonical little-endian order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CanonicalU32(pub(crate) u32);

/// Nominal unsigned 64-bit integer written in canonical little-endian order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CanonicalU64(pub(crate) u64);

/// Nominal signed 64-bit integer written in canonical little-endian order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CanonicalI64(pub(crate) i64);

/// Nominal platform-width length converted to canonical 8-byte little-endian `u64`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CanonicalCount(pub(crate) usize);

/// Nominal borrowed byte slice written with an 8-byte little-endian length prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CanonicalBytes<'a>(pub(crate) &'a [u8]);

/// Nominal borrowed UTF-8 string written with an 8-byte little-endian byte length prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CanonicalText<'a>(pub(crate) &'a str);

/// One typed fixed-width little-endian atom emitted by canonical IR conversions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CanonicalAtom<'a> {
    /// One raw unsigned 8-bit byte or explicit enum discriminant.
    Byte(CanonicalByte),
    /// One canonical little-endian `u16`.
    U16(CanonicalU16),
    /// One canonical little-endian `u32`.
    U32(CanonicalU32),
    /// One canonical little-endian `u64`.
    U64(CanonicalU64),
    /// One canonical little-endian `i64`.
    I64(CanonicalI64),
    /// One length-prefixed UTF-8 string slice.
    Text(CanonicalText<'a>),
}

/// Ordered sequence of canonical little-endian atoms converted from an IR structure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CanonicalAtomStream<'a>(pub(crate) Vec<CanonicalAtom<'a>>);

/// Explicit worklist item for single-pass zero-suballocation canonical `MatchPlan` traversal.
pub(crate) enum MatchWork<'a> {
    /// Emit one single pre-built atom (e.g., operator discriminant between operands).
    Atom(CanonicalAtom<'a>),
    /// Schedule one [`MatchPlan`] root.
    Plan(&'a MatchPlan),
    /// Schedule one [`MatchClause`].
    Clause(&'a MatchClause),
    /// Schedule one [`StructuralMatch`] node.
    Node(&'a StructuralMatch),
    /// Emit one [`StructuralTest`].
    Test(&'a StructuralTest),
    /// Emit one [`StructuralEdge`] header and schedule its branches and target.
    Edge(&'a StructuralEdge),
    /// Emit one [`WrapperBranch`] header and schedule its tests.
    Branch(&'a WrapperBranch),
    /// Emit one [`CaptureMode`].
    Capture(CaptureMode),
    /// Emit one [`MatchExtent`].
    Extent(MatchExtent),
    /// Schedule one [`MatchCondition`].
    Condition(&'a MatchCondition),
    /// Schedule one [`OrBranches`] group.
    OrGroup(&'a OrBranches),
    /// Schedule one slice of [`MatchCondition`]s as a length-prefixed list.
    CondList(&'a [MatchCondition]),
    /// Emit one [`EmissionPolicy`].
    Policy(&'a EmissionPolicy),
    /// Step one [`MatchValue`] expression.
    Value(&'a MatchValue),
    /// Step one [`Series`] expression.
    Series(&'a Series),
    /// Emit one [`BoundPathQuery`].
    Path(&'a BoundPathQuery),
    /// Emit one [`BoundInstructionSelector`].
    Selector(&'a BoundInstructionSelector),
    /// Emit one length-prefixed [`WordText`] row.
    WordRow(&'a [WordText]),
}

/// Reusable single-allocation buffer and worklist stack for canonical Stage-1 encoding.
pub(crate) struct MatchWorkBuf<'a> {
    /// Accumulated canonical atom stream.
    pub(crate) out: Vec<CanonicalAtom<'a>>,
    /// Explicit LIFO traversal stack.
    pub(crate) stack: Vec<MatchWork<'a>>,
}
