//! Pure compiled program, profile, and hit data contracts for `direct_match`.

pub mod hit_slab;
pub(crate) mod internal;

use self::internal::{
    AncCountQuery, AncKindsRef, BaseAdmitState, ClauseSpatialRef, CommentDirectiveGrammar,
    CompiledPolicy, CompiledTupleSet, ConditionMeta, ConditionRegex, DirectBoundNode,
    DirectoryGate, FactRead, FileGuardGroup, LiteralScreen, RegexScreen, ScreenId,
    TokenRootPresence,
};
use super::concepts::vm_ir::ops::VmProgram;
use super::concepts::vm_ir::schema::{ClauseFastGate, CompiledRegex, RequiredNeedle, TrieId};
use super::concepts::vm_ir::trie::{FusedBucket, TrieNode};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{ByteSpan, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    LineSpatialFilter, MatchCondition, MatchElement, MatchExtent, Navigation, PlanProfile, Seal,
};
use ryo_table::table::types::Count;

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
#[derive(Clone, Copy, Debug)]
pub enum ExtractPlan<'a> {
    /// Ordinary matching only.
    None,
    /// Also extract Stage-1 summary rows during the same provider session.
    Extract(&'a crate::compare::schema::ExtractProgram),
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
    /// Raised when any condition uses a file-level window aggregate.
    pub(crate) has_window: Flag,
    /// Raised when any shape inspects `field_index`.
    pub(crate) uses_index: Flag,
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
}

/// Whether granular matcher sub-operation timing is active for the current node step.
#[derive(Debug)]
pub enum MatcherTiming<'a> {
    /// Unobserved hot path (zero timing overhead).
    Unobserved,
    /// Granular breakdown accumulator owned by `ProfiledObserver`.
    Active(&'a mut MatcherBreakdown),
}

/// One high-fanout AST/token anchor kind in a compiled pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KindFanout {
    /// Vocabulary kind code.
    pub kind: KindBits,
    /// Number of clauses dispatched on this kind.
    pub clauses: Count,
}

/// Mapping from a flat compiled clause ordinal back to its owning rule and local clause index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClauseOwner {
    /// Owning zero-based rule index.
    pub rule: RuleOrdinal,
    /// Zero-based clause index within the owning rule.
    pub clause_in_rule: Count,
}

/// Compact target-kind summary for a clause's first structural navigation edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TargetKindSummary {
    /// Edge targets any syntax kind or a multi-kind disjunction.
    AnyOrMulti,
    /// Edge targets a single specific syntax kind code.
    Single(KindBits),
}

/// Canonical classification of a clause's first structural or fact-read step after root dispatch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FirstStepSignature {
    /// Root-level pushed syntax fact read executed before outgoing edges.
    RootFact(SyntaxProperty),
    /// First outgoing structural navigation edge in hoisted execution order.
    Edge {
        /// Navigation axis traversed from the root node.
        navigation: Navigation,
        /// Quantifier seal applied to the first edge.
        seal: Seal,
        /// Target element domain (`Node`, `Token`, `Element`, `File`, `Line`).
        target_element: MatchElement,
        /// Single target kind code when unique, otherwise [`TargetKindSummary::AnyOrMulti`].
        target_kind: TargetKindSummary,
    },
    /// Root-level operator tag test with no root fact test or outgoing edge.
    RootTag,
    /// Root-level exact source text or operator spelling test with no root fact test or edge.
    RootTextOrOp,
    /// Root-level regex predicate with no root fact test or outgoing edge.
    RootRegex,
    /// Root kind match only (no root fact test, outgoing edge, or local predicate).
    RootOnly,
}

/// High-fanout `(root_kind, first_step)` group where multiple clauses share the same initial read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharedPrefixGroup {
    /// Root syntax kind code shared by every clause in this group.
    pub root_kind: KindBits,
    /// Shared first structural edge or fact-read signature executed from `root_kind`.
    pub first_step: FirstStepSignature,
    /// Number of clauses in the pack sharing `(root_kind, first_step)`.
    pub clause_count: Count,
}

