//! Single-argument frame transitions for iterative `Clone` and `Drop` on recursive `pattern_plan` types.

use crate::pattern_plan::types::{
    EdgeKey, EdgePath, MatchValue, Navigation, Seal, Series, StructuralMatch,
};
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;
use std::mem;

/// Non-recursive metadata of one `StructuralEdge` preserved across iterative cloning.
pub(in crate::pattern_plan) struct MatchEdgeHeader {
    /// Navigation axis.
    pub(in crate::pattern_plan) navigation: Navigation,
    /// Path specification.
    pub(in crate::pattern_plan) through: EdgePath,
    /// Quantifier seal.
    pub(in crate::pattern_plan) seal: Seal,
    /// Optional inferred equality key.
    pub(in crate::pattern_plan) key: EdgeKey,
}

/// Deferred assembly frame for iterative `StructuralMatch::clone`.
pub(in crate::pattern_plan) struct MatchBuildFrame {
    /// Cloned non-recursive shell of the `StructuralMatch`.
    pub(in crate::pattern_plan) shell: StructuralMatch,
    /// Cloned non-recursive headers of outgoing edges.
    pub(in crate::pattern_plan) edge_headers: Vec<MatchEdgeHeader>,
}

impl From<&StructuralMatch> for MatchBuildFrame {
    fn from(shape: &StructuralMatch) -> Self {
        let edge_headers = shape
            .edges
            .iter()
            .map(|edge| MatchEdgeHeader {
                navigation: edge.navigation,
                through: edge.through.clone(),
                seal: edge.seal,
                key: edge.key,
            })
            .collect();
        Self {
            shell: StructuralMatch {
                element: shape.element,
                kinds: Vec::from(shape.kinds.as_slice()),
                line_spatial: shape.line_spatial.clone(),
                tests: Vec::from(shape.tests.as_slice()),
                edges: Vec::with_capacity(shape.edges.len()),
                capture: shape.capture,
            },
            edge_headers,
        }
    }
}

/// Unary `MatchValue` constructor deferred on the clone worklist.
pub(in crate::pattern_plan) enum UnaryValFrame {
    /// `MatchValue::StripPrefix`.
    StripPrefix(WordText),
    /// `MatchValue::StripSuffix`.
    StripSuffix(WordText),
    /// `MatchValue::Lower`.
    Lower,
    /// `MatchValue::NaturalKey`.
    NaturalKey,
    /// `MatchValue::CharLen`.
    CharLen,
    /// `MatchValue::CountMatches`.
    CountMatches(WordText),
    /// `MatchValue::DistinctMatches`.
    DistinctMatches(WordText),
    /// `MatchValue::FirstInFile`.
    FirstInFile,
    /// `MatchValue::PrevInFile`.
    PrevInFile,
    /// `MatchValue::PriorCountInFile`.
    PriorCountInFile,
    /// `MatchValue::CountInFile`.
    CountInFile,
}

/// Binary `MatchValue` constructor deferred on the clone worklist.
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) enum BinaryValFrame {
    /// `MatchValue::Concat`.
    Concat,
    /// `MatchValue::Add`.
    Add,
    /// `MatchValue::Subtract`.
    Subtract,
}

/// Wrapper converting a cloned `Series` into a `MatchValue`.
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) enum SeriesWrapFrame {
    /// `MatchValue::Maximum`.
    Maximum,
    /// `MatchValue::DistinctCount`.
    DistinctCount,
}

/// Binary `Series` constructor deferred on the clone worklist.
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) enum BinarySeriesFrame {
    /// `Series::Difference`.
    Difference,
    /// `Series::PriorMax`.
    PriorMax,
}

/// Single-argument input for wrapping one cloned `MatchValue` with a `UnaryValFrame`.
pub(in crate::pattern_plan) struct UnaryValBuild {
    /// Unary operator kind.
    pub(in crate::pattern_plan) op: UnaryValFrame,
    /// Cloned inner operand.
    pub(in crate::pattern_plan) inner: MatchValue,
}

