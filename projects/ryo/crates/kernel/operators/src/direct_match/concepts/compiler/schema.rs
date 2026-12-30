//! Pure data shapes for pack-level profile classification and clause assembly.

use super::types::{DraftClause, KindBuckets};
use crate::direct_match::concepts::binding_root::schema::BindingRootClause;
use crate::direct_match::concepts::compiler_screening::schema::ScopedGuardCatalog;
use crate::direct_match::concepts::compiler_screening::types::{LineDispatchBuckets, PruneStats};
use crate::direct_match::concepts::compiler_shape::types::{ByteBox, RootFactSpanCmp};
use crate::direct_match::concepts::compiler_trie::schema::BuiltTries;
use crate::direct_match::concepts::program_ir::schema::{
    CommentDirectiveGrammar, CompiledPolicy, CompiledShape, DirectoryGate,
};
use crate::direct_match::concepts::screen_ir::schema::{
    LiteralScreen, RegexScreen, RegexScreenEntry,
};
use crate::direct_match::concepts::vm_fused::schema::FusedBucket;
use crate::direct_match::concepts::vm_ir::schema::ClauseFastGate;
use crate::direct_match::concepts::vm_trie::schema::{ClauseSet, DagResumeSpec, DirectPlan};
use crate::direct_match::schema::{
    CompiledClause, CompiledCondition, CompiledOrGroup, FirstStepSignature, ScreenSummary,
    SharedPrefixGroup, TargetKindSummary,
};
use regex_syntax::hir::Hir;
use rustc_hash::FxHashSet;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{MatchValue, Series};
use std::collections::BTreeSet;

/// Total-order projection of [`FirstStepSignature`] for deterministic shared-prefix sorting.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum FirstStepOrder {
    /// First structural edge sorted by axis, field code, seal, element, and target kind.
    Edge {
        /// Navigation axis discriminant.
        axis: Count,
        /// Field code for `Navigation::Field`, or `FieldCode::NO_FIELD`.
        field: FieldCode,
        /// Seal discriminant.
        seal_tag: Count,
        /// Seal count parameter (`Count(0)` for non-count seals).
        seal_count: Count,
        /// Target element discriminant.
        element: Count,
        /// Target kind summary.
        target_kind: TargetKindSummary,
    },
    /// Root-level syntax fact read sorted by `SyntaxProperty`.
    RootFact(SyntaxProperty),
    /// Root-level operator tag test.
    RootTag,
    /// Root-level exact source text or operator spelling test.
    RootTextOrOp,
    /// Root-level regex predicate.
    RootRegex,
    /// Root kind match only.
    RootOnly,
}

/// Named deterministic map key for grouping clauses by `(root_kind, first_step)`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct SharedPrefixKey {
    /// Root syntax kind code.
    pub(super) root_kind: KindBits,
    /// Total-order projection of the first-step signature.
    pub(super) order: FirstStepOrder,
}

/// Accumulated first-step signature and clause count for one [`SharedPrefixKey`].
#[derive(Clone, Copy)]
pub(super) struct SharedPrefixBucket {
    /// Canonical first-step signature for this group.
    pub(super) first_step: FirstStepSignature,
    /// Number of clauses sharing this prefix.
    pub(super) clauses: Count,
}

/// First-step classification paired with its deterministic total-order key.
#[derive(Clone, Copy)]
pub(super) struct ClassifiedFirstStep {
    /// Canonical first-step signature for profile output.
    pub(super) signature: FirstStepSignature,
    /// Total-order key for map grouping and tie-breaking.
    pub(super) order: FirstStepOrder,
}

/// Shared-prefix group paired with its deterministic tie-break key during sorting.
#[derive(Clone, Copy)]
pub(super) struct RankedPrefixGroup {
    /// Deterministic tie-break key.
    pub(super) key: SharedPrefixKey,
    /// Emitted shared-prefix group entry.
    pub(super) group: SharedPrefixGroup,
}

/// Worklist item for unified value and window-series capture slot collection.
pub(super) enum SlotWorkItem<'a> {
    /// Inspect a `MatchValue` expression node.
    Value(&'a MatchValue),
    /// Inspect a window `Series` expression node.
    Series(&'a Series),
}

/// Slots read by the extent, suppression policy, and conditions.
pub(super) struct SlotReads {
    /// Referenced captures, including captures used only as span bounds.
    pub(super) external: FxHashSet<Count>,
    /// Captures with a field index read.
    pub(super) indexed: FxHashSet<Count>,
}

/// Whether the current traversal path from root has remained strictly downward.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PathDirection {
    /// Every edge traversed from root was `Child`, `Field(_)`, or `Descendant`.
    Downward,
    /// At least one traversed edge stepped outside the root subtree.
    Outside,
}