/// Static compile-time summary of pre-parse screening coverage, compiled automata, and pruning ROI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenSummary {
    /// Clauses actively gated by at least one literal, regex, or file screen after pruning and compaction.
    pub screened_clauses: Count,
    /// Clauses with no active pre-parse or file screen after pruning and compaction.
    pub unscreened_clauses: Count,
    /// Total compiled literal screening lanes (`chunks` + `single_bytes` + `finders` + `non_ascii`).
    pub literal_lanes: Count,
    /// Compiled multi-needle SIMD Aho-Corasick literal chunks.
    pub literal_chunks: Count,
    /// Compiled single-byte `memchr` literal lanes.
    pub literal_single_bytes: Count,
    /// Compiled single-needle `memmem` literal finder lanes.
    pub literal_finders: Count,
    /// Compiled fused multi-pattern `GeneralRegexChunk` sets.
    pub general_regex_chunks: Count,
    /// Total live `General` regex screen patterns packed across `general_regex_chunks`.
    pub general_regex_patterns: Count,
    /// Compiled ASCII case-insensitive word screening chunks.
    pub ci_regex_chunks: Count,
    /// Clauses whose literal screens were dropped by `UnscreenedPackPruner`.
    pub pruned_literal_clauses: Count,
    /// Clauses whose literal screens were narrowed to lazy high-selectivity groups by `UnscreenedPackPruner`.
    pub lazy_recovered_clauses: Count,
    /// Clauses that had one or more regex screens dropped by `UnscreenedPackPruner`.
    pub pruned_regex_clauses: Count,
    /// Total clause-level literal screen groups dropped by `UnscreenedPackPruner`.
    pub pruned_literal_groups: Count,
    /// Total clause-level regex screen references dropped by `UnscreenedPackPruner`.
    pub pruned_regex_refs: Count,
}

impl ScreenSummary {
    /// Create a zeroed screening ROI summary.
    #[inline]
    #[must_use = "returns a zeroed screening summary"]
    pub const fn empty() -> Self {
        Self {
            screened_clauses: Count(0),
            unscreened_clauses: Count(0),
            literal_lanes: Count(0),
            literal_chunks: Count(0),
            literal_single_bytes: Count(0),
            literal_finders: Count(0),
            general_regex_chunks: Count(0),
            general_regex_patterns: Count(0),
            ci_regex_chunks: Count(0),
            pruned_literal_clauses: Count(0),
            lazy_recovered_clauses: Count(0),
            pruned_regex_clauses: Count(0),
            pruned_literal_groups: Count(0),
            pruned_regex_refs: Count(0),
        }
    }
}

/// Static pack-wide RyoQL cost profile (`EXPLAIN`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgramProfile {
    /// Total compiled rules.
    pub rules: Count,
    /// Total compiled clauses.
    pub clauses: Count,
    /// Clauses gated by at least one pre-parse screen.
    pub screened_clauses: Count,
    /// Clauses without any pre-parse screen.
    pub unscreened_clauses: Count,
    /// Clauses with token or element root anchors.
    pub token_root_clauses: Count,
    /// Clauses requiring lexical tokens.
    pub token_needing_clauses: Count,
    /// Clauses requiring CFG reachability.
    pub cfg_needing_clauses: Count,
    /// Clauses using window aggregates.
    pub window_clauses: Count,
    /// Keyed sibling edges.
    pub keyed_sibling_edges: Count,
    /// Unkeyed sibling edges.
    pub unkeyed_sibling_edges: Count,
    /// Descendant scan edges.
    pub descendant_edges: Count,
    /// Ancestor edges.
    pub ancestor_edges: Count,
    /// Largest single-kind root dispatch bucket size.
    pub max_anchor_fanout: Count,
    /// Single-slot fact predicates pushed down into `CompiledShape::fact_tests`.
    pub pushed_fact_predicates: Count,
    /// Fact-reading conditions remaining post-structural in `evaluator`.
    pub unpushed_fact_predicates: Count,
    /// Highest-fanout anchor kinds sorted descending by clause count.
    pub high_fanout_kinds: Box<[KindFanout]>,
    /// Owner rule and local index for every flat compiled clause.
    pub clause_owners: Box<[ClauseOwner]>,
    /// Rules with at least one unscreened clause.
    pub unscreened_rules: Box<[RuleOrdinal]>,
    /// Rules with at least one token-root clause.
    pub token_root_rules: Box<[RuleOrdinal]>,
    /// Rules with at least one unkeyed sibling edge.
    pub unkeyed_sibling_rules: Box<[RuleOrdinal]>,
    /// Rules with at least one descendant edge.
    pub descendant_rules: Box<[RuleOrdinal]>,
    /// Rules requiring CFG analysis.
    pub cfg_rules: Box<[RuleOrdinal]>,
    /// Per-rule static RyoQL profiles.
    pub rule_profiles: Box<[PlanProfile]>,
    /// Top shared `(root_kind, first_step)` groups with `clause_count >= 2` sorted descending by fusion opportunity.
    pub shared_prefix_groups: Box<[SharedPrefixGroup]>,
    /// Static compile-time pre-parse screening coverage, compiled lane/chunk counts, and pruning ROI.
    pub screen_summary: ScreenSummary,
}

