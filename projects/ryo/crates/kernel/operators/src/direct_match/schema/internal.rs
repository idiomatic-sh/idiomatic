//! Crate-internal screening, directive grammar, compiled shape, and binding IR contracts.

use super::super::concepts::vm_ir::ops::ByteWordGroup;
use super::super::concepts::vm_ir::schema::{
    CapturePattern, CompiledFactTest, CompiledFieldIndexTest, CompiledJoinTest, CompiledRegex,
    EdgeId, KeyOrderGuard, LineExact, OpSpellingFilter, RequiredNeedle,
};
use super::super::concepts::vm_ir::search::{
    CompiledAsciiCiMultiNeedle, CompiledByteRegex, CompiledMultiNeedle,
};
use super::{BitWord, ClauseId, DescendBits, KindFlagBits, KindTokCount, RequiredAdjacentToken};
use rustc_hash::FxHashSet;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SyntaxToken, TokenSelection};
use ryo_language::{Flag, KindBits, NameText, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, MatchElement, Navigation, PolicyScope, Seal,
};
use ryo_table::table::types::Count;
use std::borrow::Borrow;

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
/// Fast-gate flag: clause requires the same needle byte at least twice.
pub(crate) const FG_NEEDLE_TWICE: u8 = 1 << 5;

/// Screened-clause flag: clause belongs to a rule's exclude set.
pub(crate) const SC_IS_EXCLUDE: u8 = 1 << 0;
/// Screened-clause flag: clause requires descending unknown kinds (`>= 1024`).
pub(crate) const SC_DESCEND_UNKNOWN: u8 = 1 << 1;
/// Screened-clause flag: clause is a token-root clause.
pub(crate) const SC_HAS_TOKEN_ROOT: u8 = 1 << 2;
/// Screened-clause flag: clause requires lexical tokens.
pub(crate) const SC_NEEDS_TOKENS: u8 = 1 << 3;
/// Screened-clause flag: clause requires CFG analysis.
pub(crate) const SC_NEEDS_CFG: u8 = 1 << 4;
/// Screened-clause flag: clause inspects ancestor frames.
pub(crate) const SC_NEEDS_ANCESTORS: u8 = 1 << 5;

/// Dense compile-time deduplicated spatial AST kind-set identifier.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct SpatialSetId(pub(crate) u16);

/// Compile-time deduplicated spatial containment reference on a line-root clause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClauseSpatialRef {
    /// Unfiltered source lines.
    None,
    /// Skip lines overlapping any AST node in `spatial_sets[id]`.
    Outside(SpatialSetId),
    /// Keep only lines contained within an AST node in `spatial_sets[id]`.
    Inside(SpatialSetId),
}

/// Index into `RegexScreen::Patterns::ci_chunks`, avoiding `u16::MAX` sentinel collisions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChunkSlot {
    /// Word is not assigned to a case-insensitive chunk.
    Absent,
    /// Zero-based index into `ci_chunks`.
    At(u16),
}

/// Index into a literal or regex screen pattern table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ScreenId(pub(crate) usize);

/// Borrowed UTF-8 bytes extracted from a textual `SyntaxValue`.
pub(crate) enum FactBytes<'a> {
    /// Fact was absent or non-textual.
    Absent,
    /// Borrowed UTF-8 byte slice of the fact value.
    Bytes(&'a [u8]),
}