/// Optional preceding single-token syntax kind tracked along `Prior`/`Prev` edges.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AdjTokenKind {
    /// No single-kind adjacent token constraint applies.
    Absent,
    /// Adjacent token must match this syntax kind.
    Kind(KindBits),
}

/// Named map key identifying an ordered `(owner, sibling)` capture slot pair.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct OrderedSlotPair {
    /// Owner capture slot ordered before `sibling`.
    pub(super) owner: Count,
    /// Sibling capture slot ordered after `owner`.
    pub(super) sibling: Count,
}

/// Context flags needed to derive token-root dispatch metadata for a compiled clause.
pub(super) struct TokenRootInputs<'a> {
    /// Compiled root shape.
    pub(super) root: &'a CompiledShape,
    /// Grammar node-only kind mask.
    pub(super) node_kinds: KindMask,
    /// Whether the clause requires ancestor tracking.
    pub(super) needs_ancestors: Flag,
    /// Whether the clause reads field-index properties.
    pub(super) uses_index: Flag,
    /// Whether the clause uses window operators.
    pub(super) has_window: Flag,
    /// Whether any `AncestorCount` slots are present.
    pub(super) has_anc_count_slots: Flag,
    /// Compiled suppression policy.
    pub(super) policy: &'a CompiledPolicy,
    /// Remaining node-level conditions.
    pub(super) conditions: &'a [CompiledCondition],
    /// Remaining node-level OR-groups.
    pub(super) or_groups: &'a [CompiledOrGroup],
}

/// Optional proper-ancestor kind mask derived from a parent edge's outgoing edges.
pub(super) enum ProperAncKinds {
    /// No proper-ancestor kind constraint was found.
    Absent,
    /// First positive upward edge's required syntax kinds.
    Found(KindMask),
}

/// Owner, ancestor, and proper-ancestor syntax kind masks derived for a token-rooted clause.
pub(super) struct TokenRootAncMasks {
    /// Whether `owner_kinds` constrains direct parent kinds.
    pub(super) has_owner_kinds: Flag,
    /// Allowed direct parent syntax kinds.
    pub(super) owner_kinds: KindMask,
    /// Whether `req_anc_kinds` constrains ancestor/nearest kinds.
    pub(super) has_req_anc: Flag,
    /// Required ancestor/nearest syntax kinds.
    pub(super) req_anc_kinds: KindMask,
    /// Whether `req_proper_anc_kinds` constrains proper-ancestor kinds above direct parent.
    pub(super) has_req_proper_anc: Flag,
    /// Required proper-ancestor syntax kinds.
    pub(super) req_proper_anc_kinds: KindMask,
}

/// Sibling-direction scope checked when deriving same-kind token adjacency constraints.
#[derive(Clone, Copy)]
pub(super) enum SameKindNavScope {
    /// Any prior, previous, or after sibling edge.
    PriorPrevOrAfter,
    /// Only immediately preceding significant sibling edges (`Prior`).
    PriorOnly,
    /// Only immediately preceding lexical/trivia sibling edges (`Prev`).
    PrevOnly,
}

/// Result of attempting to classify an emit clause onto the indexed `BindingRoot` walk axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BindingRootMatch {
    /// Clause executes through normal preorder trie dispatch.
    None,
    /// Clause executes directly through `SyntaxTreeServicePort::binding_nodes`.
    Matched(BindingRootClause),
}

/// Whether condition inspection applies to every slot or one specific root slot.
#[derive(Clone, Copy)]
pub(super) enum SlotMatchFilter {
    /// Inspect all bound slots across the clause.
    Any,
    /// Inspect only the specified capture slot.
    Only(Count),
}

/// Bindings used for keying and positional comparisons in a clause.
pub(super) struct ClauseSlots {
    /// Sibling bindings referenced only by their own equality key.
    pub(super) key_only: FxHashSet<Count>,
    /// Bindings read through the field index property.
    pub(super) indexed: FxHashSet<Count>,
    /// The clause also needs indices for local, non-capturing operands.
    pub(super) uses_index: Flag,
}

