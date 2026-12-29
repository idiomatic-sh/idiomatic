//! Pure compiled program, profile, and hit data contracts for `direct_match`.

pub(crate) mod binding_root;
pub mod dag_contract;
pub mod hit_slab;
pub(crate) mod internal;
pub mod observer;
pub mod profile;

pub use self::dag_contract::{DagCoverageSummary, DagRequiredOp, UnfusedDagOp};
pub use self::observer::{ExecutionObserver, ProfiledObserver, QuietObserver};
pub use self::profile::{
    ClauseOwner, ExecutionProfile, FirstStepSignature, KindFanout, MatcherBreakdown,
    ProgramProfile, ScreenSummary, SharedPrefixGroup, TargetKindSummary, WalkBreakdown,
};

use self::binding_root::BindingRootClause;
use self::internal::{
    AncCountQuery, AncKindsRef, BaseAdmitState, ClauseSpatialRef, CommentDirectiveGrammar,
    CompiledPolicy, CompiledTupleSet, ConditionMeta, ConditionRegex, DirectBoundNode,
    DirectoryGate, FactRead, FileGuardGroup, LiteralScreen, RegexScreen, ScreenId,
    TokenRootPresence,
};
use super::concepts::vm_ir::ops::VmProgram;
use super::concepts::vm_ir::schema::{ClauseFastGate, CompiledRegex, RequiredNeedle, TrieId};
use super::concepts::vm_ir::trie::{
    DagResumeSpec, DirectPlan, FusedBucket, LeafOverride, TrieNode,
};
use crate::walk_runner::types::WalkRunnerScratch;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SemanticSummaryMask};
use ryo_language::{ByteSpan, Flag, KindBits, NameText, Offset, SyntaxAcceptance};
use ryo_plan::pattern_plan::types::{LineSpatialFilter, MatchCondition, MatchExtent};
use ryo_table::table::types::Count;

/// Zero-sized marker node type used on lexical-only walks (zero AST nodes ever allocated or fabricated).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LexicalNoNode;

/// Reusable per-worker scratch storage owned outside stateless [`DirectMatchServicePort`].
pub struct DirectMatchScratch<S> {
    /// Reusable provider-local parser storage (e.g., AST arena).
    pub(crate) storage: S,
    /// Reusable walk-runner scratch buffers.
    pub(crate) runner: WalkRunnerScratch,
}

impl<S> std::fmt::Debug for DirectMatchScratch<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DirectMatchScratch").finish_non_exhaustive()
    }
}

impl<S> DirectMatchScratch<S> {
    /// Construct worker scratch pairing provider storage `storage` with `runner`.
    pub(crate) const fn new(storage: S, runner: WalkRunnerScratch) -> Self {
        Self { storage, runner }
    }
}

/// Screening mode controlling whether pre-parse screening may skip opening a syntax tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScreenMode {
    /// Apply pre-parse path, literal, and regex screening before opening a syntax tree.
    Screened,
    /// Open the syntax tree unconditionally to collect full syntax and semantic diagnostics.
    Diagnosed,
}

/// Screening policy and profiling sink for one canonical `execute_and_extract` call.
#[derive(Debug)]
pub struct ExecutionOptions<'a> {
    /// Pre-parse screening policy (`Screened` or `Diagnosed`).
    pub mode: ScreenMode,
    /// Quiet or active profiling sink.
    pub profile: ProfileSink<'a>,
}

/// Bundled per-file inputs for streaming `DirectMatchServicePort::execute_and_extract_streaming`.
#[derive(Debug)]
pub struct StreamExecutionRequest<'a> {
    /// Compiled ordinary match program.
    pub program: &'a DirectProgram,
    /// Optional Stage-1 extraction program and output row buffer.
    pub extract: ExtractPlan<'a>,
    /// File path and host metadata.
    pub file: FileContext<'a>,
    /// Raw UTF-8 source bytes.
    pub source: ryo_language::author::types::ByteSlice<'a>,
    /// Screening policy and profiling sink.
    pub options: ExecutionOptions<'a>,
}