/// Return `Flag::Raised` for single-valued textual properties that support zero-alloc `with_fact_bytes`.
#[inline]
pub(crate) const fn is_borrowed_text_fact(prop: SyntaxProperty) -> Flag {
    if matches!(
        prop,
        SyntaxProperty::StaticName
            | SyntaxProperty::QualifiedName
            | SyntaxProperty::BindingKind
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::StringRaw
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericSuffix
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::ConstantKey
            | SyntaxProperty::PatternFlags
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Project a text-like `SyntaxValue` into borrowed UTF-8 bytes.
#[inline]
pub(crate) fn syntax_value_bytes(val: &SyntaxValue) -> FactBytes<'_> {
    match val {
        SyntaxValue::BindingState(state) => FactBytes::Bytes(NameText::from(*state).0.as_bytes()),
        SyntaxValue::BindingAccess(access) => {
            FactBytes::Bytes(NameText::from(*access).0.as_bytes())
        }
        SyntaxValue::PatternStatus(status) => {
            FactBytes::Bytes(NameText::from(*status).0.as_bytes())
        }
        SyntaxValue::Text(text) => FactBytes::Bytes(text.as_bytes()),
        SyntaxValue::Absent
        | SyntaxValue::Number(_)
        | SyntaxValue::Expression(_)
        | SyntaxValue::FloatOrder { .. }
        | SyntaxValue::Items(_) => FactBytes::Absent,
    }
}

/// Exact bytes of a distinct textual partition. No allocation on repeat lookups.
#[derive(Hash, Eq, PartialEq)]
pub(crate) struct PartitionKey(pub(crate) Box<[u8]>);

impl Borrow<[u8]> for PartitionKey {
    fn borrow(&self) -> &[u8] {
        &self.0
    }
}

/// Optional maximum byte offset bound for a clause anchor.
#[derive(Clone, Copy, Debug)]
pub(crate) enum MaxByteOffset {
    /// No end-offset ceiling.
    Unbounded,
    /// Anchor end offset must not exceed this bound.
    AtMost(Offset),
}

/// Optional precompiled regex attached to one `CompiledCondition`.
#[derive(Clone, Debug)]
pub(crate) enum ConditionRegex {
    /// Condition does not evaluate a regex.
    None,
    /// Precompiled byte regex for `matches` / `excludes` / `glob` / `not glob`.
    Pattern(Box<CompiledRegex>),
}

/// Pre-indexed length-prefixed tuple lookup table for O(1) `(a, b, ...) in @TABLE` checks.
#[derive(Clone, Debug)]
pub(crate) enum CompiledTupleSet {
    /// Condition does not evaluate a tuple set.
    None,
    /// Pre-encoded tuple membership hash set.
    Indexed(Box<FxHashSet<Box<[u8]>>>),
}

/// Static compile-time evaluation flags and `Op` slot reads precomputed for one `CompiledCondition`.
#[derive(Clone, Debug)]
pub(crate) struct ConditionMeta {
    /// Deduplicated capture slots whose `MatchProperty::Op` token span is read by this condition.
    pub(crate) op_slots: Box<[Count]>,
    /// Raised when either side reads `Line`, `EndLine`, `Column`, or `FileLines`.
    pub(crate) needs_lines: Flag,
    /// Raised when either side contains any `ChildCount` subexpression.
    pub(crate) has_child_counts: Flag,
    /// Raised when either side contains any group-window or file-stream operator.
    pub(crate) has_window: Flag,
    /// Raised when either side contains a group-window aggregate (`Maximum` or `DistinctCount`).
    pub(crate) has_group_win: Flag,
    /// Raised when either side contains a file-preorder stream operator outside a group series.
    pub(crate) has_file_stream: Flag,
}

/// One provider syntax fact read required by a condition or extraction expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct FactRead {
    /// Bound capture slot ordinal to query.
    pub(crate) slot: Count,
    /// Provider syntax property to fetch.
    pub(crate) property: SyntaxProperty,
}

/// Compiled finding suppression / comment-audit policy for one clause.
#[derive(Clone, Debug)]
pub(crate) enum CompiledPolicy {
    /// Always emit matched findings without suppression.
    Unconditional,
    /// Scoped attribute suppression request with pre-split trimmed target names.
    SuppressAttributes {
        /// Pre-split trimmed target diagnostic names (zero per-hit splitting).
        targets: Box<[Box<str>]>,
        /// Scope anchor (`Finding` or enclosing `Binding(slot)`).
        owner: PolicyScope,
    },
    /// Suppress findings covered by matching inline comments for these rule codes.
    Comments(Box<[Box<str>]>),
    /// Audit inline suppression comments matching these rule codes.
    AuditComments(Box<[Box<str>]>),
}

/// Adjacency scope required by a token-root clause on a preceding same-kind token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AdjacentSameKind {
    /// No immediately adjacent same-kind token requirement.
    None,
    /// Immediately preceding significant token must share the same kind (`prior`).
    Prior,
    /// Immediately preceding lexical or trivia token must share the same kind (`prev`).
    Prev,
}

