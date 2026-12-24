//! Immutable compiled direct-pull program and compact candidate output types.

use crate::direct_walk::schema::WalkAction;
use aho_corasick::AhoCorasick;
use regex::bytes::Regex;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, TokenSelection};
use ryo_language::{Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgePath, MatchCondition, MatchExtent, MatchValue, Navigation,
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
}

impl fmt::Display for DirectCompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRegex => f.write_str("invalid regular expression in rule pack"),
            Self::ConflictingCommentGrammar => {
                f.write_str("conflicting comment directive grammar in rule pack")
            }
            Self::LiteralAutomaton => f.write_str("failed to build literal pre-screen automaton"),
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
    /// Optional exact source bytes filter.
    pub source_exact: SourceExact,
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

/// Fast 256-bit byte-presence pre-filter before running a full file-level regex.
#[derive(Clone, Copy, Debug)]
pub enum ScreenByteGuard {
    /// Run the compiled regex directly.
    None,
    /// Every match must contain at least one byte with its bit set in `words`.
    AnyByte([u64; 4]),
}

impl ScreenByteGuard {
    /// Whether `source` may satisfy this byte guard.
    #[inline]
    #[must_use]
    pub fn may_match(&self, source: &[u8]) -> Flag {
        let Self::AnyByte(words) = self else {
            return Flag::Raised;
        };
        if source.iter().any(|&byte| {
            let idx = usize::from(byte);
            words
                .get(idx >> 6_u32)
                .is_some_and(|word| (word & (1_u64 << (idx & 63))) != 0)
        }) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// One file-level regex paired with its optional sound byte-presence guard.
#[derive(Clone, Debug)]
pub struct ScreenedRegex {
    /// Fast byte-class pre-filter derived from the regex HIR.
    pub byte_guard: ScreenByteGuard,
    /// Compiled unanchored byte regex.
    pub regex: Regex,
}

/// Optional pre-parse regex screener for token-root clauses.
#[derive(Clone, Debug)]
pub enum RegexScreen {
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

/// Equi-join fact condition (`left.property == right.property`) used to prune large Cartesian edge joins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EquiFactJoin {
    /// First bound slot index.
    pub left: Count,
    /// Second bound slot index.
    pub right: Count,
    /// Language property compared for equality.
    pub property: SyntaxProperty,
}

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
    /// Remaining conditions evaluated ONLY on surviving candidates.
    pub conditions: Box<[CompiledCondition]>,
    /// Equi-fact conditions (`a.prop == b.prop`) used to hash-join large edge combinations.
    pub equi_joins: Box<[EquiFactJoin]>,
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
    /// Whether evaluating this clause's root shape inspects direct children of the root node.
    pub root_needs_children: Flag,
    /// Precomputed per-clause subtree descent mask (indexed by `KindBits`):
    /// `Flag::Raised` iff this clause can match a node inside a subtree of that kind.
    pub descend_mask: Box<[Flag]>,
}

/// Immutable compiled direct-pull program shared across worker threads.
#[derive(Clone, Debug)]
pub struct DirectProgram {
    /// All compiled clauses in pack order.
    pub clauses: Box<[CompiledClause]>,
    /// Direct O(1) lookup table indexed by `KindBits`: node clauses whose root matches that kind.
    pub by_kind: Box<[Box<[ClauseId]>]>,
    /// Node clauses whose root matches any kind (unconstrained root kind list).
    pub any_kind_clauses: Box<[ClauseId]>,
    /// Direct O(1) lookup table indexed by `KindBits`: token/element root clauses.
    pub token_by_kind: Box<[Box<[ClauseId]>]>,
    /// Token/element root clauses matching any token kind.
    pub any_token_clauses: Box<[ClauseId]>,
    /// Whether any clause in the pack has a `Token` or `Element` root.
    pub has_token_roots: Flag,
    /// Precomputed `GrammarClosure` descent table indexed by `KindBits` (union over all clauses).
    pub descend: Box<[WalkAction]>,
    /// Per-production reachable kind sets from `GrammarClosure` for per-file pruning.
    pub grammar_children: Box<[Box<[KindBits]>]>,
    /// Up-front directory gate before listing files.
    pub directory_gate: DirectoryGate,
    /// Optional single-pass literal screener before parsing.
    pub literal_screen: LiteralScreen,
    /// Optional single-pass regex screener before parsing.
    pub regex_screen: RegexScreen,
    /// Shared pack-level comment directive grammar.
    pub comment_grammar: CommentDirectiveGrammar,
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

/// One structurally matched candidate ready for surviving-candidate condition evaluation.
#[derive(Clone, Debug)]
pub struct StructuralHit<Node> {
    /// Index into `DirectProgram::clauses`.
    pub clause: ClauseId,
    /// Ordered capture slots (`slot 0` first).
    pub bindings: Vec<BoundSlot<Node>>,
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
        | MatchValue::Number(_)
        | MatchValue::Read(..)
        | MatchValue::Between(..) => Flag::Lowered,
    }
}

/// Check whether a condition compares only file-path values (`MatchProperty::File` and constants).
pub(crate) fn is_file_only_condition(cond: &MatchCondition) -> Flag {
    if is_file_only_value(&cond.left) == Flag::Raised
        && is_file_only_value(&cond.right) == Flag::Raised
        && matches!(
            cond.comparison,
            Comparison::Equal | Comparison::Unequal | Comparison::Matches | Comparison::Excludes
        )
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
