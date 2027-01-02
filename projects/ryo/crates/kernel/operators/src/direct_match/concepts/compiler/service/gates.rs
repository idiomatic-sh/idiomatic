//! Grammar descent bitmasks, first-byte masks, max-end bounds, and required root needles.

use super::gates_needles;
use crate::direct_match::concepts::compiler::types::DraftClause;
use crate::direct_match::concepts::compiler_screening::types::{
    BindingRootSlice, GrammarReachIndex,
};
use crate::direct_match::concepts::compiler_shape::constants::{
    ASCII_LIMIT, KIND_MASK_BITS, WORD_MASK, WORD_SHIFT,
};
use crate::direct_match::concepts::compiler_shape::types::{
    CompilerByte, FactSpanCmpKey, FirstByteInfo, FirstByteMask, NeedlesAndMask, RootFactSpanCmp,
    WordSlice,
};
use crate::direct_match::concepts::program_ir::schema::{
    CompiledEdge, CompiledShape, MaxByteOffset, SkipDescendMask, TokenRootPresence,
};
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, CompiledRegex, DESCEND_BITS_EMPTY, DescendBits, RequiredNeedle,
};
use crate::direct_match::concepts::vm_trie::schema::TrieSpanBound;
use crate::direct_match::schema::CompiledCondition;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, Flag, GrammarClosure, KindBits, Offset};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, LineSpatialFilter, MatchElement, MatchProperty, MatchValue, Navigation,
};
use ryo_relations::description::types::ProviderCapabilities;

/// Retained stack capacity cap for reusable edge-traversal worklists.
const MAX_EDGE_STACK_CAP: usize = 64;

/// Intersects `current` with the union of first ASCII bytes across `words`.
fn intersect_word_set(current: FirstByteMask, words: WordSlice<'_>) -> FirstByteMask {
    let mut mask = [0_u64; 2];
    for word in words.0 {
        match word.first().copied() {
            Some(byte) if byte < ASCII_LIMIT => {
                if let Some(slot) = mask.get_mut(usize::from(byte >> WORD_SHIFT)) {
                    *slot |= 1_u64 << (byte & WORD_MASK);
                }
            }
            _ => return current,
        }
    }
    FirstByteMask([current.0[0] & mask[0], current.0[1] & mask[1]])
}

/// Intersects `current` with a single-byte ASCII constraint when `byte < ASCII_LIMIT`.
fn intersect_single_ascii(current: FirstByteMask, byte: CompilerByte) -> FirstByteMask {
    if byte.0 < ASCII_LIMIT {
        let mut mask = [0_u64; 2];
        let idx = usize::from(byte.0 >> WORD_SHIFT);
        if let Some(slot) = mask.get_mut(idx) {
            *slot |= 1_u64 << (byte.0 & WORD_MASK);
        }
        FirstByteMask([current.0[0] & mask[0], current.0[1] & mask[1]])
    } else {
        current
    }
}

/// Intersects `current` with the first-byte constraints of all positive regexes on `shape`.
fn intersect_regexes(mut current: FirstByteMask, matches: &[CompiledRegex]) -> FirstByteMask {
    for re in matches {
        match re {
            CompiledRegex::StartsWith(prefix) => {
                if let Some(&byte) = prefix.first() {
                    current = intersect_single_ascii(current, CompilerByte(byte));
                }
            }
            CompiledRegex::SingleByteClass(mask) => {
                current.0[0] &= mask[0];
                current.0[1] &= mask[1];
            }
            CompiledRegex::PrefixAsciiClass(data) => {
                if let Some(&byte) = data.prefix.first() {
                    current = intersect_single_ascii(current, CompilerByte(byte));
                } else if data.min_rep > 0 {
                    current.0[0] &= data.class[0];
                    current.0[1] &= data.class[1];
                } else {
                    // Empty prefix with zero minimum repetition places no first-byte bound.
                }
            }
            CompiledRegex::ExactOneOf(alts) => {
                if !alts.is_empty() {
                    current = intersect_word_set(current, WordSlice(alts));
                }
            }
            CompiledRegex::StartsWithOneOf(data) => {
                if data.has_first_byte == Flag::Raised {
                    current.0[0] &= data.first_byte[0];
                    current.0[1] &= data.first_byte[1];
                }
            }
            CompiledRegex::Full(data) => {
                if data.has_first_byte == Flag::Raised {
                    current.0[0] &= data.first_byte[0];
                    current.0[1] &= data.first_byte[1];
                }
            }
            CompiledRegex::AnyAsciiOrWords(_) | CompiledRegex::EndsWith(_) => {}
        }
    }
    current
}