/// Compact runtime metadata retained only for token-root clauses.
#[derive(Clone, Debug)]
pub(crate) struct TokenRootMeta {
    /// Allowed token kind codes (`empty` = any token).
    pub(crate) kinds: Box<[KindBits]>,
    /// Raised when the clause captures the whole token without regex group splitting.
    pub(crate) whole_tokens: Flag,
    /// Raised when tokens can be scanned flat from the file root without AST scoping.
    pub(crate) flat_scope: Flag,
    /// Raised when the matched token must sit at line head.
    pub(crate) require_line_head: Flag,
    /// Raised when an earlier token of the same kind must exist.
    pub(crate) require_prior_same_kind: Flag,
    /// Adjacency scope required for an immediately preceding same-kind token.
    pub(crate) require_adjacent_same_kind: AdjacentSameKind,
    /// Raised when `owner_kinds` restricts the immediately owning AST node.
    pub(crate) has_owner_kinds: Flag,
    /// Allowed owning AST node kind mask.
    pub(crate) owner_kinds: Box<KindMask>,
    /// Raised when `req_anc_kinds` requires a matching ancestor (including owner).
    pub(crate) has_req_anc: Flag,
    /// Required ancestor kind mask.
    pub(crate) req_anc_kinds: Box<KindMask>,
    /// Raised when `req_proper_anc_kinds` requires a matching proper ancestor.
    pub(crate) has_req_proper_anc: Flag,
    /// Required proper ancestor kind mask.
    pub(crate) req_proper_anc_kinds: Box<KindMask>,
    /// Positive root regexes evaluated on each candidate token.
    pub(crate) root_matches: Box<[CompiledRegex]>,
}

/// Whether a clause anchors on AST nodes or lexical tokens.
#[derive(Clone, Debug)]
pub(crate) enum TokenRootPresence {
    /// Clause anchors on AST nodes (or file/line roots).
    NodeOnly,
    /// Clause anchors on lexical tokens with attached metadata.
    Token(TokenRootMeta),
}

/// Compiler-intermediate structural shape before bytecode lowering.
#[derive(Clone, Debug)]
pub(crate) struct CompiledShape {
    /// Element domain (`Node`, `Token`, `File`, `Line`).
    pub(crate) element: MatchElement,
    /// Allowed kind codes for this shape.
    pub(crate) kinds: Box<[KindBits]>,
    /// Precomputed token/kind mask derived from `kinds`.
    pub(crate) kind_mask: TokenSelection,
    /// Required operator tag kind codes.
    pub(crate) tags: Box<[KindBits]>,
    /// Allowed operator spelling filter.
    pub(crate) op_spellings: OpSpellingFilter,
    /// Excluded operator spellings.
    pub(crate) exclude_op_spellings: Box<[Box<[u8]>]>,
    /// Allowed exact source text sets.
    pub(crate) source_one_of: Box<[ByteWordGroup]>,
    /// Excluded exact source texts.
    pub(crate) exclude_source_one_of: ByteWordGroup,
    /// Pushed field-index predicates.
    pub(crate) field_index_tests: Box<[CompiledFieldIndexTest]>,
    /// Pushed single-slot fact predicates.
    pub(crate) fact_tests: Box<[CompiledFactTest]>,
    /// Pushed disjunctive single-slot fact predicate groups.
    pub(crate) fact_or_tests: Box<[Box<[CompiledFactTest]>]>,
    /// Pushed two-slot join predicates.
    pub(crate) join_tests: Box<[CompiledJoinTest]>,
    /// Positive compiled byte regexes.
    pub(crate) matches: Box<[CompiledRegex]>,
    /// Negative compiled byte regexes.
    pub(crate) excludes: Box<[CompiledRegex]>,
    /// Required pre-filter needles.
    pub(crate) required_needles: Box<[RequiredNeedle]>,
    /// Raised when line-head alignment is required.
    pub(crate) line_head: Flag,
    /// Optional exact 1-based line number requirement.
    pub(crate) line_exact: LineExact,
    /// Capture mode (`None`, `Project`, etc.).
    pub(crate) capture: CaptureMode,
    /// Capture pattern (`Whole` vs regex group).
    pub(crate) capture_pattern: CapturePattern,
    /// Outgoing structural edges from this shape.
    pub(crate) edges: Box<[CompiledEdge]>,
    /// Raised when this shape or any descendant edge captures a slot.
    pub(crate) has_captures: Flag,
    /// Raised when this shape or any descendant edge reads `field_index`.
    pub(crate) uses_index: Flag,
    /// Raised when this shape requires a preceding sibling.
    pub(crate) requires_after: Flag,
    /// Raised when this shape requires a following sibling.
    pub(crate) requires_before: Flag,
    /// Raised when this shape or any descendant edge inspects parent/ancestors.
    pub(crate) needs_parent: Flag,
}

