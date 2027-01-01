//! Internal lowering types for translating flat selector arenas into canonical query plans.

use crate::query_builder::schema::{ColumnName, QueryRelationName};
use crate::query_builder::schema::{
    CompareClauseSpec, CompareEmitFieldSpec, ExtractClauseSpec, LineAnchor, QueryClause, Shape,
};
use crate::query_builder::types::{
    CaptureName, FactCondition, FactExpr, FactSeries, FileTest, IntLiteral, LexicalTest,
    LiteralText, NodeTest, OrderComparison, RegexPattern, SelectorLanguage, SuppressionPolicy,
};
use crate::select::types::{Arena, ArenaEdge, EmitTarget, Selector};
use crate::select::types::{KeyPair, MatchKeySide, NodeVar};
use rustc_hash::FxHashMap;
use ryo_relations::table::types::Count;

/// Three-state DFS visit tracker enforcing tree acyclicity during iterative arena lowering.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum VisitState {
    /// Node has not yet been entered.
    Unvisited,
    /// Node is currently on the active DFS stack.
    Visiting,
    /// Node has already completed lowering.
    Visited,
}

/// Owned label assembly buffer used to avoid bare `String` signatures in `graph` helpers.
pub(super) struct LabelBuf(pub(super) String);

/// Deterministic 64-bit digest for pack-scoped synthetic cross-file relation names.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct RelationDigest(pub(super) u64);

/// Scalar value domain of a `SyntaxProperty` used during self-node condition folding.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FoldScalarDomain {
    /// UTF-8 text scalar.
    Text,
    /// Signed integer or boolean-flag numeric scalar.
    Number,
    /// Structural expression identity scalar.
    Expression,
}

/// Outcome of attempting to fold a node-owned `FactCondition` into an inline anchor test.
pub(super) enum SelectFoldOutcome {
    /// Folded into an inline `NodeTest` (valid for AST and line anchors).
    Auto(NodeTest),
    /// Folded into an inline `FileTest` (valid for whole-file anchors).
    File(FileTest),
    /// Cannot fold inline; remains a clause-level `FactCondition`.
    Residual,
}

/// Optional self-capture name available for self-node condition folding.
pub(super) enum SelfCapture {
    /// Node has no bound capture name and is not the clause root.
    None,
    /// Node's canonical capture name.
    Named(CaptureName),
}

/// Copyable stage tag used during self-node condition folding without cloning `LineScope`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FoldStage {
    /// Path-only file glob stage.
    GlobOnly,
    /// Whole-file byte contents stage.
    Contents,
    /// Line-by-line lexical stage.
    Line,
    /// AST structural/lexical stage.
    Ast,
}

