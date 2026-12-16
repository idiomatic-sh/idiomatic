//! Output specifications for materializing prefix matches.
use crate::prefix::types::MatcherFileState;
use crate::prepare::concepts::prefix::types::{
    ChildCountSpec, MatcherPlan, PrefixDedup, PrefixMatcher, PrefixMatcherId, PrefixOutCol,
    PrefixPhysicalCol, SyntaxPrefixProgram,
};
use crate::run::types::{NativeExtent, TextCarriage};
use crate::steps::types::PlanNodeId;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellWord, Count, Position};
use ryo_tree::tree_read::types::{FileColumns, Presence};

/// Output specification for materializing prefix hit tuples.
#[derive(Debug)]
pub struct WriteSpec<'a> {
    /// Compiled prefix program supplying predicates and constant texts.
    pub program: &'a SyntaxPrefixProgram,
    /// Target plan node whose output slot receives the finalized table.
    pub node: PlanNodeId,
    /// Declared output schema.
    pub shape: &'a Shape,
    /// Output columns in physical table order.
    pub output: &'a [PrefixOutCol],
    /// Direct child-count specifications of the active `TreePattern` (empty for `SingleNode`).
    pub child_counts: &'a [ChildCountSpec],
    /// Number of `Position` words stored per hit tuple (`1..=MAX_PATTERN_REGS`).
    pub stride: Count,
    /// Whether output rows must be deduplicated in encounter order.
    pub dedup: PrefixDedup,
    /// Whether base text spans must be validated even when `Text` is not projected.
    pub validate_base_text: Presence,
    /// Active native tree extent (`Own` vs `Whole`).
    pub extent: NativeExtent,
    /// Active open file word.
    pub file: CellWord,
}

/// Compiled matcher selected for deferred evaluation.
#[derive(Debug)]
pub struct PendingMatcher<'a> {
    /// Program owning the matcher.
    pub program: &'a SyntaxPrefixProgram,
    /// Index within that program.
    pub matcher_id: PrefixMatcherId,
}

/// File columns and vocabulary slices used while projecting matches.
#[derive(Debug)]
pub struct HitColumns<'a> {
    /// Native syntax columns.
    pub tree: &'a FileColumns,
    /// Interned syntax kinds.
    pub kind_words: &'a [CellWord],
    /// Interned field labels.
    pub field_words: &'a [CellWord],
    /// Whether each kind carries a token.
    pub text_kinds: &'a [TextCarriage],
}

/// An immediately usable cell or a spelling awaiting interning.
#[derive(Debug)]
pub(super) enum ProjectedWord<'a> {
    /// Already represented in physical table form.
    Ready(CellWord),
    /// Text to intern in the active file dictionary.
    Text(TextBytes<'a>),
}

/// File and matcher data selected by the active prefix pass.
#[derive(Debug)]
pub struct MatchSource<'a> {
    /// File word for answers.
    pub file: CellWord,
    /// Visibility agreed by the matcher and its sources.
    pub extent: NativeExtent,
    /// Epoch-checked initial matcher state.
    pub initial: MatcherFileState,
    /// Data borrowed from the same input that supplied the syntax reader.
    pub columns: HitColumns<'a>,
}

/// A direct prefix result or a request to run the ordinary kernel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefixResolution<T> {
    /// The current pass answered the request.
    Ready(T),
    /// The ordinary kernel must evaluate this request.
    Fallback,
}

impl<T> From<PrefixResolution<T>> for Option<T> {
    fn from(value: PrefixResolution<T>) -> Self {
        match value {
            PrefixResolution::Ready(answer) => Some(answer),
            PrefixResolution::Fallback => None,
        }
    }
}

/// Matcher-specific layout shared by direct and union projection.
pub(crate) struct HitLayout<'a> {
    /// Child-count projections registered for this matcher.
    pub(crate) child_counts: &'a [ChildCountSpec],
    /// Number of positions stored per tuple.
    pub(crate) stride: Count,
    /// Validate reads omitted from the selected output columns.
    pub(crate) validate_base_text: Presence,
}

impl<'a> From<(&'a PrefixMatcher, &[PrefixOutCol])> for HitLayout<'a> {
    fn from((matcher, output): (&'a PrefixMatcher, &[PrefixOutCol])) -> Self {
        match &matcher.plan {
            MatcherPlan::SingleNode {
                reads_base_text, ..
            } => Self {
                child_counts: &[],
                stride: 1.into(),
                validate_base_text: if output
                    .iter()
                    .any(|col| matches!(col, PrefixOutCol::Tree(_, PrefixPhysicalCol::Text)))
                {
                    Presence::Absent
                } else {
                    *reads_base_text
                },
            },
            MatcherPlan::TreePattern(pattern) => Self {
                child_counts: &pattern.child_counts,
                stride: pattern.emit_regs.len().into(),
                validate_base_text: Presence::Absent,
            },
            MatcherPlan::Union(_) => Self {
                child_counts: &[],
                stride: 0.into(),
                validate_base_text: Presence::Absent,
            },
        }
    }
}

/// Borrow only the sorted postings admitted by the active extent.
pub(crate) struct VisiblePostings<'a>(pub(crate) &'a [Position]);

impl<'a> From<(&'a [Position], NativeExtent, Position, Presence)> for VisiblePostings<'a> {
    fn from(
        (positions, extent, own_end, embedded): (&'a [Position], NativeExtent, Position, Presence),
    ) -> Self {
        if embedded == Presence::Absent || matches!(extent, NativeExtent::Whole) {
            return Self(positions);
        }
        let end = positions.partition_point(|pos| *pos < own_end);
        Self(positions.get(..end).unwrap_or(positions))
    }
}
