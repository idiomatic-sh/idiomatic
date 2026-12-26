//! Pure compiled program, IR, trie, VM, profile, and hit data contracts for `direct_match`.

use super::concepts::vm_ir::schema::{
    CapturePattern, ClauseFastGate, CompiledFactTest, CompiledFieldIndexTest, CompiledJoinTest,
    CompiledRegex, EdgeId, KeyOrderGuard, LineExact, OpSpellingFilter, RequiredNeedle, TrieId,
    TrieNode, VmProgram,
};
use aho_corasick::AhoCorasick;
use memchr::memmem::Finder;
use regex::bytes::Regex;
use rustc_hash::FxHashSet;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SyntaxToken, TokenSelection};
use ryo_language::{Flag, KindBits, NameText, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, LineSpatialFilter, MatchCondition, MatchElement, MatchExtent,
    Navigation, PlanProfile, PolicyRequest, Seal,
};
use ryo_table::table::types::Count;

/// Maximum number of live lexically-scoped node/token registers in one VM frame.
pub(crate) const MAX_VM_REGS: usize = 24;

/// Maximum number of bound capture slots in one match row.
pub(crate) const MAX_VM_SLOTS: usize = 24;

/// Fast-gate flag: clause has a maximum end byte offset bound.
pub(crate) const FG_HAS_MAX_END: u8 = 1 << 0;
/// Fast-gate flag: clause has an ASCII first-byte mask.
pub(crate) const FG_HAS_FIRST_BYTE: u8 = 1 << 1;
/// Fast-gate flag: clause has required root needles.
pub(crate) const FG_HAS_NEEDLES: u8 = 1 << 2;
/// Fast-gate flag: clause requires a preceding sibling.
pub(crate) const FG_NEEDS_PREV: u8 = 1 << 3;
/// Fast-gate flag: clause requires a following sibling.
pub(crate) const FG_NEEDS_NEXT: u8 = 1 << 4;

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

impl Default for FileContext<'_> {
    #[inline]
    fn default() -> Self {
        Self {
            path: NameText(""),
            executable: Flag::Lowered,
            module: NameText(""),
            readable: Flag::Raised,
        }
    }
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
        Self::from(NameText::from(path))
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DedupGen(pub(crate) u32);

/// Single 64-bit bitmask word for clause admission bitsets.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct BitWord(pub(crate) u64);

/// Per-kind active/descend/token-cache flag byte.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct KindFlagBits(pub(crate) u8);

/// Per-kind active root-token clause count.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct KindTokCount(pub(crate) u16);

/// Fast-gate flag bitmask wrapper.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct GateFlags(pub(crate) u8);

/// Single byte value wrapper for typed signatures.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ByteVal(pub(crate) u8);

/// Monotonic nanosecond duration wrapper.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Nanos(pub(crate) u64);

/// Zero-based rule index inside a compiled pack.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RuleOrdinal(pub usize);

/// Zero-based flat clause index inside a compiled program.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClauseId(pub(crate) usize);

/// Index into a literal or regex screen pattern table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct ScreenId(pub(crate) usize);

/// Borrowed UTF-8 bytes extracted from a textual `SyntaxValue`.
pub(crate) enum FactBytes<'a> {
    Absent,
    Bytes(&'a [u8]),
}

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

#[derive(Clone, Copy, Debug)]
pub(crate) enum MaxByteOffset {
    Unbounded,
    AtMost(Offset),
}

#[derive(Clone, Debug)]
pub(crate) enum ConditionRegex {
    None,
    Pattern(Box<CompiledRegex>),
}

/// Pre-indexed length-prefixed tuple lookup table for O(1) `(a, b, ...) in @TABLE` checks.
#[derive(Clone, Debug)]
pub(crate) enum CompiledTupleSet {
    None,
    Indexed(Box<FxHashSet<Box<[u8]>>>),
}

/// Bitset of AST kind codes whose subtrees may contain active clause roots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DescendBits(pub(crate) [u64; 16]);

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct FactRead {
    pub(crate) slot: Count,
    pub(crate) property: SyntaxProperty,
}

#[derive(Clone, Debug)]
pub(crate) enum CompiledPolicy {
    Unconditional,
    Suppress(PolicyRequest),
    Comments(Box<[Box<str>]>),
    AuditComments(Box<[Box<str>]>),
}

