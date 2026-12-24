//! Immutable compiled direct-pull program and compact candidate output types.

use crate::direct_walk::schema::WalkAction;
use aho_corasick::AhoCorasick;
use regex::bytes::Regex;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, TokenSelection};
use ryo_language::{Flag, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgePath, MatchCondition, MatchExtent, MatchValue, Navigation, PlanProfile,
    PolicyRequest, Seal,
};
use ryo_table::table::types::Count;
use std::fmt;

/// Error raised when compiling a `MatchPlan` pack into a `DirectProgram`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectCompileError {
    /// Invalid regular expression in a structural test, condition, or comment directive.
    InvalidRegex,
    /// Conflicting comment directive grammars within the same pack.
    ConflictingCommentGrammar,
    /// Required literal pre-screen automaton failed to compile.
    LiteralAutomaton,
    /// Cyclic `EdgeKey::Equal` dependency between sibling edges.
    CyclicEdgeKey,
    /// Invalid or aliased capture slot in a `StructuralMatch`.
    InvalidCapture,
}

impl fmt::Display for DirectCompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRegex => f.write_str("invalid regular expression in rule pack"),
            Self::ConflictingCommentGrammar => {
                f.write_str("conflicting comment directive grammar in rule pack")
            }
            Self::LiteralAutomaton => f.write_str("failed to build literal pre-screen automaton"),
            Self::CyclicEdgeKey => f.write_str("cyclic EdgeKey dependency between sibling edges"),
            Self::InvalidCapture => f.write_str("invalid or aliased capture slot in match plan"),
        }
    }
}

impl std::error::Error for DirectCompileError {}

/// Canonical structural identity independent of traversal path or byte length.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeIdentity {
    /// Inclusive UTF-8 byte start offset.
    pub start: u32,
    /// Exclusive UTF-8 byte end offset.
    pub end: u32,
    /// Vocabulary kind code.
    pub kind: u16,
}

/// Deduplicated diagnostic finding emitted by `direct_match`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DirectHit {
    /// Zero-based index of the emitting `MatchPlan` in the pack.
    pub rule: usize,
    /// Canonical identity of the primary or keyed binding.
    pub id: NodeIdentity,
    /// Inclusive UTF-8 byte start offset in the file.
    pub start: u32,
    /// Exclusive UTF-8 byte end offset in the file.
    pub end: u32,
}

/// Index into `DirectProgram::clauses`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClauseId(pub usize);

/// Optional exact byte spelling filter on a shape.
#[derive(Clone, Debug)]
pub enum SourceExact {
    /// Any source bytes are accepted.
    Any,
    /// Original bytes must equal this slice verbatim.
    Exact(Box<[u8]>),
}

/// Optional exact one-based start line filter on a shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineExact {
    /// Any line is accepted.
    Any,
    /// Element must start on this exact one-based line.
    Exact(Count),
}

/// Optional capture-group projection over a matched element's bytes.
#[derive(Clone, Debug)]
pub enum CapturePattern {
    /// Project the whole element span.
    Whole,
    /// Project capture group 1 of every match inside the element's bytes.
    Group(Regex),
}

/// Compiled regex payload attached to a `MatchCondition`.
#[derive(Clone, Debug)]
pub enum ConditionRegex {
    /// Non-regex comparison (`Equal`, `Unequal`, `<`, `<=`, `>`, `>=`).
    None,
    /// Precompiled regex for `Matches` / `Excludes`.
    Pattern(Regex),
}

/// One compiled post-structural condition evaluated only on surviving candidates.
#[derive(Clone, Debug)]
pub struct CompiledCondition {
    /// Original typed condition AST.
    pub condition: MatchCondition,
    /// Precompiled regex when `condition.comparison` is `Matches` or `Excludes`.
    pub regex: ConditionRegex,
    /// Distinct `(slot, property)` provider facts read by this condition.
    pub reads: Box<[(Count, SyntaxProperty)]>,
}