/// Complete canonical per-file execution outcome preserving honest syntax acceptance,
/// emitted findings, and collected syntax/semantic diagnostics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileExecutionOutcome {
    /// Honest syntax acceptance reported by the provider (never overwritten by lexical findings).
    pub acceptance: SyntaxAcceptance,
    /// Deduplicated Stage-1 findings emitted by the single canonical pipeline.
    pub hits: Vec<DirectHit>,
    /// Parser and semantic diagnostics collected during the single provider session.
    pub diagnostics: Vec<ByteSpan>,
}

/// Optional Stage-1 extraction program paired with ordinary matching inside one provider session.
#[derive(Debug)]
pub enum ExtractPlan<'a> {
    /// Ordinary matching only.
    None,
    /// Also extract Stage-1 summary rows during the same provider session, appending into `rows`.
    Extract {
        /// Compiled Stage-1 extraction program.
        program: &'a crate::compare::schema::ExtractProgram,
        /// Caller-owned output buffer receiving extracted summary rows.
        rows: &'a mut Vec<crate::compare::schema::ExtractedRow>,
    },
}

/// Optional profiling sink passed into canonical single-session execution.
#[derive(Debug)]
pub enum ProfileSink<'a> {
    /// Quiet unobserved execution.
    Quiet,
    /// Accumulate pure RyoQL execution counters into caller profile.
    Profiled(&'a mut ExecutionProfile),
}

/// File identity and host-supplied metadata for one evaluated file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileContext<'a> {
    /// Repository-relative UTF-8 file path.
    pub path: NameText<'a>,
    /// Whether the host marks this file as executable.
    pub executable: Flag,
    /// Logical module path assigned by host workspace layout, or empty if absent.
    pub module: NameText<'a>,
    /// Whether the host successfully read the file contents.
    pub readable: Flag,
}

impl<'a> From<NameText<'a>> for FileContext<'a> {
    #[inline]
    fn from(path: NameText<'a>) -> Self {
        Self {
            path,
            executable: Flag::Lowered,
            module: NameText(""),
            readable: Flag::Raised,
        }
    }
}

impl<'a> From<&'a str> for FileContext<'a> {
    #[inline]
    fn from(path: &'a str) -> Self {
        Self {
            path: NameText::from(path),
            executable: Flag::Lowered,
            module: NameText(""),
            readable: Flag::Raised,
        }
    }
}

/// Zero-copy borrowed UTF-8 source byte slice.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SourceBytes<'a>(pub(crate) &'a [u8]);

impl<'a> From<&'a [u8]> for SourceBytes<'a> {
    #[inline]
    fn from(bytes: &'a [u8]) -> Self {
        Self(bytes)
    }
}

/// Zero-copy borrowed slice of admitted-clause bitmask words.
#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub struct AdmittedMask<'a>(pub(crate) &'a [u64]);

/// Deduplication generation counter for trie multi-child dispatch.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DedupGen(pub(crate) u32);

/// Single 64-bit bitmask word for clause admission bitsets.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BitWord(pub(crate) u64);

/// Per-kind active/descend/token-cache flag byte.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KindFlagBits(pub(crate) u8);

/// Per-kind active root-token clause count.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KindTokCount(pub(crate) u16);

/// Fast-gate flag bitmask wrapper.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GateFlags(pub(crate) u8);

/// Monotonic nanosecond duration wrapper.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Nanos(pub(crate) u64);

/// Zero-based rule index inside a compiled pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RuleOrdinal(pub usize);

/// Zero-based flat clause index inside a compiled program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClauseId(pub(crate) usize);

/// Canonical structural identity of a matched node or token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeIdentity {
    /// Inclusive UTF-8 start byte offset.
    pub start: Offset,
    /// Exclusive UTF-8 end byte offset.
    pub end: Offset,
    /// Vocabulary kind code.
    pub kind: KindBits,
}

/// One published finding emitted by `DirectMatchServicePort`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DirectHit {
    /// Zero-based rule index inside the compiled pack.
    pub rule: RuleOrdinal,
    /// Canonical node/token identity for deterministic deduplication.
    pub id: NodeIdentity,
    /// Inclusive UTF-8 start byte offset of the finding span.
    pub start: Offset,
    /// Exclusive UTF-8 end byte offset of the finding span.
    pub end: Offset,
}