/// Compiled clause conditions split into file-level guards, node conditions, and collection slots.
pub(super) struct CompiledClauseConds {
    /// File-only scalar guard conditions.
    pub(super) file_guards: Vec<CompiledCondition>,
    /// File-only disjunctive OR-groups.
    pub(super) file_or_groups: Vec<CompiledOrGroup>,
    /// Remaining node-level conditions.
    pub(super) raw_conditions: Vec<CompiledCondition>,
    /// Remaining node-level OR-groups.
    pub(super) or_groups: Vec<CompiledOrGroup>,
    /// Capture slots expanded by multi-row collection properties.
    pub(super) col_slots: BTreeSet<Count>,
    /// Whether any compiled condition or OR-group requires CFG evaluation.
    pub(super) needs_cfg: Flag,
}

/// Output of running predicate, OR-group, join, and edge-ordering pushdowns on a clause.
pub(super) struct PushdownOut {
    /// Sorted residual conditions remaining after pushdown.
    pub(super) cond_list: Vec<CompiledCondition>,
    /// Extracted root fact-vs-span comparison key, if any.
    pub(super) root_fact_cmp_span: RootFactSpanCmp,
}

/// Output of lowering one `MatchClause` into a `DraftClause` alongside updated `max_kind`.
pub(super) struct CompiledDraftOut {
    /// Lowered intermediate draft clause.
    pub(super) draft: DraftClause,
    /// Updated exclusive upper bound on observed syntax kind codes.
    pub(super) next_max_kind: Count,
}

/// Whether an emit node clause is also routed into the per-kind dispatch trie.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EmitTrieRoute {
    /// Route into both `by_kind` and `emit_by_kind` dispatch tries.
    IncludeTrie,
    /// Route into `by_kind` only; execution uses the indexed `binding_nodes` axis.
    BindingRootOnly,
}

/// Sorted draft clauses and grammar metadata produced by compiling all raw plans in a pack.
pub(super) struct CompiledDraftBatch {
    /// Deterministically sorted draft clauses.
    pub(super) drafts: Vec<DraftClause>,
    /// Grammar mask of AST node-only kinds.
    pub(super) node_kind_mask: KindMask,
    /// Exclusive upper bound on observed syntax kind codes.
    pub(super) max_kind: Count,
}

/// Per-kind and wildcard fused token-dispatch bucket pair.
pub(super) struct TokenDispatchPair {
    /// Per-syntax-kind fused dispatch buckets.
    pub(super) by_kind: Box<[FusedBucket]>,
    /// Wildcard fused dispatch bucket.
    pub(super) any: FusedBucket,
}

/// Per-kind clause-set bitmasks passed to `screening_admit::build_admit_tables`.
pub(super) struct KindClauseSets {
    /// All active emit clauses indexed by root syntax kind.
    pub(super) all: Box<[ClauseSet]>,
    /// Emit clauses requiring root tokens indexed by root syntax kind.
    pub(super) token: Box<[ClauseSet]>,
    /// Emit clauses reusing root tokens indexed by root syntax kind.
    pub(super) reuse_tok: Box<[ClauseSet]>,
}

/// Assembled whole-file screening and comment-policy structures for a compiled pack.
pub(super) struct PackScreens {
    /// Directory prefix gate derived from file guards.
    pub(super) directory_gate: DirectoryGate,
    /// Compacted pre-parse literal Aho-Corasick screen.
    pub(super) literal_screen: LiteralScreen,
    /// Compacted pre-parse regex screen.
    pub(super) regex_screen: RegexScreen,
    /// Compiled comment-directive grammar.
    pub(super) comment_grammar: CommentDirectiveGrammar,
    /// Post-pruning screening ROI summary for `ProgramProfile`.
    pub(super) screen_summary: ScreenSummary,
}

/// Pack-wide file-screening coverage summary.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PackScreening {
    /// Every clause has at least one pre-parse or file-level screen.
    AllScreened,
    /// At least one clause has no pre-parse or file-level screen.
    HasUnscreened,
}

/// Compiled regex screen entries, raw CI words, and per-clause lazy-recovery indices.
pub(super) struct RegexPrep {
    /// Compiled whole-file regex screen entries.
    pub(super) regex_entries: Vec<RegexScreenEntry>,
    /// Uncompacted case-insensitive screening words.
    pub(super) raw_ci_words: Vec<ByteBox>,
    /// Whether any clause in the pack has no pre-parse or file screens.
    pub(super) pack_screening: PackScreening,
    /// Clause indices where lazy literal recovery was applied.
    pub(super) lazy_recovered: FxHashSet<Count>,
    /// Exact pruning counts recorded by `UnscreenedPackPruner`.
    pub(super) prune_stats: PruneStats,
}