/// Compiled edge inside a `CompiledShape`.
#[derive(Clone, Debug)]
pub struct CompiledEdge {
    /// Structural or sibling axis to pull from.
    pub navigation: Navigation,
    /// Direct, wrapper-unwrapping (`Through`), or stop-kind (`Outside`) path.
    pub through: EdgePath,
    /// Quantifier / witness selector.
    pub seal: Seal,
    /// Optional equality key inferred from `where` constraining `After` / `Before` sibling lookups.
    pub key: ryo_plan::pattern_plan::types::EdgeKey,
    /// Proven grammar-closure exclusion mask for `Navigation::Descendant` node searches.
    ///
    /// A kind bit is set ONLY when explicitly declared in `GrammarClosure` and proven
    /// unable to reach any target kind; undeclared sparse kinds are never skipped.
    pub skip_descend_mask: KindMask,
    /// Target shape evaluated on pulled candidates.
    pub target: CompiledShape,
}

/// Optional exact byte substring(s) guaranteed to occur inside any matching element.
#[derive(Clone, Debug)]
pub enum RequiredNeedle {
    /// No guaranteed literal substring was extracted.
    None,
    /// Any matching element (and its enclosing owner) must contain these exact bytes.
    Exact(Box<[u8]>),
    /// Any matching element must contain at least one of these byte slices.
    AnyOf(Box<[Box<[u8]>]>),
}

/// Fast byte-subslice containment helper.
#[inline]
fn contains_subslice(haystack: &[u8], needle: &[u8]) -> Flag {
    let Some((&first, rest)) = needle.split_first() else {
        return Flag::Raised;
    };
    if rest.is_empty() {
        return if haystack.contains(&first) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
    }
    let Some(limit) = haystack.len().checked_sub(needle.len()) else {
        return Flag::Lowered;
    };
    let mut pos = 0_usize;
    while pos <= limit {
        let Some(window) = haystack.get(pos..=limit) else {
            return Flag::Lowered;
        };
        let Some(rel) = window.iter().position(|&byte| byte == first) else {
            return Flag::Lowered;
        };
        let start = pos + rel;
        if haystack.get(start + 1..start + needle.len()) == Some(rest) {
            return Flag::Raised;
        }
        pos = start + 1;
    }
    Flag::Lowered
}