/// Whether a token-root clause carries an unanchored pre-scan regex guard.
#[derive(Clone, Debug)]
pub(crate) enum TokenRootPattern {
    Any,
    Unanchored(Box<Regex>),
}

/// Compact runtime metadata retained only for token-root clauses.
#[derive(Clone, Debug)]
pub(crate) struct TokenRootMeta {
    pub(crate) kinds: Box<[KindBits]>,
    pub(crate) whole_tokens: Flag,
    pub(crate) unanchored_regex: TokenRootPattern,
}

/// Whether a clause anchors on AST nodes or lexical tokens.
#[derive(Clone, Debug)]
pub(crate) enum TokenRootPresence {
    NodeOnly,
    Token(TokenRootMeta),
}

#[derive(Clone, Debug)]
pub(crate) struct CompiledShape {
    pub(crate) element: MatchElement,
    pub(crate) kinds: Box<[KindBits]>,
    pub(crate) kind_mask: TokenSelection,
    pub(crate) tags: Box<[KindBits]>,
    pub(crate) op_spellings: OpSpellingFilter,
    pub(crate) exclude_op_spellings: Box<[Box<[u8]>]>,
    pub(crate) source_one_of: Box<[Box<[Box<[u8]>]>]>,
    pub(crate) exclude_source_one_of: Box<[Box<[u8]>]>,
    pub(crate) field_index_tests: Box<[CompiledFieldIndexTest]>,
    pub(crate) fact_tests: Box<[CompiledFactTest]>,
    pub(crate) fact_or_tests: Box<[Box<[CompiledFactTest]>]>,
    pub(crate) join_tests: Box<[CompiledJoinTest]>,
    pub(crate) matches: Box<[CompiledRegex]>,
    pub(crate) excludes: Box<[CompiledRegex]>,
    pub(crate) required_needles: Box<[RequiredNeedle]>,
    pub(crate) line_head: Flag,
    pub(crate) line_exact: LineExact,
    pub(crate) capture: CaptureMode,
    pub(crate) capture_pattern: CapturePattern,
    pub(crate) edges: Box<[CompiledEdge]>,
    pub(crate) has_captures: Flag,
    pub(crate) uses_index: Flag,
    pub(crate) requires_after: Flag,
    pub(crate) requires_before: Flag,
    pub(crate) needs_parent: Flag,
}

#[derive(Clone, Debug)]
pub(crate) struct CompiledEdge {
    pub(crate) id: EdgeId,
    pub(crate) navigation: Navigation,
    pub(crate) through: EdgePath,
    pub(crate) seal: Seal,
    pub(crate) key: EdgeKey,
    pub(crate) order_guard: KeyOrderGuard,
    pub(crate) skip_descend_mask: KindMask,
    pub(crate) row_independent: Flag,
    pub(crate) target: CompiledShape,
}

/// One compiled scalar or window condition with pre-collected fact reads.
#[derive(Clone, Debug)]
pub struct CompiledCondition {
    pub(crate) condition: MatchCondition,
    pub(crate) regex: ConditionRegex,
    pub(crate) tuple_set: CompiledTupleSet,
    pub(crate) expr_regexes: Box<[CompiledRegex]>,
    pub(crate) reads: Box<[FactRead]>,
}

/// One compiled disjunctive `where (... or ...)` group.
#[derive(Clone, Debug)]
pub struct CompiledOrGroup(pub(crate) Box<[Box<[CompiledCondition]>]>);

/// One compiled clause inside a `DirectProgram`.
#[derive(Clone, Debug)]
pub struct CompiledClause {
    pub(crate) rule: RuleOrdinal,
    pub(crate) clause_in_rule: Count,
    pub(crate) vm: VmProgram,
    pub(crate) root_needles: Box<[RequiredNeedle]>,
    pub(crate) token_root: TokenRootPresence,
    pub(crate) line_spatial: LineSpatialFilter,
    pub(crate) anc_count_slots: Box<[Count]>,
    pub(crate) extent: MatchExtent,
    pub(crate) file_guards: Box<[CompiledCondition]>,
    pub(crate) file_or_groups: Box<[CompiledOrGroup]>,
    pub(crate) conditions: Box<[CompiledCondition]>,
    pub(crate) or_groups: Box<[CompiledOrGroup]>,
    pub(crate) policy: CompiledPolicy,
    pub(crate) literal_groups: Box<[Box<[ScreenId]>]>,
    pub(crate) regex_ids: Box<[ScreenId]>,
    pub(crate) needs_tokens: Flag,
    pub(crate) needs_cfg: Flag,
    pub(crate) has_window: Flag,
    pub(crate) uses_index: Flag,
    pub(crate) first_byte: [u64; 2],
    pub(crate) root_needs_tokens: Flag,
    pub(crate) reuses_root_tokens: Flag,
    pub(crate) needs_ancestors: Flag,
    pub(crate) direct_emit: Flag,
    pub(crate) descend_bits: DescendBits,
    pub(crate) descend_unknown: Flag,
}