/// Explicit non-recursive drop stack for `CompiledShape`.
struct ShapeDropStack(Vec<Box<[CompiledEdge]>>);

impl ShapeDropStack {
    /// Detach child edge slices from `edges` onto the stack so dropping `CompiledShape` is non-recursive.
    fn push_children(&mut self, mut edges: Box<[CompiledEdge]>) {
        for edge in &mut edges {
            if !edge.target.edges.is_empty() {
                self.0
                    .push(std::mem::replace(&mut edge.target.edges, Box::new([])));
            }
        }
    }
}

impl Drop for CompiledShape {
    fn drop(&mut self) {
        if self.edges.is_empty() {
            return;
        }
        let mut stack = ShapeDropStack(vec![std::mem::replace(&mut self.edges, Box::new([]))]);
        while let Some(edges) = stack.0.pop() {
            stack.push_children(edges);
        }
    }
}

/// One compiled structural edge inside `CompiledShape::edges`.
#[derive(Clone, Debug)]
pub(crate) struct CompiledEdge {
    /// Unique edge ordinal within the clause.
    pub(crate) id: EdgeId,
    /// Axis navigation direction.
    pub(crate) navigation: Navigation,
    /// Wrapper-peeling path (`Direct`, `Through`, `ThroughAny`).
    pub(crate) through: EdgePath,
    /// Quantifier seal (`Exists`, `Absent`, `First`, `Last`, `Count`, `MoreThan`).
    pub(crate) seal: Seal,
    /// Optional hash-keyed sibling join specification.
    pub(crate) key: EdgeKey,
    /// Optional monotonic offset guard for self-joins.
    pub(crate) order_guard: KeyOrderGuard,
    /// Grammar closure mask for subtree skipping during descendant traversal.
    pub(crate) skip_descend_mask: KindMask,
    /// Raised when this edge does not depend on outer bound slots.
    pub(crate) row_independent: Flag,
    /// Target shape matched across this edge.
    pub(crate) target: CompiledShape,
}

/// Optional directory prefix gate shared across all clauses in a pack.
#[derive(Clone, Debug)]
pub(crate) enum DirectoryGate {
    /// Pack may match files in any directory.
    AllDirectories,
    /// Pack can only match files under one of these normalized directory prefixes.
    Prefixes(Box<[Box<str>]>),
}

/// Deduplicated group of clauses sharing identical file-level guard predicates.
#[derive(Clone, Debug)]
pub(crate) struct FileGuardGroup {
    /// Representative clause whose file guards are evaluated once for the group.
    pub(crate) representative: ClauseId,
    /// All member clauses that share `representative`'s file guards.
    pub(crate) members: Box<[ClauseId]>,
}

/// Compact metadata for one screened clause used during per-file admission.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ScreenedClauseMeta {
    /// Zero-based clause ordinal.
    pub(crate) cid: u16,
    /// Owning rule ordinal.
    pub(crate) rule: u16,
    /// Index into `BaseAdmitState::descend_pool`.
    pub(crate) descend_idx: u16,
    /// Bitmask of `SC_*` screened-clause demand flags.
    pub(crate) flags: u8,
}

/// Flat descriptor of one clause's conjunctive literal screen groups.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FlatLitClause {
    /// Zero-based clause ordinal.
    pub(crate) cid: u16,
    /// Starting index in `BaseAdmitState::flat_lit_groups`.
    pub(crate) group_start: u32,
    /// Number of conjunctive literal groups.
    pub(crate) group_len: u16,
}

/// Flat descriptor of one clause's conjunctive regex screen identifiers.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FlatRegexClause {
    /// Zero-based clause ordinal.
    pub(crate) cid: u16,
    /// Starting index in `BaseAdmitState::flat_regex_ids`.
    pub(crate) id_start: u32,
    /// Number of regex screen identifiers.
    pub(crate) id_len: u16,
}