impl RequiredNeedle {
    /// Whether `haystack` satisfies this required literal needle (or `Flag::Raised` when `None`).
    #[inline]
    #[must_use]
    pub fn matches(&self, haystack: &[u8]) -> Flag {
        match self {
            Self::None => Flag::Raised,
            Self::Exact(needle) => contains_subslice(haystack, needle),
            Self::AnyOf(needles) => {
                if needles
                    .iter()
                    .any(|needle| contains_subslice(haystack, needle) == Flag::Raised)
                {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
        }
    }
}

/// Immutable set of exact byte spellings (`n.text in [...]`).
pub type ByteSet = Box<[Box<[u8]>]>;

/// Closed operator-spelling constraint evaluated via `tree.operator(node)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpSpellingFilter {
    /// No positive operator-spelling constraint.
    Any,
    /// Must match one of these exact operator byte spellings.
    OneOf(ByteSet),
    /// Disjoint intersection of positive operator constraints; matches zero nodes.
    Impossible,
}

/// Compiled stateless structural shape evaluated directly over `SyntaxTreeServicePort`.
#[derive(Clone, Debug)]
pub struct CompiledShape {
    /// Node, Token, or Element category.
    pub element: ryo_plan::pattern_plan::types::MatchElement,
    /// Allowed vocabulary kinds (empty means any kind).
    pub kinds: Box<[KindBits]>,
    /// Precomputed 1,024-bit vocabulary mask for O(1) kind checks and `TokenSelection`.
    pub kind_mask: TokenSelection,
    /// Allowed operator/modifier tags (empty means unconstrained).
    pub tags: Box<[KindBits]>,
    /// Required exact operator spellings via `tree.operator(node)`.
    pub op_spellings: OpSpellingFilter,
    /// Forbidden exact operator spellings via `tree.operator(node)`.
    pub exclude_op_spellings: Box<[Box<[u8]>]>,
    /// Optional exact source bytes filter.
    pub source_exact: SourceExact,
    /// Required exact source byte-set matches (empty means unconstrained).
    pub source_one_of: Box<[ByteSet]>,
    /// Forbidden exact source byte-set matches.
    pub exclude_source_one_of: Box<[Box<[u8]>]>,
    /// Optional guaranteed byte substring(s) required inside any match of this shape.
    pub required_needle: RequiredNeedle,
    /// Optional exact one-based start line filter.
    pub line_exact: LineExact,
    /// Whether only indentation may precede this element on its line.
    pub line_head: Flag,
    /// Required byte-slice regexes.
    pub matches: Box<[Regex]>,
    /// Forbidden byte-slice regexes.
    pub excludes: Box<[Regex]>,
    /// Whole-node or group-1 byte projection.
    pub capture_pattern: CapturePattern,
    /// Ordered edges pulled on demand.
    pub edges: Box<[CompiledEdge]>,
    /// Output slot assignment for this shape.
    pub capture: CaptureMode,
    /// Raised if this shape or any nested edge binds an output slot (`CaptureMode != Local`).
    pub has_captures: Flag,
    /// Raised if any direct edge of this shape uses a sibling axis (`Prev`/`Prior`/`Next`/`After`/`Before`/`Leading`).
    pub needs_siblings: Flag,
    /// Raised if the owning clause reads `MatchProperty::FieldIndex` (preserving unfiltered token ordinals).
    pub uses_index: Flag,
}

/// Compiled suppression policy attached to a clause.
#[derive(Clone, Debug)]
pub enum CompiledPolicy {
    /// Always publish.
    Unconditional,
    /// Check language-supplied policy attributes (`#[allow(...)]`, etc.).
    Suppress(PolicyRequest),
    /// Check comment directives for this rule name.
    Comments(Box<str>),
}

/// Compiled comment-directive grammar shared by comment-governed clauses.
#[derive(Clone, Debug)]
pub enum CommentDirectiveGrammar {
    /// No clause in the pack uses comment directives.
    Unused,
    /// Active pack-defined comment directive regexes.
    Active {
        /// Regex capturing `action` and optional `list` over a comment body.
        directive: Regex,
        /// Regex extracting each rule identifier from `list`.
        entry: Regex,
    },
}

/// Optional SIMD Aho-Corasick pre-parse literal screener across the pack.
#[derive(Clone, Debug)]
pub enum LiteralScreen {
    /// No required literal patterns exist in the pack.
    Disabled,
    /// Single-pass SIMD automaton checking presence of all required literal needles.
    Automaton {
        /// Compiled Aho-Corasick automaton.
        ac: Box<AhoCorasick>,
        /// Total distinct literal needle count.
        pattern_count: usize,
    },
}

/// 256-bit byte-set mask used for sound regex pre-screening.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ByteBitMask {
    /// Four 64-bit bitset words covering byte values `0..=255`.
    words: [u64; 4],
}

impl ByteBitMask {
    /// Create an empty 256-bit byte mask.
    pub(crate) const fn empty() -> Self {
        Self { words: [0_u64; 4] }
    }

    /// Mark `byte` as present in this mask.
    pub(crate) fn insert(&mut self, byte: u8) {
        let idx = usize::from(byte);
        if let Some(word) = self.words.get_mut(idx >> 6_u32) {
            *word |= 1_u64 << (idx & 63);
        }
    }

    /// Mark all non-ASCII UTF-8 bytes (`0x80..=0xFF`) as present in this mask.
    pub(crate) const fn insert_non_ascii(&mut self) {
        self.words[2] = u64::MAX;
        self.words[3] = u64::MAX;
    }