#[derive(Clone, Debug)]
pub(crate) enum DirectoryGate {
    AllDirectories,
    Prefixes(Box<[Box<str>]>),
}

#[derive(Clone, Debug)]
pub(crate) struct FileGuardGroup {
    pub(crate) representative: ClauseId,
    pub(crate) members: Box<[ClauseId]>,
}

#[derive(Clone, Debug)]
pub(crate) struct ScreenedClauseDelta {
    pub(crate) clause: ClauseId,
    pub(crate) trie_nodes: Box<[u32]>,
    pub(crate) kinds: Box<[u16]>,
    pub(crate) root_needs_tokens: Flag,
    pub(crate) reuses_root_tokens: Flag,
}

#[derive(Clone, Debug)]
pub(crate) struct BaseAdmitState {
    pub(crate) admitted_bits: Box<[u64]>,
    pub(crate) descend_bits: DescendBits,
    pub(crate) descend_words: usize,
    pub(crate) descend_unknown: Flag,
    pub(crate) has_token_roots: Flag,
    pub(crate) needs_tokens: Flag,
    pub(crate) needs_cfg: Flag,
    pub(crate) needs_ancestors: Flag,
    pub(crate) any_unscreened: Flag,
    pub(crate) trie_live: Box<[Flag]>,
    pub(crate) kind_flags: Box<[u8]>,
    pub(crate) kind_tok_counts: Box<[u16]>,
    pub(crate) screened_deltas: Box<[ScreenedClauseDelta]>,
    pub(crate) exclude_deltas: Box<[ScreenedClauseDelta]>,
}