/// Zero-copy streaming sink receiving bounded deduplicated `DirectHit` chunks during evaluation.
pub trait DirectHitSink {
    /// Consume one non-empty deduplicated chunk of finalized `DirectHit`s.
    ///
    /// # Errors
    /// Propagates sink or walk errors to abort execution immediately.
    fn on_hits(&mut self, hits: &[DirectHit]) -> Result<(), WalkError>;
}

impl DirectHitSink for Vec<DirectHit> {
    #[inline]
    fn on_hits(&mut self, hits: &[DirectHit]) -> Result<(), WalkError> {
        self.extend_from_slice(hits);
        Ok(())
    }
}

/// Bitset of AST kind codes whose subtrees may contain active clause roots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DescendBits(pub(crate) [u64; 16]);

impl DescendBits {
    /// Create an empty descend bitset with no active kind bits.
    #[inline]
    #[must_use]
    pub const fn empty() -> Self {
        Self([0_u64; 16])
    }
}

/// Immutable per-file demand flags computed during pre-parse screening.
#[derive(Clone, Copy, Debug)]
pub struct FileScreenFlags {
    /// Bitset of AST kinds whose subtrees may contain active clause roots.
    pub file_descend: DescendBits,
    /// Whether kinds `>= 1024` must be descended.
    pub descend_unknown: Flag,
    /// Whether any admitted clause is a token-root clause.
    pub has_token_roots: Flag,
    /// Whether any admitted clause requires lexical tokens.
    pub needs_tokens: Flag,
    /// Whether any admitted clause requires CFG construction.
    pub needs_cfg: Flag,
    /// Whether any admitted clause inspects ancestor frames.
    pub file_needs_ancestors: Flag,
}

/// One compiled scalar or window condition with pre-collected fact reads.
#[derive(Clone, Debug)]
pub struct CompiledCondition {
    /// Lowered condition AST.
    pub(crate) condition: MatchCondition,
    /// Precompiled regex for `matches`/`excludes`/`glob`/`not glob`.
    pub(crate) regex: ConditionRegex,
    /// Pre-indexed tuple membership hash set.
    pub(crate) tuple_set: CompiledTupleSet,
    /// Precompiled regexes used inside `count_matches`/`distinct_matches`.
    pub(crate) expr_regexes: Box<[CompiledRegex]>,
    /// Provider syntax facts required to evaluate this condition.
    pub(crate) reads: Box<[FactRead]>,
    /// Precomputed static evaluation flags and `Op` slots avoiding per-hit AST walks.
    pub(crate) meta: ConditionMeta,
}

/// One compiled disjunctive `where (... or ...)` group.
#[derive(Clone, Debug)]
pub struct CompiledOrGroup(pub(crate) Box<[Box<[CompiledCondition]>]>);

/// Optional adjacent same-kind lexical token kind required by a clause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RequiredAdjacentToken {
    /// Clause does not require adjacent same-kind tokens.
    Any,
    /// Clause requires at least one pair of adjacent tokens of this kind.
    Kind(KindBits),
}

/// Physical row operator selected once after structural predicate pushdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowStrategy {
    /// No expansion or ordered state.
    Scalar,
    /// Expand collections or paths and publish surviving rows.
    Expand,
    /// Group by the extent anchor.
    Group,
    /// Emit every occurrence after the earliest matching textual fact.
    Repeated(FactRead),
    /// Evaluate file-order expressions before any group windows.
    File,
}

/// Fast-gate flag: clause has hoisted scoped ancestor guards checked against `active_guards`.
pub(crate) const FG_HAS_SCOPED_GUARDS: u8 = 1 << 6;

/// Positive (`req`) and negative (`forbid`) hoisted scoped-ancestor guard bitmasks for one clause.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ClauseScopedGuards {
    /// Bitmask of scoped ancestor guards that MUST be active (`1`) for this clause to match.
    pub(crate) req: u64,
    /// Bitmask of scoped ancestor guards that MUST be inactive (`0`) for this clause to match.
    pub(crate) forbid: u64,
}