/// One 64-node bitmask word activated inside `trie_live` by a screened clause delta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TrieWordMask {
    /// Zero-based word index into `trie_live`.
    pub(crate) word: u32,
    /// Bitmask merged with bitwise OR into `trie_live[word]`.
    pub(crate) mask: u64,
}

/// Precomputed trie and kind-flag activation deltas for one screened clause.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ScreenedClauseDelta {
    /// Zero-based clause ordinal.
    pub(crate) clause: ClauseId,
    /// Starting index in `BaseAdmitState::delta_trie_words`.
    pub(crate) trie_start: u32,
    /// Number of word-packed trie masks activated by this clause.
    pub(crate) trie_len: u32,
    /// Starting index in `BaseAdmitState::delta_kinds`.
    pub(crate) kind_start: u32,
    /// Number of anchor kinds activated by this clause.
    pub(crate) kind_len: u16,
    /// Raised when the anchor root requires token loading.
    pub(crate) root_needs_tokens: Flag,
    /// Raised when the anchor root reuses cached parent tokens.
    pub(crate) reuses_root_tokens: Flag,
}

/// Compact post-parse node-kind presence screen for one clause.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CompactNodeScreen {
    /// Zero-based clause ordinal.
    pub(crate) cid: u16,
    /// Raised when the clause also has multi-alternative `required_node_kinds`.
    pub(crate) has_extra: Flag,
    /// 256-bit required node-kind mask.
    pub(crate) mask: [u64; 4],
}

/// Compact post-parse token-kind presence screen for one clause.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CompactTokenScreen {
    /// Zero-based clause ordinal.
    pub(crate) cid: u16,
    /// Required adjacent same-kind token kind, if any.
    pub(crate) adj_tok: RequiredAdjacentToken,
    /// Raised when the clause also has multi-alternative `required_token_kinds`.
    pub(crate) has_extra: Flag,
    /// 256-bit required token-kind mask.
    pub(crate) mask: [u64; 4],
}