#[derive(Clone, Debug)]
pub(crate) struct LiteralChunk {
    pub(crate) ac: AhoCorasick,
    pub(crate) implies: Box<[Box<[u64]>]>,
    pub(crate) all_bits: Box<[u64]>,
    pub(crate) rewind: Box<[usize]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NonAsciiScreen {
    Absent,
    At(ScreenId),
}

#[derive(Clone, Debug)]
pub(crate) enum LiteralScreen {
    Disabled,
    Automaton {
        chunks: Box<[LiteralChunk]>,
        single_bytes: Box<[(u8, ScreenId)]>,
        finders: Box<[(Finder<'static>, ScreenId)]>,
        finder_slot: Box<[u16]>,
        non_ascii: NonAsciiScreen,
        pattern_count: Count,
    },
}

#[derive(Clone, Debug)]
pub(crate) enum RegexScreenEntry {
    General(Regex),
    AsciiCaseInsensitive(AhoCorasick),
    AsciiCaseInsensitiveEscape(AhoCorasick),
    CharClass {
        control_bytes: Box<[u8]>,
        unicode_lead_mask: [u64; 2],
        unicode_ranges: Box<[(char, char)]>,
    },
    NonPrintable {
        control_bytes: Box<[u8]>,
        needs_non_ascii: Flag,
        regex: Regex,
    },
}

#[derive(Clone, Debug)]
pub(crate) enum RegexScreen {
    Disabled,
    Patterns(Box<[RegexScreenEntry]>),
}

/// Whether a named capture group exists in a comment directive regex.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum CaptureGroupSlot {
    #[default]
    Absent,
    Group(Count),
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct DirectiveGroups {
    pub(crate) list: CaptureGroupSlot,
    pub(crate) name: CaptureGroupSlot,
    pub(crate) audit: CaptureGroupSlot,
    pub(crate) same: CaptureGroupSlot,
    pub(crate) next: CaptureGroupSlot,
    pub(crate) prev: CaptureGroupSlot,
    pub(crate) lines: CaptureGroupSlot,
    pub(crate) file: CaptureGroupSlot,
    pub(crate) file_any: CaptureGroupSlot,
    pub(crate) disable: CaptureGroupSlot,
    pub(crate) disable_span: CaptureGroupSlot,
    pub(crate) disable_flat: CaptureGroupSlot,
    pub(crate) enable: CaptureGroupSlot,
    pub(crate) span: CaptureGroupSlot,
}

#[derive(Clone, Debug)]
pub(crate) enum CommentDirectiveGrammar {
    Unused,
    Active {
        directive: Regex,
        entry: Regex,
        groups: DirectiveGroups,
    },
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

/// Static pack-wide RyoQL cost profile (`EXPLAIN`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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
}

/// Per-concept nanosecond breakdown inside `matcher` (recorded only under `execute_profiled`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

/// Granular nanosecond decomposition of `walk_ms` (recorded only under `execute_profiled`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

/// Live RyoQL execution counters accumulated by `DirectMatchServicePort::execute_profiled`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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

impl From<&DirectProgram> for ExecutionProfile {
    fn from(program: &DirectProgram) -> Self {
        let n = program.profile.rules.0;
        let c = program.profile.clauses.0;
        Self {
            per_rule_dispatches: vec![Count(0); n],
            per_rule_hits: vec![Count(0); n],
            per_rule_emitted: vec![Count(0); n],
            per_rule_ns: vec![0; n],
            per_clause_dispatches: vec![Count(0); c],
            per_clause_hits: vec![Count(0); c],
            per_clause_ns: vec![0; c],
            ..Self::default()
        }
    }
}

/// Immutable compiled direct-pull program shared across worker threads.
#[derive(Clone, Debug)]
pub struct DirectProgram {
    pub(crate) clauses: Box<[CompiledClause]>,
    pub(crate) fast_gates: Box<[ClauseFastGate]>,
    pub(crate) trie_arena: Box<[TrieNode]>,
    pub(crate) kind_tries: Box<[TrieId]>,
    pub(crate) exclude_kind_tries: Box<[TrieId]>,
    pub(crate) rule_exclude_clauses: Box<[Box<[ClauseId]>]>,
    pub(crate) token_by_kind: Box<[Box<[ClauseId]>]>,
    pub(crate) any_token_clauses: Box<[ClauseId]>,
    pub(crate) file_clauses: Box<[ClauseId]>,
    pub(crate) line_clauses: Box<[ClauseId]>,
    pub(crate) file_guard_groups: Box<[FileGuardGroup]>,
    pub(crate) screened_clauses: Box<[ClauseId]>,
    pub(crate) base_admit: BaseAdmitState,
    pub(crate) directory_gate: DirectoryGate,
    pub(crate) literal_screen: LiteralScreen,
    pub(crate) regex_screen: RegexScreen,
    pub(crate) comment_grammar: CommentDirectiveGrammar,
    /// Static pack-wide RyoQL cost profile (`EXPLAIN`).
    pub profile: ProgramProfile,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum DirectBoundNode<Node> {
    Node(Node),
    Token { owner: Node, token: SyntaxToken },
    Leaf,
}

/// Reference to captured ancestor kinds in `MatcherState::anc_pool` (when `ancestor_count` is used).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AncKindsRef {
    #[default]
    None,
    Pool(u32),
}

/// One bound capture slot recorded during structural matching.
#[derive(Clone, Copy, Debug)]
pub struct BoundSlot<Node> {
    pub(crate) slot: Count,
    pub(crate) id: NodeIdentity,
    pub(crate) start: Offset,
    pub(crate) end: Offset,
    pub(crate) field_index: Count,
    pub(crate) node: DirectBoundNode<Node>,
    pub(crate) anc_ref: AncKindsRef,
}

/// Captured ancestor kind chain associated with one bound capture slot.
#[derive(Clone, Debug)]
pub(crate) struct SlotAncKinds {
    pub(crate) slot: Count,
    pub(crate) kinds: Box<[KindBits]>,
}

/// One structurally matched candidate forwarded to the evaluator.
#[derive(Clone, Debug)]
pub struct StructuralHit<Node> {
    pub(crate) clause: ClauseId,
    pub(crate) bindings: Vec<BoundSlot<Node>>,
    pub(crate) anc_kinds: Vec<SlotAncKinds>,
}