    /// Whether `byte` is present in this mask.
    #[inline]
    pub(crate) fn contains(&self, byte: u8) -> Flag {
        let idx = usize::from(byte);
        if self
            .words
            .get(idx >> 6_u32)
            .is_some_and(|word| (word & (1_u64 << (idx & 63))) != 0)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Fast 256-bit byte-presence pre-filter before running a full file-level regex.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ScreenByteGuard {
    /// Run the compiled regex directly.
    None,
    /// Every match must contain at least one byte present in this mask.
    AnyByte(ByteBitMask),
}

impl ScreenByteGuard {
    /// Whether `source` may satisfy this byte guard.
    #[inline]
    #[must_use]
    pub(crate) fn may_match(&self, source: &[u8]) -> Flag {
        let Self::AnyByte(mask) = self else {
            return Flag::Raised;
        };
        if source
            .iter()
            .any(|&byte| mask.contains(byte) == Flag::Raised)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// One file-level regex paired with its optional sound byte-presence guard.
#[derive(Clone, Debug)]
pub(crate) struct ScreenedRegex {
    /// Fast byte-class pre-filter derived from the regex HIR.
    pub(crate) byte_guard: ScreenByteGuard,
    /// Compiled unanchored byte regex.
    pub(crate) regex: Regex,
}

/// Optional pre-parse regex screener for token-root clauses.
#[derive(Clone, Debug)]
pub(crate) enum RegexScreen {
    /// No token-root file-level regex guards exist in the pack.
    Disabled,
    /// Individual regexes tested on source bytes for token-root clauses.
    Patterns(Box<[ScreenedRegex]>),
}

/// Up-front directory gate derived from clause file-path conditions.
#[derive(Clone, Debug)]
pub enum DirectoryGate {
    /// At least one clause accepts any directory path.
    AllDirectories,
    /// Every clause requires the path to begin with one of these literal prefixes.
    Prefixes(Box<[Box<str>]>),
}

/// Optional inclusive upper bound on the root node's end byte offset (`root.end <= limit`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaxByteOffset {
    /// Root end offset is unconstrained.
    Unbounded,
    /// Root end offset must not exceed this byte offset.
    AtMost(Offset),
}

/// Typed property compared for equality across two bound slots in a factored root equi-join.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquiJoinProperty {
    /// Zero-based position inside the matched field list (`MatchProperty::FieldIndex`).
    FieldIndex,
    /// Inclusive UTF-8 byte start offset (`MatchProperty::Start`).
    Start,
    /// Exclusive UTF-8 byte end offset (`MatchProperty::End`).
    End,
    /// Source byte slice (`MatchProperty::Text`).
    Text,
    /// Language-adapter scalar or expression fact (`MatchProperty::Fact`).
    Fact(SyntaxProperty),
}

/// Equi-join condition (`left.property == right.property`) executed canonically by `evaluator`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EquiJoin {
    /// First bound slot index.
    pub left: Count,
    /// Second bound slot index.
    pub right: Count,
    /// Typed property compared for equality.
    pub property: EquiJoinProperty,
}

/// Compiled disjunctive `where` group: satisfied when any branch holds completely.
#[derive(Clone, Debug)]
pub struct CompiledOrGroup(pub Box<[Box<[CompiledCondition]>]>);

/// One compiled `MatchClause` belonging to a `MatchPlan`.
#[derive(Clone, Debug)]
pub struct CompiledClause {
    /// Owning rule index in the pack.
    pub rule: usize,
    /// Root structural shape.
    pub root: CompiledShape,
    /// Output span projection.
    pub extent: MatchExtent,
    /// Path-only conditions evaluated BEFORE parsing in `enter_file`.
    pub file_guards: Box<[CompiledCondition]>,
    /// Path-only disjunctive `where (... or ...)` groups evaluated BEFORE parsing in `enter_file`.
    pub file_or_groups: Box<[CompiledOrGroup]>,
    /// Remaining conditions evaluated ONLY on surviving candidates.
    pub conditions: Box<[CompiledCondition]>,
    /// Non-file disjunctive `where` groups evaluated on surviving candidates.
    pub or_groups: Box<[CompiledOrGroup]>,
    /// Equi-join conditions (`a.prop == b.prop`) used by `evaluator` to join factored root hits.
    pub equi_joins: Box<[EquiJoin]>,
    /// Suppression policy for surviving candidates.
    pub policy: CompiledPolicy,
    /// CNF literal needle groups in `DirectProgram::literal_screen`.
    pub literal_groups: Box<[Box<[usize]>]>,
    /// Required file-level regex indices in `DirectProgram::regex_screen`.
    pub regex_ids: Box<[usize]>,
    /// Whether any edge or root requires lexical tokens.
    pub needs_tokens: Flag,
    /// Whether any condition reads a CFG property (`FlowPath`, `FlowReachable`, `FlowImplicitReturn`).
    pub needs_cfg: Flag,
    /// Whether any condition uses a window aggregate (`Maximum`, `DistinctCount`, `SameSet`).
    pub has_window: Flag,
    /// Whether any condition reads an item-collection property (`DecorationItem`, `Pattern*`, etc.).
    pub has_collection: Flag,
    /// Grammar closure bitmask/table index reachability for this clause's root kinds.
    pub root_kinds: Box<[KindBits]>,
    /// Direct child kind masks required on the root node before evaluating this clause.
    pub required_child_masks: Box<[KindMask]>,
    /// Guaranteed byte substring required inside the root node's span before evaluating this clause.
    pub root_required_needle: RequiredNeedle,
    /// Optional upper bound on the root node's end offset (`root.end <= limit`).
    pub max_root_end: MaxByteOffset,
    /// Whether evaluating this clause's root shape inspects direct children of the root node.
    pub root_needs_children: Flag,
    /// Whether evaluating this clause's root shape inspects direct tokens of the root node.
    pub root_needs_tokens: Flag,
    /// Precomputed per-clause subtree descent mask (indexed by `KindBits`):
    /// `Flag::Raised` iff this clause can match a node inside a subtree of that kind.
    pub descend_mask: Box<[Flag]>,
}

/// Static RyoQL cost profile compiled automatically for every `DirectProgram` (`EXPLAIN`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgramProfile {
    /// Total compiled rules (`plans.len()`).
    pub rules: Count,
    /// Total compiled clauses across all rules.
    pub clauses: Count,
    /// Clauses gated by at least one pre-parse literal needle, file guard, or regex screen.
    pub screened_clauses: Count,
    /// Clauses with zero pre-parse literal/file/regex screens (run on every parsed file).
    pub unscreened_clauses: Count,
    /// Clauses anchored on lexical tokens or mixed elements.
    pub token_root_clauses: Count,
    /// Clauses requiring lexical token materialization.
    pub token_needing_clauses: Count,
    /// Clauses requiring CFG / flow analysis.
    pub cfg_needing_clauses: Count,
    /// Clauses using window aggregates.
    pub window_clauses: Count,
    /// Total automatically keyed (`EdgeKey::Equal`) sibling edges across the pack.
    pub keyed_sibling_edges: Count,
    /// Total unkeyed range-sibling (`after` / `before`) edges across the pack.
    pub unkeyed_sibling_edges: Count,
    /// Total `contains` descendant edges across the pack.
    pub descendant_edges: Count,
    /// Total `ancestor` / `nearest` edges across the pack.
    pub ancestor_edges: Count,
    /// Maximum number of clauses sharing one anchor `KindBits` slot.
    pub max_anchor_fanout: Count,
    /// Rule indices having at least one unscreened clause.
    pub unscreened_rules: Box<[usize]>,
    /// Rule indices having at least one token-root clause.
    pub token_root_rules: Box<[usize]>,
    /// Rule indices having at least one unkeyed sibling edge.
    pub unkeyed_sibling_rules: Box<[usize]>,
    /// Rule indices having at least one descendant scan edge.
    pub descendant_rules: Box<[usize]>,
    /// Rule indices requiring CFG analysis.
    pub cfg_rules: Box<[usize]>,
    /// Per-rule static RyoQL `PlanProfile`s in pack order.
    pub rule_profiles: Box<[PlanProfile]>,
}