/// Computes the 128-bit ASCII first-byte allow-mask and non-ASCII/empty eligibility of `shape`.
pub(super) fn shape_first_byte_info(shape: &CompiledShape) -> FirstByteInfo {
    let mut fb = FirstByteMask([u64::MAX; 2]);
    for set in &shape.source_one_of {
        if set.is_empty() {
            return FirstByteInfo {
                mask: FirstByteMask([0, 0]),
                allows_non_ascii_or_empty: Flag::Lowered,
            };
        }
        fb = intersect_word_set(fb, WordSlice(set));
    }
    fb = intersect_regexes(fb, &shape.matches);
    let allows_non_ascii_or_empty = if fb.0 == [u64::MAX; 2] {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    for re in &shape.excludes {
        if let CompiledRegex::StartsWith(prefix) = re
            && let [byte] = prefix.as_ref()
            && *byte < ASCII_LIMIT
            && let Some(word) = fb.0.get_mut(usize::from(*byte >> WORD_SHIFT))
        {
            *word &= !(1_u64 << (*byte & WORD_MASK));
        }
    }
    FirstByteInfo {
        mask: fb,
        allows_non_ascii_or_empty,
    }
}

/// Computes the 128-bit ASCII first-byte allow-mask implied by `shape`'s local tests.
pub(super) fn shape_first_byte(shape: &CompiledShape) -> FirstByteMask {
    shape_first_byte_info(shape).mask
}

/// Reverses an ordered comparison operator when swapping its left and right operands.
const fn flip_cmp(op: Comparison) -> Comparison {
    match op {
        Comparison::Less => Comparison::Greater,
        Comparison::AtMost => Comparison::AtLeast,
        Comparison::Greater => Comparison::Less,
        Comparison::AtLeast => Comparison::AtMost,
        Comparison::Equal => Comparison::Equal,
        Comparison::Unequal => Comparison::Unequal,
        Comparison::Matches => Comparison::Matches,
        Comparison::Excludes => Comparison::Excludes,
        Comparison::In => Comparison::In,
        Comparison::NotIn => Comparison::NotIn,
        Comparison::StartsWith => Comparison::StartsWith,
        Comparison::NotStartsWith => Comparison::NotStartsWith,
        Comparison::EndsWith => Comparison::EndsWith,
        Comparison::NotEndsWith => Comparison::NotEndsWith,
        Comparison::Glob => Comparison::Glob,
        Comparison::NotGlob => Comparison::NotGlob,
    }
}

/// Extracts a root-slot fact-versus-span comparison eligible for trie dispatch splitting.
pub(super) fn extract_root_fact_cmp_span(
    root: &CompiledShape,
    conds: &[CompiledCondition],
) -> RootFactSpanCmp {
    if !matches!(root.capture_pattern, CapturePattern::Whole) {
        return RootFactSpanCmp::Absent;
    }
    let slot = match root.capture {
        CaptureMode::Project => Count(0),
        CaptureMode::Operand(slot_idx) | CaptureMode::KeyOnly(slot_idx) => slot_idx,
        CaptureMode::Local => return RootFactSpanCmp::Absent,
    };
    for cond in conds {
        let op = cond.condition.comparison;
        if !matches!(
            op,
            Comparison::Less | Comparison::AtMost | Comparison::Greater | Comparison::AtLeast
        ) {
            continue;
        }
        match (&cond.condition.left, &cond.condition.right) {
            (
                MatchValue::Read(ls, MatchProperty::Fact(prop)),
                MatchValue::Read(rs, MatchProperty::Start),
            ) if *ls == slot && *rs == slot => {
                return RootFactSpanCmp::Found(FactSpanCmpKey {
                    property: *prop,
                    op,
                    bound: TrieSpanBound::Start,
                });
            }
            (
                MatchValue::Read(ls, MatchProperty::Fact(prop)),
                MatchValue::Read(rs, MatchProperty::End),
            ) if *ls == slot && *rs == slot => {
                return RootFactSpanCmp::Found(FactSpanCmpKey {
                    property: *prop,
                    op,
                    bound: TrieSpanBound::End,
                });
            }
            (
                MatchValue::Read(ls, MatchProperty::Start),
                MatchValue::Read(rs, MatchProperty::Fact(prop)),
            ) if *ls == slot && *rs == slot => {
                return RootFactSpanCmp::Found(FactSpanCmpKey {
                    property: *prop,
                    op: flip_cmp(op),
                    bound: TrieSpanBound::Start,
                });
            }
            (
                MatchValue::Read(ls, MatchProperty::End),
                MatchValue::Read(rs, MatchProperty::Fact(prop)),
            ) if *ls == slot && *rs == slot => {
                return RootFactSpanCmp::Found(FactSpanCmpKey {
                    property: *prop,
                    op: flip_cmp(op),
                    bound: TrieSpanBound::End,
                });
            }
            _ => {}
        }
    }
    RootFactSpanCmp::Absent
}

/// Tightens `best` with a candidate `MaxByteOffset` bound.
const fn tighten_max_end(best: MaxByteOffset, candidate: MaxByteOffset) -> MaxByteOffset {
    match (best, candidate) {
        (MaxByteOffset::Unbounded, other) => other,
        (other, MaxByteOffset::Unbounded) => other,
        (MaxByteOffset::AtMost(prev), MaxByteOffset::AtMost(next)) => {
            if next.0 < prev.0 {
                MaxByteOffset::AtMost(next)
            } else {
                MaxByteOffset::AtMost(prev)
            }
        }
    }
}

/// Extracts the tightest compile-time upper bound on the root slot's `.end` byte offset.
pub(super) fn extract_max_end(root: &CompiledShape, conds: &[CompiledCondition]) -> MaxByteOffset {
    if !matches!(root.capture_pattern, CapturePattern::Whole) {
        return MaxByteOffset::Unbounded;
    }
    let slot = match root.capture {
        CaptureMode::Project => Count(0),
        CaptureMode::Operand(slot_idx) | CaptureMode::KeyOnly(slot_idx) => slot_idx,
        CaptureMode::Local => return MaxByteOffset::Unbounded,
    };
    let mut best = MaxByteOffset::Unbounded;
    for cond in conds {
        let candidate = match (
            &cond.condition.left,
            cond.condition.comparison,
            &cond.condition.right,
        ) {
            (
                MatchValue::Read(read_slot, MatchProperty::End),
                Comparison::AtMost | Comparison::Equal,
                MatchValue::Number(num),
            )
            | (
                MatchValue::Number(num),
                Comparison::AtLeast | Comparison::Equal,
                MatchValue::Read(read_slot, MatchProperty::End),
            ) if *read_slot == slot => {
                if let Ok(bound) = u32::try_from(i64::from(*num)) {
                    MaxByteOffset::AtMost(Offset(bound))
                } else {
                    MaxByteOffset::Unbounded
                }
            }
            (
                MatchValue::Read(read_slot, MatchProperty::End),
                Comparison::Less,
                MatchValue::Number(num),
            )
            | (
                MatchValue::Number(num),
                Comparison::Greater,
                MatchValue::Read(read_slot, MatchProperty::End),
            ) if *read_slot == slot => {
                if let Some(sub) = i64::from(*num).checked_sub(1)
                    && let Ok(bound) = u32::try_from(sub)
                {
                    MaxByteOffset::AtMost(Offset(bound))
                } else {
                    MaxByteOffset::Unbounded
                }
            }
            _ => MaxByteOffset::Unbounded,
        };
        best = tighten_max_end(best, candidate);
    }
    best
}

/// Builds the inverted grammar reachability index once per compiled pack.
fn build_grammar_reach_index(grammar: &[GrammarClosure]) -> GrammarReachIndex {
    let mut index = GrammarReachIndex {
        defined_roots: DESCEND_BITS_EMPTY,
        can_reach: FxHashMap::with_hasher(FxBuildHasher),
        has_grammar: if grammar.is_empty() {
            Flag::Lowered
        } else {
            Flag::Raised
        },
    };
    let mut closure_idx = 0_usize;
    let mut desc_idx = 0_usize;
    let mut active_word_idx = 0_usize;
    let mut active_bit = 0_u64;
    while let Some(closure) = grammar.get(closure_idx) {
        if desc_idx == 0 {
            let root_code = usize::from(closure.root);
            let word_idx = root_code >> u32::from(WORD_SHIFT);
            let bit = 1_u64 << (root_code & usize::from(WORD_MASK));
            if root_code >= KIND_MASK_BITS {
                closure_idx += 1;
                continue;
            }
            let Some(word) = index.defined_roots.0.get_mut(word_idx) else {
                closure_idx += 1;
                continue;
            };
            if (*word & bit) != 0 {
                closure_idx += 1;
                continue;
            }
            *word |= bit;
            active_word_idx = word_idx;
            active_bit = bit;
        }
        if let Some(&desc) = closure.descendants.get(desc_idx) {
            let entry = index
                .can_reach
                .entry(KindBits(desc))
                .or_insert(DESCEND_BITS_EMPTY);
            if let Some(target_word) = entry.0.get_mut(active_word_idx) {
                *target_word |= active_bit;
            }
            desc_idx += 1;
        } else {
            closure_idx += 1;
            desc_idx = 0;
        }
    }
    index
}

/// Computes the union of grammar root reachability bitsets across `target_kinds`.
fn union_reach_bits(index: &GrammarReachIndex, target_kinds: &[KindBits]) -> DescendBits {
    let mut reach = [0_u64; 16];
    for &kind in target_kinds {
        if let Some(roots) = index.can_reach.get(&kind) {
            let words = &roots.0;
            reach[0] |= words[0];
            reach[1] |= words[1];
            reach[2] |= words[2];
            reach[3] |= words[3];
            reach[4] |= words[4];
            reach[5] |= words[5];
            reach[6] |= words[6];
            reach[7] |= words[7];
            reach[8] |= words[8];
            reach[9] |= words[9];
            reach[10] |= words[10];
            reach[11] |= words[11];
            reach[12] |= words[12];
            reach[13] |= words[13];
            reach[14] |= words[14];
            reach[15] |= words[15];
        }
    }
    DescendBits(reach)
}

/// Computes the `skip_descend_mask` for a descendant edge targeting `target_kinds`.
fn compute_skip_mask(index: &GrammarReachIndex, target_kinds: &[KindBits]) -> KindMask {
    let reach = union_reach_bits(index, target_kinds).0;
    let def = &index.defined_roots.0;
    let skip = [
        def[0] & !reach[0],
        def[1] & !reach[1],
        def[2] & !reach[2],
        def[3] & !reach[3],
        def[4] & !reach[4],
        def[5] & !reach[5],
        def[6] & !reach[6],
        def[7] & !reach[7],
        def[8] & !reach[8],
        def[9] & !reach[9],
        def[10] & !reach[10],
        def[11] & !reach[11],
        def[12] & !reach[12],
        def[13] & !reach[13],
        def[14] & !reach[14],
        def[15] & !reach[15],
    ];
    let mut mask = KindMask::EMPTY;
    for raw in 0_u16..1024_u16 {
        if let Some(&word) = skip.get(usize::from(raw >> 6_u16))
            && (word & (1_u64 << (raw & 63_u16))) != 0
        {
            mask.extend([KindBits(raw)]);
        }
    }
    mask
}

/// Computes the `DescendBits` mask for a clause targeting `target_kinds`.
fn compute_clause_descend_bits(
    index: &GrammarReachIndex,
    target_kinds: &[KindBits],
) -> DescendBits {
    let reach = union_reach_bits(index, target_kinds).0;
    let def = &index.defined_roots.0;
    DescendBits([
        (!def[0]) | reach[0],
        (!def[1]) | reach[1],
        (!def[2]) | reach[2],
        (!def[3]) | reach[3],
        (!def[4]) | reach[4],
        (!def[5]) | reach[5],
        (!def[6]) | reach[6],
        (!def[7]) | reach[7],
        (!def[8]) | reach[8],
        (!def[9]) | reach[9],
        (!def[10]) | reach[10],
        (!def[11]) | reach[11],
        (!def[12]) | reach[12],
        (!def[13]) | reach[13],
        (!def[14]) | reach[14],
        (!def[15]) | reach[15],
    ])
}

/// Computes the `DescendBits` mask for a clause targeting every kind raised in `mask`.
fn compute_clause_descend_bits_from_mask(
    index: &GrammarReachIndex,
    mask: &KindMask,
) -> DescendBits {
    let mut reach = DESCEND_BITS_EMPTY;
    for raw in 0_u16..1024_u16 {
        let kind = KindBits(raw);
        if mask[kind] == Flag::Raised
            && let Some(roots) = index.can_reach.get(&kind)
        {
            reach = or_descend_bits(reach, *roots);
        }
    }
    let reach = reach.0;
    let def = &index.defined_roots.0;
    DescendBits([
        (!def[0]) | reach[0],
        (!def[1]) | reach[1],
        (!def[2]) | reach[2],
        (!def[3]) | reach[3],
        (!def[4]) | reach[4],
        (!def[5]) | reach[5],
        (!def[6]) | reach[6],
        (!def[7]) | reach[7],
        (!def[8]) | reach[8],
        (!def[9]) | reach[9],
        (!def[10]) | reach[10],
        (!def[11]) | reach[11],
        (!def[12]) | reach[12],
        (!def[13]) | reach[13],
        (!def[14]) | reach[14],
        (!def[15]) | reach[15],
    ])
}

/// Bitwise-OR `rhs` into `lhs` word-by-word.
fn or_descend_bits(lhs: DescendBits, rhs: DescendBits) -> DescendBits {
    let mut out = lhs.0;
    for (dst, &src) in out.iter_mut().zip(&rhs.0) {
        *dst |= src;
    }
    DescendBits(out)
}

/// Computes grammar-based descent bitsets and descendant skip masks for every draft clause.
pub(super) fn build_descent(
    grammar: &[GrammarClosure],
    max_k: Count,
    binding_roots: BindingRootSlice<'_>,
    drafts: &mut [DraftClause],
) {
    let index = build_grammar_reach_index(grammar);
    let mut stack: Vec<&mut [CompiledEdge]> =
        Vec::with_capacity(drafts.len().min(MAX_EDGE_STACK_CAP));
    for (idx, draft) in drafts.iter_mut().enumerate() {
        let is_binding = binding_roots.0.get(idx).copied() == Some(Flag::Raised);
        let spatial_kinds: &[KindBits] = match &draft.clause.line_spatial {
            LineSpatialFilter::Outside(ks) | LineSpatialFilter::Inside(ks) => ks.as_slice(),
            LineSpatialFilter::Any => &[],
        };
        if is_binding
            || draft.root.element == MatchElement::File
            || (draft.root.element == MatchElement::Line && spatial_kinds.is_empty())
        {
            draft.clause.descend_bits = DESCEND_BITS_EMPTY;
            draft.clause.descend_unknown = Flag::Lowered;
        } else if draft.root.element == MatchElement::Token {
            match &draft.clause.token_root {
                TokenRootPresence::Token(meta) if meta.flat_scope == Flag::Lowered => {
                    if meta.has_owner_kinds == Flag::Raised && index.has_grammar == Flag::Raised {
                        draft.clause.descend_bits =
                            compute_clause_descend_bits_from_mask(&index, &meta.owner_kinds);
                        draft.clause.descend_unknown = if max_k.0 > KIND_MASK_BITS {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        };
                    } else {
                        draft.clause.descend_bits = DescendBits([u64::MAX; 16]);
                        draft.clause.descend_unknown = Flag::Raised;
                    }
                }
                TokenRootPresence::Token(_) | TokenRootPresence::NodeOnly => {
                    draft.clause.descend_bits = DESCEND_BITS_EMPTY;
                    draft.clause.descend_unknown = Flag::Lowered;
                }
            }
        } else {
            let target_kinds: &[KindBits] = if draft.root.element == MatchElement::Line {
                spatial_kinds
            } else {
                &draft.root.kinds
            };
            let wild = target_kinds.is_empty()
                || !matches!(
                    draft.root.element,
                    MatchElement::Node | MatchElement::Element | MatchElement::Line
                )
                || index.has_grammar == Flag::Lowered;
            draft.clause.descend_bits = if wild {
                DescendBits([u64::MAX; 16])
            } else {
                compute_clause_descend_bits(&index, target_kinds)
            };
            draft.clause.descend_unknown = if wild || max_k.0 > KIND_MASK_BITS {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            if draft.root.element == MatchElement::Element
                && let TokenRootPresence::Token(meta) = &draft.clause.token_root
                && meta.flat_scope == Flag::Lowered
            {
                if meta.has_owner_kinds == Flag::Raised && index.has_grammar == Flag::Raised {
                    let tok_desc = compute_clause_descend_bits_from_mask(&index, &meta.owner_kinds);
                    draft.clause.descend_bits =
                        or_descend_bits(draft.clause.descend_bits, tok_desc);
                } else {
                    draft.clause.descend_bits = DescendBits([u64::MAX; 16]);
                    draft.clause.descend_unknown = Flag::Raised;
                }
            }
        }
        if index.has_grammar == Flag::Raised && !draft.root.edges.is_empty() {
            stack.push(&mut draft.root.edges);
        }
    }
    while let Some(edges) = stack.pop() {
        let Some((edge, rest)) = edges.split_first_mut() else {
            continue;
        };
        if !rest.is_empty() {
            stack.push(rest);
        }
        if edge.navigation == Navigation::Descendant
            && edge.target.element == MatchElement::Node
            && !edge.target.kinds.is_empty()
        {
            let mask = compute_skip_mask(&index, &edge.target.kinds);
            edge.skip_descend_mask = if mask == KindMask::EMPTY {
                SkipDescendMask::Empty
            } else {
                SkipDescendMask::Mask(Box::new(mask))
            };
        }
        if !edge.target.edges.is_empty() {
            stack.push(&mut edge.target.edges);
        }
    }
}

/// Returns whether a root shape's local constraints require a non-empty matched span.
pub(super) fn root_is_nonempty(root: &CompiledShape) -> Flag {
    let mut set_idx = 0_usize;
    let mut item_idx = 0_usize;
    while let Some(set) = root.source_one_of.get(set_idx) {
        if set.is_empty() {
            set_idx += 1;
            item_idx = 0;
            continue;
        }
        match set.get(item_idx) {
            Some(word) if word.is_empty() => {
                set_idx += 1;
                item_idx = 0;
            }
            Some(_) => item_idx += 1,
            None => return Flag::Raised,
        }
    }
    let mut group_idx = 0_usize;
    let mut alt_idx = 0_usize;
    while let Some(RequiredNeedle::AnyOf(alts)) = root.required_needles.get(group_idx) {
        if alts.is_empty() {
            group_idx += 1;
            alt_idx = 0;
            continue;
        }
        match alts.get(alt_idx) {
            Some(alt) if alt.as_ref().is_empty() => {
                group_idx += 1;
                alt_idx = 0;
            }
            Some(_) => alt_idx += 1,
            None => return Flag::Raised,
        }
    }
    let mut re_idx = 0_usize;
    let mut exact_idx = 0_usize;
    while let Some(re) = root.matches.get(re_idx) {
        match re {
            CompiledRegex::StartsWith(prefix) | CompiledRegex::EndsWith(prefix) => {
                if !prefix.is_empty() {
                    return Flag::Raised;
                }
                re_idx += 1;
            }
            CompiledRegex::ExactOneOf(set) => {
                if set.is_empty() {
                    re_idx += 1;
                    exact_idx = 0;
                } else {
                    match set.get(exact_idx) {
                        Some(word) if word.is_empty() => {
                            re_idx += 1;
                            exact_idx = 0;
                        }
                        Some(_) => exact_idx += 1,
                        None => return Flag::Raised,
                    }
                }
            }
            CompiledRegex::SingleByteClass(_) | CompiledRegex::AnyAsciiOrWords(_) => {
                return Flag::Raised;
            }
            CompiledRegex::PrefixAsciiClass(data) => {
                if !data.prefix.is_empty() || data.min_rep > 0 {
                    return Flag::Raised;
                }
                re_idx += 1;
            }
            CompiledRegex::StartsWithOneOf(data) => {
                if data.min_len > 0 {
                    return Flag::Raised;
                }
                re_idx += 1;
            }
            CompiledRegex::Full(data) => {
                if data.min_len > 0 {
                    return Flag::Raised;
                }
                re_idx += 1;
            }
        }
    }
    Flag::Lowered
}

/// Reports whether `target` can only match syntax nodes (never raw tokens).
#[inline]
fn is_node_only_target(target: &CompiledShape, node_kinds: KindMask) -> Flag {
    if target.element == MatchElement::Node {
        return Flag::Raised;
    }
    if target.element != MatchElement::Element || target.kinds.is_empty() {
        return Flag::Lowered;
    }
    for &kind in &target.kinds {
        if node_kinds[kind] == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Lifts required substring needles into `root` and derives root token and first-byte flags.
pub(super) fn derive_needles_and_flags(
    root: &mut CompiledShape,
    node_kinds: KindMask,
    capabilities: ProviderCapabilities,
) -> NeedlesAndMask {
    gates_needles::lift_root_needles(root, capabilities);
    let mut toks = Flag::Lowered;
    for edge in &root.edges {
        if matches!(edge.navigation, Navigation::Child | Navigation::Field(_))
            && is_node_only_target(&edge.target, node_kinds) == Flag::Lowered
        {
            toks = Flag::Raised;
        }
    }
    NeedlesAndMask {
        root_needs_tokens: toks,
        first_byte: shape_first_byte(root),
    }
}