/// Precomputed baseline admission state for unscreened clauses plus delta tables for screened clauses.
#[derive(Clone, Debug)]
pub(crate) struct BaseAdmitState {
    /// Monotonic non-zero program identity used for per-worker prepared-table cache validation.
    pub(crate) program_id: u64,
    /// Baseline admitted-clause bitmask words (unscreened clauses pre-set).
    pub(crate) admitted_bits: Box<[BitWord]>,
    /// Per-rule baseline flag indicating whether an unscreened emit clause is active.
    pub(crate) base_rule_has_emit: Box<[Flag]>,
    /// Baseline AST descend-kind bitset from unscreened clauses.
    pub(crate) descend_bits: DescendBits,
    /// Number of active 64-bit words in `descend_bits`.
    pub(crate) descend_words: usize,
    /// Raised when any unscreened clause descends unknown kinds (`>= 1024`).
    pub(crate) descend_unknown: Flag,
    /// Raised when any unscreened clause is a token-root clause.
    pub(crate) has_token_roots: Flag,
    /// Raised when any unscreened clause requires lexical tokens.
    pub(crate) needs_tokens: Flag,
    /// Raised when any unscreened clause requires CFG analysis.
    pub(crate) needs_cfg: Flag,
    /// Raised when any unscreened clause inspects ancestors.
    pub(crate) needs_ancestors: Flag,
    /// Raised when at least one emit clause is unscreened.
    pub(crate) any_unscreened: Flag,
    /// Baseline live trie-node bitset words.
    pub(crate) trie_live: Box<[BitWord]>,
    /// Baseline per-kind active/descend/token-cache flags.
    pub(crate) kind_flags: Box<[KindFlagBits]>,
    /// Baseline per-kind active root-token clause counts.
    pub(crate) kind_tok_counts: Box<[KindTokCount]>,
    /// Deduplicated pool of per-clause `DescendBits` masks.
    pub(crate) descend_pool: Box<[DescendBits]>,
    /// Screened emit clause metadata.
    pub(crate) emit_screened_meta: Box<[ScreenedClauseMeta]>,
    /// Screened exclude clause metadata.
    pub(crate) exclude_screened_meta: Box<[ScreenedClauseMeta]>,
    /// Flat literal screen clause descriptors.
    pub(crate) flat_lit_clauses: Box<[FlatLitClause]>,
    /// Flat `(start, len)` spans into `flat_lit_ids`.
    pub(crate) flat_lit_groups: Box<[(u32, u16)]>,
    /// Flat literal screen pattern identifiers (full 32-bit `ScreenId`).
    pub(crate) flat_lit_ids: Box<[u32]>,
    /// Flat regex screen clause descriptors.
    pub(crate) flat_regex_clauses: Box<[FlatRegexClause]>,
    /// Flat regex screen pattern identifiers (full 32-bit `ScreenId`).
    pub(crate) flat_regex_ids: Box<[u32]>,
    /// Compact post-parse node-kind presence screens.
    pub(crate) node_tree_screens: Box<[CompactNodeScreen]>,
    /// Bitset of clauses having an entry in `node_tree_screens`.
    pub(crate) node_screen_bits: Box<[u64]>,
    /// Dense map from clause ordinal to index in `node_tree_screens` (`u16::MAX` if absent).
    pub(crate) node_screen_slot: Box<[u16]>,
    /// Compact post-parse token-kind presence screens.
    pub(crate) token_tree_screens: Box<[CompactTokenScreen]>,
    /// Bitset of clauses having an entry in `token_tree_screens`.
    pub(crate) token_screen_bits: Box<[u64]>,
    /// Dense map from clause ordinal to index in `token_tree_screens` (`u16::MAX` if absent).
    pub(crate) token_screen_slot: Box<[u16]>,
    /// Flat pool of word-packed trie masks referenced by `ScreenedClauseDelta`.
    pub(crate) delta_trie_words: Box<[TrieWordMask]>,
    /// Flat pool of kind codes referenced by `ScreenedClauseDelta`.
    pub(crate) delta_kinds: Box<[u16]>,
    /// Per-screened-emit-clause activation deltas.
    pub(crate) screened_deltas: Box<[ScreenedClauseDelta]>,
    /// Bitset of clauses having an entry in `screened_deltas`.
    pub(crate) screened_delta_bits: Box<[u64]>,
    /// Dense map from clause ordinal to index in `screened_deltas` (`u16::MAX` if absent).
    pub(crate) screened_delta_slot: Box<[u16]>,
    /// Bitset of emit clauses having a non-empty `required_semantic` summary mask.
    pub(crate) semantic_screen_bits: Box<[u64]>,
    /// Bitset of emit clauses dispatched through `binding_root_clauses`.
    pub(crate) binding_root_bits: Box<[u64]>,
    /// Bitset of emit clauses requiring a preorder AST traversal.
    pub(crate) ast_clause_bits: Box<[u64]>,
    /// Per-screened-exclude-clause activation deltas.
    pub(crate) exclude_deltas: Box<[ScreenedClauseDelta]>,
}

/// One `<= 64`-pattern 2-level SIMD Teddy + per-needle `Finder` case-sensitive literal screening chunk.
#[derive(Clone, Debug)]
pub(crate) struct LiteralChunk {
    /// Kernel-owned 2-level SIMD Teddy + per-needle `memmem` index (zero AC DFA tail scans).
    pub(crate) ac: CompiledMultiNeedle,
    /// Starting index of this chunk's 8-needle sub-chunk states inside `ScreenWorkerScratch::lit_sub_state`.
    pub(crate) sub_state_base: u32,
    /// Global `ScreenId` corresponding to each local pattern ordinal.
    pub(crate) ids: Box<[ScreenId]>,
}

/// One `<= 64`-pattern ASCII case-insensitive multi-needle screening chunk.
#[derive(Clone, Debug)]
pub(crate) struct CiLiteralChunk {
    /// Kernel-owned ASCII case-insensitive Aho-Corasick automaton supporting O(N) overlapping scans.
    pub(crate) ac: CompiledAsciiCiMultiNeedle,
    /// Bitmask with all local pattern bits set.
    pub(crate) local_all: u64,
    /// Longest pattern byte length inside this chunk (exact rewind window after `find_first`).
    pub(crate) max_pat_len: usize,
    /// Global `ScreenId` corresponding to each local pattern bit.
    pub(crate) ids: Box<[ScreenId]>,
}