/// Live RyoQL execution counters accumulated during `DirectExecuteServicePort::execute_profiled`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExecutionProfile {
    /// Total files passed to `execute_profiled`.
    pub files_seen: Count,
    /// Files skipped before parsing by pre-parse path, literal, or regex gates.
    pub files_screened_out: Count,
    /// Files parsed and walked.
    pub files_parsed: Count,
    /// Total AST nodes visited across parsed files.
    pub nodes_visited: Count,
    /// Total clause anchor dispatches passing O(1) root pre-guards.
    pub anchor_dispatches: Count,
    /// Total structural candidate hits sent to post-structural evaluation.
    pub structural_hits: Count,
    /// Total emitted deduplicated findings.
    pub emitted_hits: Count,
    /// Anchor dispatches per rule index.
    pub per_rule_dispatches: Vec<Count>,
    /// Structural candidate hits per rule index.
    pub per_rule_hits: Vec<Count>,
    /// Emitted deduplicated findings per rule index.
    pub per_rule_emitted: Vec<Count>,
}

impl ExecutionProfile {
    /// Allocate a zeroed `ExecutionProfile` sized for `program`.
    #[must_use]
    pub fn for_program(program: &DirectProgram) -> Self {
        let rules = usize::from(program.profile.rules);
        Self {
            per_rule_dispatches: vec![Count(0); rules],
            per_rule_hits: vec![Count(0); rules],
            per_rule_emitted: vec![Count(0); rules],
            ..Self::default()
        }
    }

