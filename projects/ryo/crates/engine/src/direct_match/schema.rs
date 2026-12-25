//! Pure compiled program, profile, and hit data contracts for `direct_match`.

use aho_corasick::AhoCorasick;
use memchr::memmem::Finder;
use regex::bytes::Regex;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SyntaxToken, TokenSelection};
use ryo_language::{Flag, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, MatchCondition, MatchElement, MatchExtent,
    MatchProperty, Navigation, PlanProfile, PolicyRequest, Seal,
};
use ryo_table::table::types::Count;
use std::ops::AddAssign;

pub(crate) mod trie;
pub(crate) mod vm;
pub(crate) use trie::{
    ClauseFastGate, ClauseSet, FG_HAS_FIRST_BYTE, FG_HAS_MAX_END, FG_HAS_NEEDLES, FG_NEEDS_NEXT,
    FG_NEEDS_PREV, KindLut, SplitKey, TextTrie, TrieId, TrieNode,
};
pub(crate) use vm::{
    AncScope, AxisExec, ChildAxisData, DescAxisData, InlineKinds, KindFilter, KindMatcher,
    MAX_VM_REGS, MAX_VM_SLOTS, NodeAxisData, OpCheckData, RegexCheckData, SibAxisData, SibKeyMode,
    SibPosFilter, SourceCheckData, TokScope, VmOp, VmProgram, resolve_sib_key,
};

/// Zero-based rule index inside a compiled pack.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RuleOrdinal(pub usize);

/// Zero-based flat clause index inside a compiled program.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClauseId(pub(crate) usize);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct EdgeId(pub(crate) u32);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct ScreenId(pub(crate) usize);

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

impl AddAssign<&Self> for ExecutionProfile {
    fn add_assign(&mut self, other: &Self) {
        self.files_seen.0 += other.files_seen.0;
        self.files_screened_out.0 += other.files_screened_out.0;
        self.files_parsed.0 += other.files_parsed.0;
        self.nodes_visited.0 += other.nodes_visited.0;
        self.anchor_dispatches.0 += other.anchor_dispatches.0;
        self.structural_hits.0 += other.structural_hits.0;
        self.emitted_hits.0 += other.emitted_hits.0;
        self.walk.total_walk_ns += other.walk.total_walk_ns;
        self.walk.visitor_ns += other.walk.visitor_ns;
        self.walk.preload_ns += other.walk.preload_ns;
        self.walk.hot_gate_ns += other.walk.hot_gate_ns;
        self.walk.match_root_ns += other.walk.match_root_ns;
        self.walk.token_root_ns += other.walk.token_root_ns;
        self.walk.matcher.local_ns += other.walk.matcher.local_ns;
        self.walk.matcher.child_ns += other.walk.matcher.child_ns;
        self.walk.matcher.desc_ns += other.walk.matcher.desc_ns;
        self.walk.matcher.anc_ns += other.walk.matcher.anc_ns;
        self.walk.matcher.sib_ns += other.walk.matcher.sib_ns;
        self.walk.matcher.keyed_sib_ns += other.walk.matcher.keyed_sib_ns;
        for (dst, src) in [
            (&mut self.per_rule_dispatches, &other.per_rule_dispatches),
            (&mut self.per_rule_hits, &other.per_rule_hits),
            (&mut self.per_rule_emitted, &other.per_rule_emitted),
            (&mut self.per_clause_dispatches, &other.per_clause_dispatches),
            (&mut self.per_clause_hits, &other.per_clause_hits),
        ] {
            if dst.len() < src.len() {
                dst.resize(src.len(), Count(0));
            }
            for (d, s) in dst.iter_mut().zip(src) {
                d.0 += s.0;
            }
        }
        for (dst, src) in [
            (&mut self.per_rule_ns, &other.per_rule_ns),
            (&mut self.per_clause_ns, &other.per_clause_ns),
        ] {
            if dst.len() < src.len() {
                dst.resize(src.len(), 0);
            }
            for (d, s) in dst.iter_mut().zip(src) {
                *d += *s;
            }
        }
    }
}

pub(crate) type ByteSet = Box<[Box<[u8]>]>;

#[derive(Clone, Copy, Debug)]
pub(crate) enum LineExact {
    Any,
    Exact(Count),
}

#[derive(Clone, Debug)]
pub(crate) enum OpSpellingFilter {
    Any,
    OneOf(ByteSet),
    Impossible,
}

#[derive(Clone, Debug)]
pub(crate) enum CapturePattern {
    Whole,
    EscapePair {
        lead: u8,
        skip_ascii: [u64; 2],
        cap_ascii: [u64; 2],
        skip_unicode: Box<[(char, char)]>,
        cap_unicode: Box<[(char, char)]>,
    },
    Group(Box<Regex>),
}