/// Byte-profile predicate evaluated in O(1) against the lazy chunked SWAR `FileByteProfile`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ByteProfilePredicate {
    /// Exact presence of a single byte (`0..=255`) in the file.
    Byte(u8),
    /// Presence of any non-ASCII byte (`>= 0x80`) in the file.
    NonAscii,
}

/// Execution lane assigned to one interned literal `ScreenId` for lazy on-demand screening.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LiteralLane {
    /// Multi-needle 2-level SIMD Teddy chunk at `chunks[chunk]` and local pattern ordinal `local`.
    Chunk {
        /// Zero-based index into `LiteralScreen::Automaton::chunks`.
        chunk: u16,
        /// Zero-based local pattern ordinal within `chunks[chunk]`.
        local: u8,
    },
    /// Unified lazy chunked SWAR `FileByteProfile` check (zero `memchr` calls, zero per-byte caches).
    ByteProfile(ByteProfilePredicate),
}

/// Compiled pack-wide pre-parse literal screening table.
#[derive(Clone, Debug)]
pub(crate) enum LiteralScreen {
    /// Pack has no literal screens.
    Disabled,
    /// Active length-tiered SIMD Teddy literal screen paired with unified `FileByteProfile` lanes.
    Automaton {
        /// Lazy length-tiered multi-needle SIMD Teddy chunks scanned at most once per file on demand.
        chunks: Box<[LiteralChunk]>,
        /// Dense per-`ScreenId` execution lane dispatch table (`Chunk` or `ByteProfile`).
        lanes: Box<[LiteralLane]>,
        /// Total number of distinct literal screen bits.
        pattern_count: Count,
        /// Total number of 8-needle sub-chunk slots across all `chunks`.
        sub_chunk_count: Count,
    },
}

/// One specialized or general pre-parse regex screen pattern.
#[derive(Clone, Debug)]
pub(crate) enum RegexScreenEntry {
    /// General byte regex evaluated lazily via zero-alloc short-circuiting `CompiledByteRegex::is_match`.
    General(CompiledByteRegex),
    /// Pruned/unreferenced entry that no live clause queries.
    Unused,
    /// Case-insensitive ASCII word alternation backed by lazy CI chunks.
    CiAscii(Box<[ScreenId]>),
    /// Case-insensitive ASCII word alternation that also passes on non-ASCII/backslash escapes.
    CiAsciiEscape(Box<[ScreenId]>),
    /// 128-bit ASCII byte membership mask checked in O(1) via `FileByteProfile`.
    AsciiMask([u64; 2]),
    /// Minimum single-line byte length requirement.
    MinLineLen(Count),
    /// Specialized control-byte + Unicode scalar range character-class matcher.
    CharClass {
        /// Packed 32-bit mask of ASCII control bytes (`0x00..0x20`) that satisfy the class.
        control_mask: u32,
        /// 128-bit mask over UTF-8 leading bytes (`0x80..=0xFF`).
        unicode_lead_mask: [u64; 2],
        /// Inclusive Unicode scalar ranges satisfying the class.
        unicode_ranges: Box<[(char, char)]>,
    },
    /// Fast control/non-ASCII pre-check guarding a general byte regex.
    NonPrintable {
        /// Packed 32-bit mask of ASCII control bytes (`0x00..0x20`) that may trigger a match.
        control_mask: u32,
        /// Raised when non-ASCII bytes can also trigger a match.
        needs_non_ascii: Flag,
        /// Full byte regex verified only when the pre-check triggers.
        regex: CompiledByteRegex,
    },
}

/// Compiled pack-wide pre-parse regex screening table.
#[derive(Clone, Debug)]
pub(crate) enum RegexScreen {
    /// Pack has no regex screens.
    Disabled,
    /// Active regex screen table with lazy case-insensitive word chunks and individual short-circuiting general regexes.
    Patterns {
        /// Per-`ScreenId` regex screen entries.
        entries: Box<[RegexScreenEntry]>,
        /// Lazy ASCII case-insensitive word chunks.
        ci_chunks: Box<[CiLiteralChunk]>,
        /// Map from CI word ordinal to owning chunk index.
        ci_word_chunk: Box<[ChunkSlot]>,
        /// Total number of distinct CI words.
        ci_word_count: Count,
    },
}