impl ClauseScopedGuards {
    /// Empty guard mask imposing no scoped ancestor constraints.
    pub(crate) const EMPTY: Self = Self { req: 0, forbid: 0 };
}

/// Pack-wide deduplicated closed ancestor guard evaluated once per entered trigger scope.
#[derive(Clone, Debug)]
pub(crate) struct ScopedAncestorGuard {
    /// Sorted syntax kinds on which this guard is evaluated upon scope enter.
    pub(crate) trigger_kinds: Box<[KindBits]>,
    /// Optional immediate-parent kind prefilter mask (`ancestors[len - 1]`).
    pub(crate) parent_mask: KindMask,
    /// Raised when `parent_mask` must be satisfied before executing `clause`.
    pub(crate) has_parent_mask: Flag,
    /// Optional grandparent kind prefilter mask (`ancestors[len - 2]`).
    pub(crate) grandparent_mask: KindMask,
    /// Raised when `grandparent_mask` must be satisfied before executing `clause`.
    pub(crate) has_grandparent_mask: Flag,
    /// Zero-capture compiled probe clause evaluated on matching trigger nodes.
    pub(crate) clause: CompiledClause,
}

/// One compiled clause inside a `DirectProgram`.
#[derive(Clone, Debug)]
pub struct CompiledClause {
    /// Owning zero-based rule ordinal.
    pub(crate) rule: RuleOrdinal,
    /// Zero-based clause ordinal inside the owning rule.
    pub(crate) clause_in_rule: Count,
    /// Lowered flat register bytecode program.
    pub(crate) vm: VmProgram,
    /// Required pre-filter needles on the root anchor.
    pub(crate) root_needles: Box<[RequiredNeedle]>,
    /// Token-root metadata if this clause anchors on lexical tokens.
    pub(crate) token_root: TokenRootPresence,
    /// Spatial AST filter for `line` root clauses (`inside`/`outside`).
    pub(crate) line_spatial: LineSpatialFilter,
    /// Dense compile-time deduplicated spatial containment set reference.
    pub(crate) spatial_ref: ClauseSpatialRef,
    /// Deduplicated `ancestor_count(slot, kinds)` queries evaluated incrementally at capture time.
    pub(crate) anc_count_queries: Box<[AncCountQuery]>,
    /// Emitted finding span extent strategy.
    pub(crate) extent: MatchExtent,
    /// Cheap file-level guards evaluated before parsing.
    pub(crate) file_guards: Box<[CompiledCondition]>,
    /// Disjunctive file-level guards evaluated before parsing.
    pub(crate) file_or_groups: Box<[CompiledOrGroup]>,
    /// Post-structural scalar and window conditions.
    pub(crate) conditions: Box<[CompiledCondition]>,
    /// Post-structural disjunctive condition groups.
    pub(crate) or_groups: Box<[CompiledOrGroup]>,
    /// Finding suppression or comment-audit policy.
    pub(crate) policy: CompiledPolicy,
    /// Conjunctive literal screen groups (`ScreenId` disjunctions).
    pub(crate) literal_groups: Box<[Box<[ScreenId]>]>,
    /// Conjunctive regex screen identifiers.
    pub(crate) regex_ids: Box<[ScreenId]>,
    /// Raised when this clause requires lexical tokens.
    pub(crate) needs_tokens: Flag,
    /// Raised when this clause requires CFG reachability.
    pub(crate) needs_cfg: Flag,
    /// How this clause consumes its structural matches.
    pub(crate) rows: RowStrategy,
    /// Raised when any shape inspects `field_index`.
    pub(crate) uses_index: Flag,
    /// Sorted capture slots with an observable field ordinal.
    pub(crate) indexed_slots: Box<[Count]>,
    /// 128-bit ASCII first-byte mask on the root anchor.
    pub(crate) first_byte: [u64; 2],
    /// Raised when matching the root anchor reads child/descendant tokens.
    pub(crate) root_needs_tokens: Flag,
    /// Raised when matching the root anchor reuses parent-cached tokens.
    pub(crate) reuses_root_tokens: Flag,
    /// Raised when this clause inspects parent or ancestor frames.
    pub(crate) needs_ancestors: Flag,
    /// Raised when this clause belongs to a rule's exclude set.
    pub(crate) exclude_in_root: Flag,
    /// Positive conjunctive file-level semantic summary bits required for this clause to match.
    pub(crate) required_semantic: SemanticSummaryMask,
    /// 256-bit required single-kind node presence mask.
    pub(crate) req_node_mask: KindMask,
    /// Raised when `req_node_mask` has at least one required bit.
    pub(crate) req_node_mask_any: Flag,
    /// 256-bit required single-kind token presence mask.
    pub(crate) req_token_mask: KindMask,
    /// Raised when `req_token_mask` has at least one required bit.
    pub(crate) req_token_mask_any: Flag,
    /// Multi-alternative required node kind groups.
    pub(crate) required_node_kinds: Box<[Box<[KindBits]>]>,
    /// Multi-alternative required token kind groups.
    pub(crate) required_token_kinds: Box<[Box<[KindBits]>]>,
    /// Required adjacent same-kind token kind, if any.
    pub(crate) required_adj_token_kind: RequiredAdjacentToken,
    /// Bitset of AST kinds whose subtrees may contain this clause's root anchor.
    pub(crate) descend_bits: DescendBits,
    /// Raised when unknown kinds (`>= 1024`) must be descended.
    pub(crate) descend_unknown: Flag,
    /// Hoisted scoped ancestor guard bitmasks (`req`/`forbid`) checked at `DecisionDag` leaves.
    pub(crate) scoped_guards: ClauseScopedGuards,
}