impl ProgramProfile {
    /// Create a zeroed static pack cost profile with empty summary slices.
    #[inline]
    #[must_use]
    pub fn empty() -> Self {
        Self {
            rules: Count(0),
            clauses: Count(0),
            screened_clauses: Count(0),
            unscreened_clauses: Count(0),
            token_root_clauses: Count(0),
            token_needing_clauses: Count(0),
            cfg_needing_clauses: Count(0),
            window_clauses: Count(0),
            keyed_sibling_edges: Count(0),
            unkeyed_sibling_edges: Count(0),
            descendant_edges: Count(0),
            ancestor_edges: Count(0),
            max_anchor_fanout: Count(0),
            pushed_fact_predicates: Count(0),
            unpushed_fact_predicates: Count(0),
            high_fanout_kinds: Box::new([]),
            clause_owners: Box::new([]),
            unscreened_rules: Box::new([]),
            token_root_rules: Box::new([]),
            unkeyed_sibling_rules: Box::new([]),
            descendant_rules: Box::new([]),
            cfg_rules: Box::new([]),
            rule_profiles: Box::new([]),
            shared_prefix_groups: Box::new([]),
            screen_summary: ScreenSummary::empty(),
        }
    }
}

/// Per-concept nanosecond breakdown inside `matcher` (recorded only under `execute_profiled`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatcherBreakdown {
    /// Local predicate, `fact_tests`, `join_tests`, and regex checks.
    pub local_ns: u64,
    /// `child` and `field` axis navigation.
    pub child_ns: u64,
    /// `contains` descendant DFS navigation.
    pub desc_ns: u64,
    /// `parent`, `nearest`, and `ancestor` axis navigation.
    pub anc_ns: u64,
    /// Unkeyed sibling navigation (`after`, `before`, `prev`, `prior`, `next`, `leading`).
    pub sib_ns: u64,
    /// Keyed sibling hash-index build and probe.
    pub keyed_sib_ns: u64,
}

impl MatcherBreakdown {
    /// Create a zeroed matcher nanosecond breakdown.
    #[inline]
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            local_ns: 0,
            child_ns: 0,
            desc_ns: 0,
            anc_ns: 0,
            sib_ns: 0,
            keyed_sib_ns: 0,
        }
    }
}

/// Granular nanosecond decomposition of `walk_ms` (recorded only under `execute_profiled`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WalkBreakdown {
    /// Total wall time spent inside `walk_tree`.
    pub total_walk_ns: u64,
    /// Total wall time spent inside `DirectMatchVisitor::visit`.
    pub visitor_ns: u64,
    /// Time spent preloading `root_facts` and child `KindMask`.
    pub preload_ns: u64,
    /// Time spent inside `ClauseHotGate` screening loop.
    pub hot_gate_ns: u64,
    /// Time spent inside `MatcherSession::match_root`.
    pub match_root_ns: u64,
    /// Time spent inside token-root scanning and `match_token_root`.
    pub token_root_ns: u64,
    /// Per-concept matcher sub-breakdown.
    pub matcher: MatcherBreakdown,
}

impl WalkBreakdown {
    /// Create a zeroed walk nanosecond breakdown.
    #[inline]
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            total_walk_ns: 0,
            visitor_ns: 0,
            preload_ns: 0,
            hot_gate_ns: 0,
            match_root_ns: 0,
            token_root_ns: 0,
            matcher: MatcherBreakdown::empty(),
        }
    }
}