/// Whether a named capture group exists in a comment directive regex.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CaptureGroupSlot {
    /// Named capture group is absent from the grammar regex.
    Absent,
    /// Zero-based capture group index in the compiled regex.
    Group(Count),
}

/// Pre-resolved named capture group indices for comment suppression directives.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DirectiveGroups {
    /// Group capturing the comma/space-separated rule code list.
    pub(crate) list: CaptureGroupSlot,
    /// Group capturing one rule code name inside `entry`.
    pub(crate) name: CaptureGroupSlot,
    /// Optional group marking auditable codes inside `entry`.
    pub(crate) audit: CaptureGroupSlot,
    /// Group matching same-line suppression directives.
    pub(crate) same: CaptureGroupSlot,
    /// Group matching next-line suppression directives.
    pub(crate) next: CaptureGroupSlot,
    /// Group matching previous-line suppression directives.
    pub(crate) prev: CaptureGroupSlot,
    /// Group matching relative line-count suppression directives.
    pub(crate) lines: CaptureGroupSlot,
    /// Group matching top-level file suppression directives.
    pub(crate) file: CaptureGroupSlot,
    /// Group matching anywhere-in-file suppression directives.
    pub(crate) file_any: CaptureGroupSlot,
    /// Group matching block-scoped disable directives.
    pub(crate) disable: CaptureGroupSlot,
    /// Group matching span-contained disable directives.
    pub(crate) disable_span: CaptureGroupSlot,
    /// Group matching flat (unindented) disable directives.
    pub(crate) disable_flat: CaptureGroupSlot,
    /// Group matching re-enable directives.
    pub(crate) enable: CaptureGroupSlot,
    /// Optional group delimiting the directive span within the comment body.
    pub(crate) span: CaptureGroupSlot,
}

/// Active directive and entry regexes with pre-resolved named group slots.
#[derive(Clone, Debug)]
pub(crate) struct ActiveCommentGrammar {
    /// Regex recognizing a comment directive body.
    pub(crate) directive: CompiledByteRegex,
    /// Regex parsing individual rule codes out of the directive list group.
    pub(crate) entry: CompiledByteRegex,
    /// Pre-resolved named capture group indices.
    pub(crate) groups: DirectiveGroups,
}

/// Compiled comment-directive grammar shared by comment suppression and audit rules.
#[derive(Clone, Debug)]
pub(crate) enum CommentDirectiveGrammar {
    /// Pack does not use comment-directive suppression or auditing.
    Unused,
    /// Active directive and entry regexes with pre-resolved named group slots.
    Active(Box<ActiveCommentGrammar>),
}

/// Underlying AST node, token, or leaf handle stored inside a `BoundSlot`.
#[derive(Clone, Copy, Debug)]
pub(crate) enum DirectBoundNode<Node> {
    /// Bound directly to an AST node handle.
    Node(Node),
    /// Bound to a lexical token together with its owning AST node handle.
    Token {
        /// Owning AST node handle.
        owner: Node,
        /// Matched lexical token metadata.
        token: SyntaxToken,
    },
    /// Bound to a synthetic leaf span (regex capture group, file, or line).
    Leaf,
}

/// Compile-time deduplicated `ancestor_count(slot, kinds)` query specification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AncCountQuery {
    /// Capture slot whose enclosing ancestors are counted.
    pub(crate) slot: Count,
    /// Sorted unique ancestor kind codes counted for `slot`.
    pub(crate) kinds: Box<[KindBits]>,
}

/// Reference to precomputed `ancestor_count` results in `MatcherState::anc_pool`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AncKindsRef {
    /// No ancestor counts recorded for this slot.
    None,
    /// Contiguous slice `anc_pool[start..start + len]` of `SlotAncCount` entries.
    Range {
        /// Zero-based start index into `MatcherState::anc_pool`.
        start: u32,
        /// Number of `SlotAncCount` entries recorded for this slot.
        len: u16,
    },
}

/// One precomputed `ancestor_count` result associated with a bound capture slot (O(1) storage).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SlotAncCount {
    /// Bound capture slot ordinal.
    pub(crate) slot: Count,
    /// Zero-based index into `CompiledClause::anc_count_queries`.
    pub(crate) query_idx: u16,
    /// Exact count of enclosing ancestors matching `anc_count_queries[query_idx].kinds`.
    pub(crate) count: u32,
}