#[derive(Clone, Debug)]
pub(crate) enum CompiledNeedle {
    Empty,
    Byte(u8),
    Finder(Box<[u8]>, Finder<'static>),
}

impl CompiledNeedle {
    pub(crate) fn from_bytes(bytes: Box<[u8]>) -> Self {
        match bytes.as_ref() {
            [] => Self::Empty,
            [b] => Self::Byte(*b),
            slice => {
                let finder = Finder::new(slice).into_owned();
                Self::Finder(bytes, finder)
            }
        }
    }

    pub(crate) fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Empty => &[],
            Self::Byte(b) => std::slice::from_ref(b),
            Self::Finder(b, _) => b,
        }
    }

    #[inline]
    pub(crate) fn is_in(&self, hay: &[u8]) -> bool {
        match self {
            Self::Empty => true,
            Self::Byte(b) => memchr::memchr(*b, hay).is_some(),
            Self::Finder(_, f) => f.find(hay).is_some(),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum RequiredNeedle {
    AnyOf(Box<[CompiledNeedle]>),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum MaxByteOffset {
    Unbounded,
    AtMost(Offset),
}

#[derive(Clone, Debug)]
pub(crate) enum CompiledRegex {
    StartsWith(Box<[u8]>),
    EndsWith(Box<[u8]>),
    ExactOneOf(ByteSet),
    SingleByteClass([u64; 2]),
    Full { regex: Regex, min_len: usize },
}

impl CompiledRegex {
    #[inline]
    pub(crate) fn is_match(&self, hay: &[u8]) -> bool {
        match self {
            Self::StartsWith(p) => hay.starts_with(p),
            Self::EndsWith(s) => hay.ends_with(s),
            Self::ExactOneOf(set) => set.iter().any(|w| w.as_ref() == hay),
            Self::SingleByteClass(mask) => {
                hay.len() == 1
                    && hay[0] < 128
                    && (mask[usize::from(hay[0] >> 6)] & (1_u64 << (hay[0] & 63))) != 0
            }
            Self::Full { regex, .. } => regex.is_match(hay),
        }
    }

    #[inline]
    pub(crate) fn min_len(&self) -> usize {
        match self {
            Self::StartsWith(p) => p.len(),
            Self::EndsWith(s) => s.len(),
            Self::ExactOneOf(set) => set.iter().map(|w| w.len()).min().unwrap_or(0),
            Self::SingleByteClass(_) => 1,
            Self::Full { min_len, .. } => *min_len,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum ConditionRegex {
    None,
    Pattern(Box<CompiledRegex>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DescendBits(pub(crate) [u64; 16]);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct FactRead {
    pub(crate) slot: Count,
    pub(crate) property: SyntaxProperty,
}

#[derive(Clone, Debug)]
pub(crate) enum CompiledFactConst {
    Number(i64),
    Bytes(Box<[u8]>),
    ByteSet(ByteSet),
    Regex(Box<CompiledRegex>),
}

#[derive(Clone, Debug)]
pub(crate) struct CompiledFactTest {
    pub(crate) property: SyntaxProperty,
    pub(crate) operator: Comparison,
    pub(crate) expected: CompiledFactConst,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CompiledFieldIndexTest {
    pub(crate) operator: Comparison,
    pub(crate) expected: Count,
}

#[derive(Clone, Debug)]
pub(crate) enum JoinAffix {
    None,
    StripPrefix(Box<[u8]>),
    StripSuffix(Box<[u8]>),
}

#[derive(Clone, Debug)]
pub(crate) struct CompiledJoinTest {
    pub(crate) other_slot: Count,
    pub(crate) other_prop: MatchProperty,
    pub(crate) other_affix: JoinAffix,
    pub(crate) self_prop: MatchProperty,
    pub(crate) self_affix: JoinAffix,
    pub(crate) operator: Comparison,
}

#[derive(Clone, Debug)]
pub(crate) struct CompiledShape {
    pub(crate) element: MatchElement,
    pub(crate) kinds: Box<[KindBits]>,
    pub(crate) kind_mask: TokenSelection,
    pub(crate) tags: Box<[KindBits]>,
    pub(crate) op_spellings: OpSpellingFilter,
    pub(crate) exclude_op_spellings: ByteSet,
    pub(crate) source_one_of: Box<[ByteSet]>,
    pub(crate) exclude_source_one_of: ByteSet,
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

impl CompiledShape {
    pub(crate) fn has_no_local_tests(&self) -> bool {
        self.field_index_tests.is_empty()
            && self.tags.is_empty()
            && matches!(self.op_spellings, OpSpellingFilter::Any)
            && self.exclude_op_spellings.is_empty()
            && self.source_one_of.is_empty()
            && self.exclude_source_one_of.is_empty()
            && self.line_head == Flag::Lowered
            && matches!(self.line_exact, LineExact::Any)
            && self.matches.is_empty()
            && self.excludes.is_empty()
            && self.fact_tests.is_empty()
            && self.fact_or_tests.is_empty()
            && self.join_tests.is_empty()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct CompiledEdge {
    pub(crate) id: EdgeId,
    pub(crate) navigation: Navigation,
    pub(crate) through: EdgePath,
    pub(crate) seal: Seal,
    pub(crate) key: EdgeKey,
    pub(crate) skip_descend_mask: KindMask,
    pub(crate) row_independent: Flag,
    pub(crate) target: CompiledShape,
}

/// One compiled scalar or window condition with pre-collected fact reads.
#[derive(Clone, Debug)]
pub struct CompiledCondition {
    pub(crate) condition: MatchCondition,
    pub(crate) regex: ConditionRegex,
    pub(crate) reads: Box<[FactRead]>,
}

/// One compiled disjunctive `where (... or ...)` group.
#[derive(Clone, Debug)]
pub struct CompiledOrGroup(pub(crate) Box<[Box<[CompiledCondition]>]>);

#[derive(Clone, Debug)]
pub(crate) enum CompiledPolicy {
    Unconditional,
    Suppress(PolicyRequest),
    Comments(Box<str>),
}

/// Compact runtime metadata retained only for token-root clauses (replaces keeping `CompiledShape`).
#[derive(Clone, Debug)]
pub(crate) struct TokenRootMeta {
    pub(crate) kinds: Box<[KindBits]>,
    pub(crate) whole_tokens: Flag,
    pub(crate) unanchored_regex: Option<Box<Regex>>,
}

/// One compiled clause inside a `DirectProgram`.
#[derive(Clone, Debug)]
pub struct CompiledClause {
    pub(crate) rule: RuleOrdinal,
    pub(crate) clause_in_rule: Count,
    pub(crate) vm: VmProgram,
    pub(crate) root_needles: Box<[RequiredNeedle]>,
    pub(crate) token_root: Option<TokenRootMeta>,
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
    pub(crate) descend_bits: DescendBits,
    pub(crate) descend_unknown: Flag,
}

#[derive(Clone, Debug)]
pub(crate) enum DirectoryGate {
    AllDirectories,
    Prefixes(Box<[Box<str>]>),
}

#[derive(Clone, Debug)]
pub(crate) struct LiteralChunk {
    pub(crate) ac: AhoCorasick,
    pub(crate) implies: Box<[Box<[u64]>]>,
    pub(crate) all_bits: Box<[u64]>,
    pub(crate) rewind: Box<[usize]>,
}

#[derive(Clone, Debug)]
pub(crate) enum LiteralScreen {
    Disabled,
    Automaton {
        chunks: Box<[LiteralChunk]>,
        single_bytes: Box<[(u8, ScreenId)]>,
        pattern_count: Count,
    },
}

#[derive(Clone, Debug)]
pub(crate) enum RegexScreenEntry {
    General(Regex),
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

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct DirectiveGroups {
    pub(crate) list: Option<Count>,
    pub(crate) name: Option<Count>,
    pub(crate) same: Option<Count>,
    pub(crate) next: Option<Count>,
    pub(crate) file: Option<Count>,
    pub(crate) disable: Option<Count>,
    pub(crate) enable: Option<Count>,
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

/// Immutable compiled direct-pull program shared across worker threads.
#[derive(Clone, Debug)]
pub struct DirectProgram {
    pub(crate) clauses: Box<[CompiledClause]>,
    pub(crate) fast_gates: Box<[ClauseFastGate]>,
    pub(crate) trie_arena: Box<[TrieNode]>,
    pub(crate) kind_tries: Box<[TrieId]>,
    pub(crate) kind_clause_sets: Box<[ClauseSet]>,
    pub(crate) kind_token_sets: Box<[ClauseSet]>,
    pub(crate) kind_reuse_tok_sets: Box<[ClauseSet]>,
    pub(crate) any_kind_trie: TrieId,
    pub(crate) any_kind_set: ClauseSet,
    pub(crate) any_kind_tok_set: ClauseSet,
    pub(crate) any_kind_reuse_tok_set: ClauseSet,
    pub(crate) token_by_kind: Box<[Box<[ClauseId]>]>,
    pub(crate) any_token_clauses: Box<[ClauseId]>,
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

/// One bound capture slot recorded during structural matching.
#[derive(Clone, Copy, Debug)]
pub struct BoundSlot<Node> {
    pub(crate) slot: Count,
    pub(crate) id: NodeIdentity,
    pub(crate) start: Offset,
    pub(crate) end: Offset,
    pub(crate) field_index: Count,
    pub(crate) node: DirectBoundNode<Node>,
}

/// One structurally matched candidate forwarded to the evaluator.
#[derive(Clone, Debug)]
pub struct StructuralHit<Node> {
    pub(crate) clause: ClauseId,
    pub(crate) bindings: Vec<BoundSlot<Node>>,
}