/// Worklist item for iterative capture collection across `FactExpr` and `FactSeries`.
pub(super) enum ExprCaptureItem<'a> {
    /// Scalar expression node.
    Expr(&'a FactExpr),
    /// Window series node.
    Series(&'a FactSeries),
}

/// Edge paired with its original insertion ordinal for deterministic in-place unstable sorting.
pub(super) struct IndexedEdge {
    /// Owning node index.
    pub(super) owner: Count,
    /// Original insertion ordinal breaking equal-owner ties without merge-sort allocation.
    pub(super) ordinal: Count,
    /// Underlying edge record.
    pub(super) edge: ArenaEdge,
}

/// Bottom-up iterative build frame sharing a single flat edge stack.
pub(super) struct SelectBuildFrame {
    /// Arena index of the node currently being lowered.
    pub(super) node_idx: Count,
    /// Nesting depth of this node from clause root.
    pub(super) depth: Count,
    /// Next outgoing edge offset into the pre-grouped adjacency list.
    pub(super) next_edge: Count,
    /// Base offset into the shared completed-edge buffer for this node's children.
    pub(super) edge_base: Count,
}

/// Flat CSR adjacency index mapping each arena node index to its outgoing `ArenaEdge`s.
pub(super) struct AdjacencyIndex {
    /// Outgoing edges grouped by `owner`.
    pub(super) edges: Vec<ArenaEdge>,
    /// Start offset in `edges` for each node index (`len = node_count + 1`).
    pub(super) offsets: Vec<Count>,
}

/// Selector and suppression policy after canonical root-identity normalization.
pub(super) struct NormalizedRootSelector {
    /// Selector with `NodeVar::root()` bound or rewritten to the root's canonical binding.
    pub(super) selector: Selector,
    /// Suppression policy with any root-binding scope rewritten to match `selector`.
    pub(super) suppression: SuppressionPolicy,
}

/// Result of lowering a single `Selector` into a canonical `QueryClause`, primary capture, emit target, and suppression.
pub(super) struct LoweredSelectorClause {
    /// Lowered structural or lexical clause.
    pub(super) clause: QueryClause,
    /// Primary projected capture name (`_root` or chosen emit capture).
    pub(super) primary: CaptureName,
    /// Post-normalization emission target (never stale pre-rewrite `_var_0`).
    pub(super) emit_target: EmitTarget,
    /// Post-normalization suppression policy.
    pub(super) suppression: SuppressionPolicy,
}

/// Output of iteratively lowering a `Stage::Line` arena into a `LineAnchor` plus residual conditions.
pub(super) struct LoweredLineTree {
    /// Root `LineAnchor`.
    pub(super) root: LineAnchor,
    /// Unfolded node-owned conditions promoted to clause-level `conditions`.
    pub(super) residual_conds: Vec<FactCondition>,
}

/// Output of iteratively lowering a `GlobOnly`, `Contents`, or `Ast` arena into a `Shape` plus residual conditions.
pub(super) struct LoweredShapeTree {
    /// Root `Shape`.
    pub(super) root: Shape,
    /// Unfolded node-owned conditions promoted to clause-level `conditions`.
    pub(super) residual_conds: Vec<FactCondition>,
}

/// Folded line tests paired with residual clause-level conditions.
pub(super) struct PartitionedLineConds {
    /// Accumulated lexical tests.
    pub(super) tests: Vec<LexicalTest>,
    /// Accumulated residual conditions.
    pub(super) residual: Vec<FactCondition>,
}

/// Folded file tests paired with residual clause-level conditions.
pub(super) struct PartitionedFileConds {
    /// Accumulated whole-file tests.
    pub(super) tests: Vec<FileTest>,
    /// Accumulated residual conditions.
    pub(super) residual: Vec<FactCondition>,
}

/// Folded AST tests paired with residual clause-level conditions.
pub(super) struct PartitionedAutoConds {
    /// Accumulated AST tests.
    pub(super) tests: Vec<NodeTest>,
    /// Accumulated residual conditions.
    pub(super) residual: Vec<FactCondition>,
}

/// Split payload fields into left-side extraction columns and final compare emit fields.
pub(super) struct PartitionedPayloads {
    /// Columns extracted from the left/primary selector.
    pub(super) extract_cols: Vec<ExtractColumnInput>,
    /// Output fields emitted by the comparison clause.
    pub(super) compare_fields: Vec<CompareEmitFieldSpec>,
}

/// Anchor cell domain emitted by a Stage-2 `CompareClauseSpec` (`File` vs `Span`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AnchorKind {
    /// Whole-file anchor (`CompareCellType::File`).
    File,
    /// Byte-span anchor (`CompareCellType::Span`).
    Span,
}

/// Extracted Stage-1 clause paired with its emitted anchor domain.
pub(super) struct LoweredExtractClause {
    /// Compiled Stage-1 extraction specification.
    pub(super) spec: ExtractClauseSpec,
    /// Anchor cell domain of `_anchor`.
    pub(super) anchor_kind: AnchorKind,
}

/// Stage-2 comparison clause paired with its anchor domain and target language for `unless` wiring.
pub(super) struct CompareArmEntry {
    /// Stage-2 comparison clause.
    pub(super) compare: CompareClauseSpec,
    /// Anchor cell domain of `compare.compare_anchor`.
    pub(super) anchor_kind: AnchorKind,
    /// Language binding of the primary emitting selector (`Default` matches any language).
    pub(super) language: SelectorLanguage,
}

/// Resolved cross-file binding metadata for one `CountSelector` or `CrossSelector` side.
pub(super) struct ResolvedCrossFileSource {
    /// Relation name referenced in `CompareBindingSpec`.
    pub(super) relation: QueryRelationName,
    /// Key column names referenced in join or group equality (aligned with submitted key pairs).
    pub(super) key_cols: Vec<ColumnName>,
    /// Optional extracted distinct column name for `DistinctBy::By`.
    pub(super) distinct_col: DistinctColBinding,
    /// Anchor column name emitted when this side supplies the diagnostic span.
    pub(super) anchor_col: ColumnName,
    /// Anchor cell domain of `anchor_col`.
    pub(super) anchor_kind: AnchorKind,
    /// Extraction clause producing this side's rows.
    pub(super) extract: Box<ExtractClauseSpec>,
}