/// Opaque compiled execution tables owned by `DirectProgram`.
#[derive(Clone, Debug)]
pub struct DirectProgramBody {
    /// Flat array of all compiled emit and exclude clauses.
    pub(crate) clauses: Box<[CompiledClause]>,
    /// Parallel compact pre-matcher fast gates indexed by `ClauseId`.
    pub(crate) fast_gates: Box<[ClauseFastGate]>,
    /// Contiguous arena of fused `DispatchTrie` nodes.
    pub(crate) trie_arena: Box<[TrieNode]>,
    /// Deduplicated direct-emit slot-binding plans referenced by `TrieNode::DirectLeaf` and `Leaf`.
    pub(crate) direct_plans: Box<[DirectPlan]>,
    /// Deduplicated prefix-handoff specs referenced by `TrieNode::ResumeLeaf` and `Leaf`.
    pub(crate) resume_specs: Box<[DagResumeSpec]>,
    /// Flat arena of sorted `(cid, LeafOverride)` slices referenced by `TrieNode::Leaf`.
    pub(crate) leaf_overrides: Box<[(u16, LeafOverride)]>,
    /// Root `TrieId` for emit clauses indexed by AST kind code.
    pub(crate) kind_tries: Box<[TrieId]>,
    /// Root `TrieId` for exclude clauses indexed by AST kind code.
    pub(crate) exclude_kind_tries: Box<[TrieId]>,
    /// Per-rule list of exclude clause ordinals.
    pub(crate) rule_exclude_clauses: Box<[Box<[ClauseId]>]>,
    /// Indexed binding-root clauses grouped by `BindingNodeFilter` (empty when provider lacks `binding_root_axis`).
    pub(crate) binding_root_clauses: Box<[BindingRootClause]>,
    /// Raised iff at least one compiled clause has a non-empty `required_semantic` mask.
    pub(crate) any_semantic_summary: Flag,
    /// AST-owned (non-flat) token-root fused dispatch buckets indexed by token kind code.
    pub(crate) node_token_dispatch: Box<[FusedBucket]>,
    /// AST-owned (non-flat) wildcard-kind token-root fused dispatch bucket.
    pub(crate) node_any_token_dispatch: FusedBucket,
    /// Flat token-root fused dispatch buckets indexed by token kind code.
    pub(crate) flat_token_dispatch: Box<[FusedBucket]>,
    /// Flat token-root fused dispatch bucket for wildcard-kind token clauses.
    pub(crate) flat_any_token_dispatch: FusedBucket,
    /// All token-root clause ordinals.
    pub(crate) token_root_clauses: Box<[ClauseId]>,
    /// File-root clause ordinals.
    pub(crate) file_clauses: Box<[ClauseId]>,
    /// Fused line-root dispatch bucket (discriminated on the target line itself).
    pub(crate) line_dispatch: FusedBucket,
    /// Fused line-root dispatch bucket discriminated on the preceding line (`Prev` -> target `i + 1`).
    pub(crate) line_prev_dispatch: FusedBucket,
    /// Fused line-root dispatch bucket discriminated on the following line (`Next` -> target `i - 1`).
    pub(crate) line_next_dispatch: FusedBucket,
    /// Deduplicated compile-time spatial AST kind sets indexed by `SpatialSetId`.
    pub(crate) spatial_sets: Box<[Box<[KindBits]>]>,
    /// Deduplicated file-guard evaluation groups.
    pub(crate) file_guard_groups: Box<[FileGuardGroup]>,
    /// Precomputed baseline admission state and screened-clause delta tables.
    pub(crate) base_admit: BaseAdmitState,
    /// Pack-wide directory prefix gate.
    pub(crate) directory_gate: DirectoryGate,
    /// Pack-wide pre-parse literal screening automaton.
    pub(crate) literal_screen: LiteralScreen,
    /// Pack-wide pre-parse regex screening table.
    pub(crate) regex_screen: RegexScreen,
    /// Pack-wide comment suppression/audit directive grammar.
    pub(crate) comment_grammar: CommentDirectiveGrammar,
    /// Per-rule flag raised when all emit clauses are syntax-independent (file/line/lexical-only).
    pub(crate) syntax_independent_rules: Box<[Flag]>,
    /// Per-rule flag raised when finalized hits can stream out in bounded chunks with inline dedup.
    pub(crate) rule_chunk_streamable: Box<[Flag]>,
    /// Raised when at least one compiled clause evaluates `ancestor_count`.
    pub(crate) has_anc_count_queries: Flag,
    /// Deduplicated closed ancestor guards (`0..64`) evaluated once per scope enter.
    pub(crate) scoped_guards: Box<[ScopedAncestorGuard]>,
    /// Dense per-kind bitmask of `scoped_guards` indices triggered upon entering that AST kind.
    pub(crate) scoped_guard_kind_masks: Box<[u64]>,
}

