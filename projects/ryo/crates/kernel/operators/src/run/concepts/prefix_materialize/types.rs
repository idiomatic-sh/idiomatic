//! Output specifications for materializing prefix matches.
use crate::prepare::concepts::prefix::types::ChildCountSpec;
use crate::prepare::concepts::prefix::types::PrefixDedup;
use crate::prepare::concepts::prefix::types::PrefixOutCol;
use crate::prepare::concepts::prefix::types::SyntaxPrefixProgram;
use crate::run::types::NativeExtent;
use crate::steps::types::PlanNodeId;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::Presence;
/// Output specification for materializing prefix hit tuples.
pub(crate) struct WriteSpec<'a> {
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
pub(crate) struct PendingMatcher<'a> {
    /// Program owning the matcher.
    pub program: &'a SyntaxPrefixProgram,
    /// Index within that program.
    pub matcher_id: crate::prepare::concepts::prefix::types::PrefixMatcherId,
}

/// File columns and vocabulary slices used while projecting matches.
pub(crate) struct HitColumns<'a> {
    /// Native syntax columns.
    pub tree: &'a ryo_tree::tree_read::types::FileColumns,
    /// Interned syntax kinds.
    pub kind_words: &'a [CellWord],
    /// Interned field labels.
    pub field_words: &'a [CellWord],
    /// Whether each kind carries a token.
    pub text_kinds: &'a [crate::run::types::TextCarriage],
}

/// An immediately usable cell or a spelling awaiting interning.
pub(crate) enum ProjectedWord<'a> {
    /// Already represented in physical table form.
    Ready(CellWord),
    /// Text to intern in the active file dictionary.
    Text(ryo_symbols::lookup::types::TextBytes<'a>),
}

/// File and matcher data selected by the active prefix pass.
pub(crate) struct MatchSource<'a> {
    /// File word for answers.
    pub file: CellWord,
    /// Visibility agreed by the matcher and its sources.
    pub extent: NativeExtent,
    /// Epoch-checked initial matcher state.
    pub initial: crate::run::concepts::prefix::types::MatcherFileState,
    /// Data borrowed from the same input that supplied the syntax reader.
    pub columns: HitColumns<'a>,
}