/// Resolved distinct column binding for `CountSelector`.
pub(super) enum DistinctColBinding {
    /// Count all rows in each group.
    AllRows,
    /// Count distinct values of this column.
    Column(ColumnName),
}

/// Resolved binding metadata for a `CrossOperation::Cycles` edge relation.
pub(super) struct ResolvedCycleSource {
    /// Relation name referenced in `ComparePredSpec::Cyclic`.
    pub(super) relation: QueryRelationName,
    /// Source vertex column name.
    pub(super) from_col: ColumnName,
    /// Destination vertex column name.
    pub(super) to_col: ColumnName,
    /// Emitted span/anchor column name.
    pub(super) anchor_col: ColumnName,
    /// Anchor cell domain of `anchor_col`.
    pub(super) anchor_kind: AnchorKind,
    /// Extraction clause producing the edge rows.
    pub(super) extract: Box<ExtractClauseSpec>,
}

/// Resolved left and right join key pairs with updated left and right selectors.
pub(super) struct ResolvedJoinSides {
    /// Updated left selector (root bound if `SameRootProp`).
    pub(super) left_sel: Selector,
    /// Updated right selector (root bound if `SameRootProp`).
    pub(super) right_sel: Selector,
    /// Non-empty paired equi-join keys.
    pub(super) pairs: Vec<KeyPair>,
}

/// One named scalar expression projected during extraction for a cross-file relation.
pub(super) struct ExtractColumnInput {
    /// Output column name.
    pub(super) name: ColumnName,
    /// Key or payload source expression.
    pub(super) source: MatchKeySide,
}

/// Comparison operator and signed threshold translated from `CountPred`.
#[derive(Clone, Copy)]
pub(super) struct ReachThresholdSpec {
    /// Ordering comparison operator.
    pub(super) comparison: OrderComparison,
    /// Signed integer threshold.
    pub(super) rhs: IntLiteral,
}

/// Output produced by lowering one cross-file or group arm.
pub(super) struct CrossFileArmOutput {
    /// Extraction clauses emitted for selector-backed sides (1 or 2).
    pub(super) extracts: Vec<ExtractClauseSpec>,
    /// Comparison clause evaluating the cross-file or group predicate.
    pub(super) compare: CompareClauseSpec,
    /// Anchor cell domain of `compare.compare_anchor`.
    pub(super) anchor_kind: AnchorKind,
    /// Language binding of the primary emitting selector (`Default` matches any language).
    pub(super) language: SelectorLanguage,
}

/// Borrowed static identifier prefix paired with a monotonic `Count` ordinal.
#[derive(Clone, Copy)]
pub(super) struct IndexedPrefix(pub(super) &'static str);

/// Borrowed static synthetic relation prefix (`_left_`, `_right_`, `_group_`, `_edges_`).
#[derive(Clone, Copy)]
pub(super) struct ScopedRelPrefix(pub(super) &'static str);

/// Borrowed path segment passed to literal concatenation without bare `&str` parameters.
#[derive(Clone, Copy)]
pub(super) struct PathPart<'a>(pub(super) &'a str);

/// Internal affix direction for `Selector::starts_with` / `Selector::ends_with`.
#[derive(Clone, Copy)]
pub(super) enum SelectAffixSide {
    /// Byte prefix (`starts_with` / `not_starts_with`).
    Prefix,
    /// Byte suffix (`ends_with` / `not_ends_with`).
    Suffix,
}

/// Arena paired with a newly or previously bound [`NodeVar`].
pub(super) struct BoundLowerArena {
    /// Updated arena.
    pub(super) arena: Arena,
    /// Bound variable handle.
    pub(super) var: NodeVar,
}

/// Accumulated Stage-1 extracts and Stage-2 compare arms threaded by value during exclusion wiring.
pub(super) struct LoweredStageTwo {
    /// Stage-1 extraction clauses.
    pub(super) extracts: Vec<ExtractClauseSpec>,
    /// Stage-2 comparison clauses paired with their anchor domain.
    pub(super) compares: Vec<CompareArmEntry>,
}

/// Iterative lowering work item translating `FactExpr` into `CompareValueExpr` over built-in `files`.
pub(super) enum DirExprStep {
    /// Expand and lower a `FactExpr` node.
    Visit(FactExpr),
    /// Wrap top value in `CompareValueExpr::Lower`.
    Lower,
    /// Wrap top value in `CompareValueExpr::StripPrefix`.
    StripPrefix(LiteralText),
    /// Wrap top value in `CompareValueExpr::StripSuffix`.
    StripSuffix(LiteralText),
    /// Wrap top value in `CompareValueExpr::CharLen`.
    CharLen,
    /// Wrap top value in `CompareValueExpr::NaturalKey`.
    NaturalKey,
    /// Pop two values into `CompareValueExpr::Concat`.
    Concat,
    /// Pop two values into `CompareValueExpr::Add`.
    Add,
    /// Pop two values into `CompareValueExpr::Subtract`.
    Subtract,
}

/// Decoded auto-bound identifier parsed from a `_b<digits>` capture name.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct AutoTag(pub(super) u128);

/// Decoded auto-bound identifier parsed from a `_b<digits>` capture name.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AutoOrdinal {
    /// Capture name is not an auto-bound handle.
    Absent,
    /// Capture name is `_b<tag>`.
    Found(AutoTag),
}