/// Bundled inputs required to assemble the final `DirectProgramBody`.
pub(super) struct FinalizeInputs {
    /// Total number of compiled rules.
    pub(super) rule_count: Count,
    /// Maximum AST kind code across the pack.
    pub(super) max_kind: Count,
    /// Lowered per-clause bytecode and screening metadata.
    pub(super) clauses: Vec<CompiledClause>,
    /// Pre-matcher compact fast gates indexed by `ClauseId`.
    pub(super) fast_gates: Box<[ClauseFastGate]>,
    /// Partitioned kind and token dispatch buckets.
    pub(super) buckets: KindBuckets,
    /// Compiled `DispatchTrie` arena and liveness masks.
    pub(super) built: BuiltTries,
    /// Direct-emit slot-binding plans indexed by `plan_id`.
    pub(super) direct_plans: Box<[DirectPlan]>,
    /// Prefix-handoff resume specs indexed by `spec_id`.
    pub(super) resume_specs: Box<[DagResumeSpec]>,
    /// Per-clause flag raised iff capture slot `0` is bound strictly on root node `0`.
    pub(super) slot0_only_on_root: Box<[Flag]>,
    /// Compiled pack-wide literal, regex, and comment screens.
    pub(super) screens: PackScreens,
    /// Pack-wide deduplicated catalog of hoisted closed ancestor guards.
    pub(super) scoped_guards: ScopedGuardCatalog,
}

/// Borrowed inputs required to classify per-rule syntax-independence and chunk-streaming flags.
pub(super) struct RuleClassInputs<'a> {
    /// Total number of compiled rules.
    pub(super) rule_count: Count,
    /// Lowered per-clause bytecode and metadata.
    pub(super) clauses: &'a [CompiledClause],
    /// Per-clause flag raised iff capture slot `0` is bound strictly on root node `0`.
    pub(super) slot0_only_on_root: &'a [Flag],
    /// Partitioned kind and token dispatch buckets.
    pub(super) buckets: &'a KindBuckets,
    /// Partitioned line-root dispatch buckets.
    pub(super) line_buckets: &'a LineDispatchBuckets,
}

/// Precomputed per-rule syntax-independence and chunk-streaming metadata tables.
pub(super) struct RuleClassification {
    /// Per-rule syntax-independence flags for rejected files.
    pub(super) syntax_independent: Box<[Flag]>,
    /// Per-rule chunk-streaming eligibility flags.
    pub(super) chunk_streamable: Box<[Flag]>,
    /// Raised iff any clause requires semantic summary facts.
    pub(super) any_semantic_summary: Flag,
    /// Raised iff any clause carries ancestor-count queries.
    pub(super) has_anc_count_queries: Flag,
}

/// Whether every dispatch-trie path for a clause already indexes root text or operator spelling.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TextIndexCoverage {
    /// All paths index root text/op in the dispatch trie.
    Full,
    /// At least one path reaches the clause without text/op trie indexing.
    Partial,
}

/// Whether screening this clause's root syntax kind can skip the whole kind bucket.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum KindScreenCoverage {
    /// Every clause in at least one of this clause's root kinds carries a literal screen.
    WholeKind,
    /// Unscreened clauses share every root kind of this clause.
    Partial,
}

/// Continuation frame for iterative `hir_always_captures_action`.
pub(super) enum ActionCont<'a> {
    /// Short-circuit OR over remaining concatenation siblings.
    Concat(&'a [Hir]),
    /// Short-circuit AND over remaining alternation branches.
    Alt(&'a [Hir]),
}

/// Current transition step for iterative `hir_always_captures_action`.
pub(super) enum ActionWork<'a> {
    /// Evaluate HIR node `hir`.
    Eval(&'a Hir),
    /// Return action-capture verdict to the top continuation.
    Return(Flag),
}

/// Dispatch domain expected for every `ClauseId` indexed inside one `FusedBucket`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DispatchBucketDomain {
    /// AST-owned (non-flat) token-root bucket requiring `TokenRootMeta { flat_scope: Lowered }`.
    NodeToken,
    /// Flat token-root bucket requiring `TokenRootMeta { flat_scope: Raised }`.
    FlatToken,
    /// Line-root dispatch bucket.
    Line,
}