    /// Accumulate counters from another worker's `ExecutionProfile`, growing per-rule vectors so no counts are dropped.
    pub fn merge(&mut self, other: &Self) {
        self.files_seen = Count(self.files_seen.0 + other.files_seen.0);
        self.files_screened_out = Count(self.files_screened_out.0 + other.files_screened_out.0);
        self.files_parsed = Count(self.files_parsed.0 + other.files_parsed.0);
        self.nodes_visited = Count(self.nodes_visited.0 + other.nodes_visited.0);
        self.anchor_dispatches = Count(self.anchor_dispatches.0 + other.anchor_dispatches.0);
        self.structural_hits = Count(self.structural_hits.0 + other.structural_hits.0);
        self.emitted_hits = Count(self.emitted_hits.0 + other.emitted_hits.0);
        if self.per_rule_dispatches.len() < other.per_rule_dispatches.len() {
            self.per_rule_dispatches
                .resize(other.per_rule_dispatches.len(), Count(0));
        }
        if self.per_rule_hits.len() < other.per_rule_hits.len() {
            self.per_rule_hits
                .resize(other.per_rule_hits.len(), Count(0));
        }
        if self.per_rule_emitted.len() < other.per_rule_emitted.len() {
            self.per_rule_emitted
                .resize(other.per_rule_emitted.len(), Count(0));
        }
        for (dst, src) in self
            .per_rule_dispatches
            .iter_mut()
            .zip(&other.per_rule_dispatches)
        {
            dst.0 += src.0;
        }
        for (dst, src) in self.per_rule_hits.iter_mut().zip(&other.per_rule_hits) {
            dst.0 += src.0;
        }
        for (dst, src) in self
            .per_rule_emitted
            .iter_mut()
            .zip(&other.per_rule_emitted)
        {
            dst.0 += src.0;
        }
    }
}

/// Immutable compiled direct-pull program shared across worker threads.
#[derive(Clone, Debug)]
pub struct DirectProgram {
    /// All compiled clauses in pack order.
    pub(crate) clauses: Box<[CompiledClause]>,
    /// Direct O(1) lookup table indexed by `KindBits`: node clauses whose root matches that kind.
    pub(crate) by_kind: Box<[Box<[ClauseId]>]>,
    /// Node clauses whose root matches any kind (unconstrained root kind list).
    pub(crate) any_kind_clauses: Box<[ClauseId]>,
    /// Direct O(1) lookup table indexed by `KindBits`: token/element root clauses.
    pub(crate) token_by_kind: Box<[Box<[ClauseId]>]>,
    /// Token/element root clauses matching any token kind.
    pub(crate) any_token_clauses: Box<[ClauseId]>,
    /// Whether any clause in the pack has a `Token` or `Element` root.
    pub(crate) has_token_roots: Flag,
    /// Precomputed `GrammarClosure` descent table indexed by `KindBits` (union over all clauses).
    pub(crate) descend: Box<[WalkAction]>,
    /// Up-front directory gate before listing files.
    pub(crate) directory_gate: DirectoryGate,
    /// Optional single-pass literal screener before parsing.
    pub(crate) literal_screen: LiteralScreen,
    /// Optional single-pass regex screener before parsing.
    pub(crate) regex_screen: RegexScreen,
    /// Shared pack-level comment directive grammar.
    pub(crate) comment_grammar: CommentDirectiveGrammar,
    /// Static RyoQL construct cost profile computed automatically during compilation.
    pub(crate) profile: ProgramProfile,
}

impl DirectProgram {
    /// Inspect the static RyoQL construct cost profile (`EXPLAIN`) for this compiled program.
    #[must_use]
    pub const fn profile(&self) -> &ProgramProfile {
        &self.profile
    }
}