/// Iterative work item rewriting `AUTO_BIND_SCOPE` capture names inside `FactExpr` and `FactSeries`.
pub(super) enum CanonExprStep {
    /// Descend into one `FactExpr` node.
    VisitExpr(FactExpr),
    /// Descend into one `FactSeries` node.
    VisitSeries(FactSeries),
    /// Pop `n` rewritten `FactExpr`s into `FactExpr::Tuple`.
    BuildTuple(Count),
    /// Pop one `FactExpr` into `FactExpr::StripPrefix`.
    BuildStripPrefix(LiteralText),
    /// Pop one `FactExpr` into `FactExpr::StripSuffix`.
    BuildStripSuffix(LiteralText),
    /// Pop two `FactExpr`s into `FactExpr::Concat`.
    BuildConcat,
    /// Pop one `FactExpr` into `FactExpr::Lower`.
    BuildLower,
    /// Pop one `FactExpr` into `FactExpr::NaturalKey`.
    BuildNaturalKey,
    /// Pop one `FactExpr` into `FactExpr::CharLen`.
    BuildCharLen,
    /// Pop one `FactExpr` into `FactExpr::CountMatches`.
    BuildCountMatches(RegexPattern),
    /// Pop one `FactExpr` into `FactExpr::DistinctMatches`.
    BuildDistinctMatches(RegexPattern),
    /// Pop one `FactSeries` into `FactExpr::Maximum`.
    BuildMaximum,
    /// Pop one `FactSeries` into `FactExpr::DistinctCount`.
    BuildDistinctCount,
    /// Pop one `FactExpr` into `FactExpr::FirstInFile`.
    BuildFirstInFile,
    /// Pop one `FactExpr` into `FactExpr::PrevInFile`.
    BuildPrevInFile,
    /// Pop one `FactExpr` into `FactExpr::PriorCountInFile`.
    BuildPriorCountInFile,
    /// Pop one `FactExpr` into `FactExpr::CountInFile`.
    BuildCountInFile,
    /// Pop two `FactExpr`s into `FactExpr::Add`.
    BuildAdd,
    /// Pop two `FactExpr`s into `FactExpr::Subtract`.
    BuildSubtract,
    /// Pop two `FactSeries` into `FactSeries::Difference`.
    BuildDifference,
    /// Pop two `FactSeries` into `FactSeries::PriorMax`.
    BuildPriorMax,
    /// Pop one `FactExpr` into `FactSeries::Value`.
    BuildSeriesValue,
}

/// Capture rewrite strategy shared between canonicalization and deterministic root rebinding.
#[derive(Clone, Copy)]
pub(super) enum CaptureRewrite<'a> {
    /// Rewrite `AUTO_BIND_SCOPE` capture names through the canonical preorder map.
    AutoMap(&'a FxHashMap<AutoTag, AutoTag>),
    /// Rewrite explicit root capture (`_var_0`) to `replacement`.
    ReplaceRoot(&'a CaptureName),
}

/// Deterministically bound root selector and its chosen variable handle.
pub(super) struct BoundRootSelector {
    /// Selector whose root node is bound to `var`.
    pub(super) selector: Selector,
    /// Deterministic root variable handle.
    pub(super) var: NodeVar,
}

/// Result of wiring Stage-2 exclusions onto compare arms, preserving unattached exclusions for validation.
pub(super) struct WiredStageTwo {
    /// Updated Stage-1 extracts and Stage-2 compare arms.
    pub(super) stage_two: LoweredStageTwo,
    /// Exclusions whose language/anchor did not overlap any Stage-2 compare arm.
    pub(super) unattached: Vec<Selector>,
}