/// Live RyoQL execution counters accumulated by `DirectMatchServicePort::execute_profiled`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExecutionProfile {
    /// Total files seen.
    pub files_seen: Count,
    /// Files screened out before parsing.
    pub files_screened_out: Count,
    /// Files parsed into live syntax trees.
    pub files_parsed: Count,
    /// Total AST nodes visited.
    pub nodes_visited: Count,
    /// Total clause anchor dispatches.
    pub anchor_dispatches: Count,
    /// Total structural candidate hits.
    pub structural_hits: Count,
    /// Total emitted deduplicated findings.
    pub emitted_hits: Count,
    /// Granular `walk_ms` decomposition across DFS, hot-gate, and matcher concepts.
    pub walk: WalkBreakdown,
    /// Per-rule anchor dispatches.
    pub per_rule_dispatches: Vec<Count>,
    /// Per-rule surviving structural hits.
    pub per_rule_hits: Vec<Count>,
    /// Per-rule emitted findings.
    pub per_rule_emitted: Vec<Count>,
    /// Per-rule nanoseconds spent matching.
    pub per_rule_ns: Vec<u64>,
    /// Per-clause anchor dispatches.
    pub per_clause_dispatches: Vec<Count>,
    /// Per-clause surviving structural hits.
    pub per_clause_hits: Vec<Count>,
    /// Per-clause nanoseconds spent matching.
    pub per_clause_ns: Vec<u64>,
    /// Per-AST-kind visited node count.
    pub per_kind_nodes: Vec<Count>,
    /// Per-AST-kind `fast_gate` invocation count.
    pub per_kind_fast_gate: Vec<Count>,
    /// Per-AST-kind `matcher` dispatch count.
    pub per_kind_dispatches: Vec<Count>,
    /// Per-AST-kind nanoseconds spent in trie + fast-gate screening.
    pub per_kind_gate_ns: Vec<u64>,
    /// Per-AST-kind nanoseconds spent in matcher execution.
    pub per_kind_match_ns: Vec<u64>,
}

impl ExecutionProfile {
    /// Create a zeroed execution profile with empty per-rule, per-clause, and per-kind vectors.
    #[inline]
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            files_seen: Count(0),
            files_screened_out: Count(0),
            files_parsed: Count(0),
            nodes_visited: Count(0),
            anchor_dispatches: Count(0),
            structural_hits: Count(0),
            emitted_hits: Count(0),
            walk: WalkBreakdown::empty(),
            per_rule_dispatches: Vec::new(),
            per_rule_hits: Vec::new(),
            per_rule_emitted: Vec::new(),
            per_rule_ns: Vec::new(),
            per_clause_dispatches: Vec::new(),
            per_clause_hits: Vec::new(),
            per_clause_ns: Vec::new(),
            per_kind_nodes: Vec::new(),
            per_kind_fast_gate: Vec::new(),
            per_kind_dispatches: Vec::new(),
            per_kind_gate_ns: Vec::new(),
            per_kind_match_ns: Vec::new(),
        }
    }
}

impl From<&DirectProgram> for ExecutionProfile {
    fn from(program: &DirectProgram) -> Self {
        let rule_count = program.profile.rules.0;
        let clause_count = program.profile.clauses.0;
        Self {
            per_rule_dispatches: vec![Count(0); rule_count],
            per_rule_hits: vec![Count(0); rule_count],
            per_rule_emitted: vec![Count(0); rule_count],
            per_rule_ns: vec![0; rule_count],
            per_clause_dispatches: vec![Count(0); clause_count],
            per_clause_hits: vec![Count(0); clause_count],
            per_clause_ns: vec![0; clause_count],
            ..Self::empty()
        }
    }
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
    /// Root `TrieId` for emit clauses indexed by AST kind code.
    pub(crate) kind_tries: Box<[TrieId]>,
    /// Root `TrieId` for exclude clauses indexed by AST kind code.
    pub(crate) exclude_kind_tries: Box<[TrieId]>,
    /// Per-rule list of exclude clause ordinals.
    pub(crate) rule_exclude_clauses: Box<[Box<[ClauseId]>]>,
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
    /// Raised when at least one compiled clause evaluates `ancestor_count`.
    pub(crate) has_anc_count_queries: Flag,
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