impl DirectProgramBody {
    /// Return `Flag::Raised` iff `rule` consists solely of syntax-independent file/line/lexical clauses.
    #[inline]
    pub(crate) fn is_rule_syntax_independent(&self, rule: RuleOrdinal) -> Flag {
        match self.syntax_independent_rules.get(rule.0) {
            Some(&flag) => flag,
            None => Flag::Lowered,
        }
    }

    /// Return `Flag::Raised` iff finalized hits of `rule` are guaranteed chunk-local for dedup
    /// and free of exclusions, `MatchExtent::First`, windows, and audit interactions.
    #[inline]
    pub(crate) fn is_rule_chunk_streamable(&self, rule: RuleOrdinal) -> Flag {
        match self.rule_chunk_streamable.get(rule.0) {
            Some(&flag) => flag,
            None => Flag::Lowered,
        }
    }
}

/// Immutable compiled direct-pull program shared across worker threads.
#[derive(Clone, Debug)]
pub struct DirectProgram {
    /// Opaque compiled execution tables.
    pub body: DirectProgramBody,
    /// Static pack-wide RyoQL cost profile (`EXPLAIN`).
    pub profile: ProgramProfile,
}

/// One bound capture slot recorded during structural matching.
#[derive(Clone, Copy, Debug)]
pub struct BoundSlot<Node> {
    /// Zero-based capture slot ordinal.
    pub(crate) slot: Count,
    /// Canonical structural identity of the bound node or token.
    pub(crate) id: NodeIdentity,
    /// Inclusive UTF-8 start byte offset.
    pub(crate) start: Offset,
    /// Exclusive UTF-8 end byte offset.
    pub(crate) end: Offset,
    /// Zero-based positional index within parent's field children.
    pub(crate) field_index: Count,
    /// Underlying AST node, token, or leaf handle.
    pub(crate) node: DirectBoundNode<Node>,
    /// Optional reference to captured ancestor kind chain.
    pub(crate) anc_ref: AncKindsRef,
}
