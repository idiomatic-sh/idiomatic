//! Compile-time (`ProgramProfile`) and live execution (`ExecutionProfile`, `WalkBreakdown`,
//! `MatcherBreakdown`) profiling data contracts for `direct_match`.

use super::dag_contract::DagCoverageSummary;
use super::{DirectProgram, RuleOrdinal};
use ryo_language::{KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{MatchElement, Navigation, PlanProfile, Seal};
use ryo_table::table::types::Count;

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
    /// Compile-time `DecisionDag` fusion coverage audit and any unfused `DagRequired` op stop sites.
    pub dag_coverage: DagCoverageSummary,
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
            dag_coverage: DagCoverageSummary::empty(),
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
