//! Output specifications for materializing prefix matches.
use crate::prefix::types::MatcherFileState;
use crate::prepare::concepts::prefix::types::{
    ChildCountSpec, PrefixDedup, PrefixMatcherId, PrefixOutCol, SyntaxPrefixProgram,
};
use crate::run::types::{NativeExtent, TextCarriage};
use crate::steps::types::PlanNodeId;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellWord, Count};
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
pub enum ProjectedWord<'a> {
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