/// Live bound element carried during stateless direct-pull matching.
#[derive(Clone, Copy, Debug)]
pub enum BoundNode<Node> {
    /// Live native AST production handle (zero-copy!).
    Node(Node),
    /// Direct lexical token paired with its enclosing AST production handle.
    Token {
        /// Enclosing native AST production that directly owns this token.
        owner: Node,
        /// Direct lexical token with its kind, field, and byte span.
        token: ryo_language::walk::concepts::syntax_tree::schema::SyntaxToken,
    },
    /// Regex sub-capture leaf (has no AST or token handle).
    Leaf,
}

/// One bound slot captured during structural matching.
#[derive(Clone, Copy, Debug)]
pub struct BoundSlot<Node> {
    /// Capture slot index (`0` = primary projection).
    pub slot: Count,
    /// Canonical structural identity independent of traversal path.
    pub id: NodeIdentity,
    /// Inclusive byte start offset.
    pub start: u32,
    /// Exclusive byte end offset.
    pub end: u32,
    /// Zero-based position inside the matched field list.
    pub field_index: Count,
    /// Native AST node handle when backed by a grammar production.
    pub node: BoundNode<Node>,
}

/// Structurally matched bindings emitted by `matcher` for `evaluator`.
#[derive(Clone, Debug)]
pub enum HitFactors<Node> {
    /// Single pre-merged binding row (`slot 0` first).
    Row(Vec<BoundSlot<Node>>),
    /// Factored root-edge binding columns joined canonically in prefix-major order by `evaluator`.
    Factored {
        /// Root shape's own initial bindings.
        prefix: Vec<BoundSlot<Node>>,
        /// One sealed row list per capturing root edge, in canonical edge order.
        columns: Vec<Vec<Vec<BoundSlot<Node>>>>,
    },
}

/// One structurally matched candidate ready for surviving-candidate condition evaluation.
#[derive(Clone, Debug)]
pub struct StructuralHit<Node> {
    /// Index into `DirectProgram::clauses`.
    pub clause: ClauseId,
    /// Pre-merged row or factored root-edge binding columns.
    pub factors: HitFactors<Node>,
}

/// Check whether `value` contains a window aggregate (`Maximum`, `DistinctCount`, `SameSet`).
pub(crate) fn value_has_window(value: &MatchValue) -> Flag {
    match value {
        MatchValue::Maximum(_) | MatchValue::DistinctCount(_) | MatchValue::SameSet(..) => {
            Flag::Raised
        }
        MatchValue::StripPrefix(inner, _) | MatchValue::StripSuffix(inner, _) => {
            value_has_window(inner)
        }
        MatchValue::BitLength(left, right)
        | MatchValue::Add(left, right)
        | MatchValue::Subtract(left, right) => {
            if value_has_window(left) == Flag::Raised || value_has_window(right) == Flag::Raised {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        MatchValue::Path(_)
        | MatchValue::Bytes(_)
        | MatchValue::ByteSet(_)
        | MatchValue::Number(_)
        | MatchValue::Read(..)
        | MatchValue::Between(..) => Flag::Lowered,
    }
}

/// Check whether a condition compares only file-path values (`MatchProperty::File` and constants).
pub(crate) fn is_file_only_condition(cond: &MatchCondition) -> Flag {
    if is_file_only_value(&cond.left) == Flag::Raised
        && is_file_only_value(&cond.right) == Flag::Raised
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Check whether a `MatchValue` depends only on the file path and literals.
fn is_file_only_value(value: &MatchValue) -> Flag {
    match value {
        MatchValue::Bytes(_)
        | MatchValue::ByteSet(_)
        | MatchValue::Number(_)
        | MatchValue::Read(_, ryo_plan::pattern_plan::types::MatchProperty::File) => Flag::Raised,
        MatchValue::StripPrefix(inner, _) | MatchValue::StripSuffix(inner, _) => {
            is_file_only_value(inner)
        }
        MatchValue::Path(_)
        | MatchValue::Read(..)
        | MatchValue::Between(..)
        | MatchValue::BitLength(..)
        | MatchValue::Maximum(_)
        | MatchValue::DistinctCount(_)
        | MatchValue::SameSet(..)
        | MatchValue::Add(..)
        | MatchValue::Subtract(..) => Flag::Lowered,
    }
}