impl From<UnaryValBuild> for MatchValue {
    fn from(build: UnaryValBuild) -> Self {
        match build.op {
            UnaryValFrame::StripPrefix(word) => Self::StripPrefix(Box::new(build.inner), word),
            UnaryValFrame::StripSuffix(word) => Self::StripSuffix(Box::new(build.inner), word),
            UnaryValFrame::Lower => Self::Lower(Box::new(build.inner)),
            UnaryValFrame::NaturalKey => Self::NaturalKey(Box::new(build.inner)),
            UnaryValFrame::CharLen => Self::CharLen(Box::new(build.inner)),
            UnaryValFrame::CountMatches(word) => Self::CountMatches(Box::new(build.inner), word),
            UnaryValFrame::DistinctMatches(word) => {
                Self::DistinctMatches(Box::new(build.inner), word)
            }
            UnaryValFrame::FirstInFile => Self::FirstInFile(Box::new(build.inner)),
            UnaryValFrame::PrevInFile => Self::PrevInFile(Box::new(build.inner)),
            UnaryValFrame::PriorCountInFile => Self::PriorCountInFile(Box::new(build.inner)),
            UnaryValFrame::CountInFile => Self::CountInFile(Box::new(build.inner)),
        }
    }
}

/// Classification of one `MatchValue` node during iterative cloning.
pub(in crate::pattern_plan) enum MatchValueCloneStep<'a> {
    /// Leaf node cloned directly.
    Leaf(MatchValue),
    /// Unary node deferring a wrapper and visiting one child.
    Unary(UnaryValFrame, &'a MatchValue),
    /// Binary node deferring an operator and visiting left and right children.
    Binary(BinaryValFrame, &'a MatchValue, &'a MatchValue),
    /// Tuple node deferring element count and visiting items.
    Tuple(usize, &'a [MatchValue]),
    /// Aggregate node deferring a wrapper and visiting one `Series`.
    SeriesWrap(SeriesWrapFrame, &'a Series),
}

impl<'a> From<&'a MatchValue> for MatchValueCloneStep<'a> {
    fn from(val: &'a MatchValue) -> Self {
        match val {
            MatchValue::Path(query) => Self::Leaf(MatchValue::Path(query.clone())),
            MatchValue::Bytes(word) => Self::Leaf(MatchValue::Bytes(word.clone())),
            MatchValue::ByteSet(set) => Self::Leaf(MatchValue::ByteSet(set.clone())),
            MatchValue::TupleSet(set) => Self::Leaf(MatchValue::TupleSet(set.clone())),
            MatchValue::Number(num) => Self::Leaf(MatchValue::Number(*num)),
            MatchValue::Read(slot, prop) => Self::Leaf(MatchValue::Read(*slot, *prop)),
            MatchValue::Between(lhs, rhs) => Self::Leaf(MatchValue::Between(*lhs, *rhs)),
            MatchValue::LeadingGap(slot) => Self::Leaf(MatchValue::LeadingGap(*slot)),
            MatchValue::TrailingGap(slot) => Self::Leaf(MatchValue::TrailingGap(*slot)),
            MatchValue::AncestorCount(slot, kinds) => Self::Leaf(MatchValue::AncestorCount(
                *slot,
                Vec::from(kinds.as_slice()),
            )),
            MatchValue::ChildCount(slot, kinds) => {
                Self::Leaf(MatchValue::ChildCount(*slot, Vec::from(kinds.as_slice())))
            }
            MatchValue::Tuple(items) => Self::Tuple(items.len(), items.as_slice()),
            MatchValue::StripPrefix(inner, word) => {
                Self::Unary(UnaryValFrame::StripPrefix(word.clone()), inner)
            }
            MatchValue::StripSuffix(inner, word) => {
                Self::Unary(UnaryValFrame::StripSuffix(word.clone()), inner)
            }
            MatchValue::Lower(inner) => Self::Unary(UnaryValFrame::Lower, inner),
            MatchValue::NaturalKey(inner) => Self::Unary(UnaryValFrame::NaturalKey, inner),
            MatchValue::CharLen(inner) => Self::Unary(UnaryValFrame::CharLen, inner),
            MatchValue::CountMatches(inner, word) => {
                Self::Unary(UnaryValFrame::CountMatches(word.clone()), inner)
            }
            MatchValue::DistinctMatches(inner, word) => {
                Self::Unary(UnaryValFrame::DistinctMatches(word.clone()), inner)
            }
            MatchValue::FirstInFile(inner) => Self::Unary(UnaryValFrame::FirstInFile, inner),
            MatchValue::PrevInFile(inner) => Self::Unary(UnaryValFrame::PrevInFile, inner),
            MatchValue::PriorCountInFile(inner) => {
                Self::Unary(UnaryValFrame::PriorCountInFile, inner)
            }
            MatchValue::CountInFile(inner) => Self::Unary(UnaryValFrame::CountInFile, inner),
            MatchValue::Concat(lhs, rhs) => Self::Binary(BinaryValFrame::Concat, lhs, rhs),
            MatchValue::Add(lhs, rhs) => Self::Binary(BinaryValFrame::Add, lhs, rhs),
            MatchValue::Subtract(lhs, rhs) => Self::Binary(BinaryValFrame::Subtract, lhs, rhs),
            MatchValue::Maximum(series) => Self::SeriesWrap(SeriesWrapFrame::Maximum, series),
            MatchValue::DistinctCount(series) => {
                Self::SeriesWrap(SeriesWrapFrame::DistinctCount, series)
            }
        }
    }
}

/// Owned node queued for iterative dismantling while dropping `MatchValue` or `Series`.
pub(in crate::pattern_plan) enum DropWorkItem {
    /// Lowered scalar expression.
    Value(MatchValue),
    /// Lowered window series expression.
    Series(Series),
}

/// Direct recursive children extracted from one `DropWorkItem` in a single non-looping step.
pub(in crate::pattern_plan) enum UnpackedDrop {
    /// Leaf or already-trivial node.
    Leaf,
    /// Single child to push onto the drop stack.
    One(DropWorkItem),
    /// Two children to push onto the drop stack.
    Two(DropWorkItem, DropWorkItem),
    /// Tuple elements to push onto the drop stack.
    Many(Vec<MatchValue>),
}

impl From<DropWorkItem> for UnpackedDrop {
    fn from(mut item: DropWorkItem) -> Self {
        match &mut item {
            DropWorkItem::Value(val) => match val {
                MatchValue::Tuple(items) => Self::Many(mem::take(items)),
                MatchValue::StripPrefix(inner, _)
                | MatchValue::StripSuffix(inner, _)
                | MatchValue::Lower(inner)
                | MatchValue::NaturalKey(inner)
                | MatchValue::CharLen(inner)
                | MatchValue::CountMatches(inner, _)
                | MatchValue::DistinctMatches(inner, _)
                | MatchValue::FirstInFile(inner)
                | MatchValue::PrevInFile(inner)
                | MatchValue::PriorCountInFile(inner)
                | MatchValue::CountInFile(inner) => Self::One(DropWorkItem::Value(mem::replace(
                    inner.as_mut(),
                    MatchValue::Number(Integer::from(0_i64)),
                ))),
                MatchValue::Concat(lhs, rhs)
                | MatchValue::Add(lhs, rhs)
                | MatchValue::Subtract(lhs, rhs) => Self::Two(
                    DropWorkItem::Value(mem::replace(
                        lhs.as_mut(),
                        MatchValue::Number(Integer::from(0_i64)),
                    )),
                    DropWorkItem::Value(mem::replace(
                        rhs.as_mut(),
                        MatchValue::Number(Integer::from(0_i64)),
                    )),
                ),
                MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => Self::One(
                    DropWorkItem::Series(mem::replace(series, Series::Start(Count::ZERO))),
                ),
                MatchValue::Path(_)
                | MatchValue::Bytes(_)
                | MatchValue::ByteSet(_)
                | MatchValue::TupleSet(_)
                | MatchValue::Number(_)
                | MatchValue::Read(..)
                | MatchValue::Between(..)
                | MatchValue::LeadingGap(_)
                | MatchValue::TrailingGap(_)
                | MatchValue::AncestorCount(..)
                | MatchValue::ChildCount(..) => Self::Leaf,
            },
            DropWorkItem::Series(series) => match series {
                Series::Difference(lhs, rhs) | Series::PriorMax(lhs, rhs) => Self::Two(
                    DropWorkItem::Series(mem::replace(lhs.as_mut(), Series::Start(Count::ZERO))),
                    DropWorkItem::Series(mem::replace(rhs.as_mut(), Series::Start(Count::ZERO))),
                ),
                Series::Value(inner) => Self::One(DropWorkItem::Value(mem::replace(
                    inner.as_mut(),
                    MatchValue::Number(Integer::from(0_i64)),
                ))),
                Series::Start(_) | Series::Column(..) => Self::Leaf,
            },
        }
    }
}
