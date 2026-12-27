//! Grammar descent bitmasks, first-byte masks, max-end bounds, and required root needles.

mod needles;

use super::super::constants::{ASCII_LIMIT, KIND_MASK_BITS, WORD_MASK, WORD_SHIFT};
use super::super::types::{
    DraftClause, FactSpanCmpKey, FirstByteMask, NeedlesAndMask, RootFactSpanCmp,
};
use crate::direct_match::concepts::vm_ir::schema::{CapturePattern, CompiledRegex, RequiredNeedle};
use crate::direct_match::concepts::vm_ir::trie::SpanBound;
use crate::direct_match::schema::internal::{CompiledEdge, CompiledShape, MaxByteOffset};
use crate::direct_match::schema::{CompiledCondition, DescendBits};
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, Flag, GrammarClosure, KindBits, Offset};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, LineSpatialFilter, MatchElement, MatchProperty, MatchValue, Navigation,
};
use ryo_relations::description::types::ProviderCapabilities;

/// Sets the bit corresponding to an ASCII byte in a 128-bit first-byte mask.
fn set_ascii_bit(mask: &mut [u64; 2], byte: u8) {
    if let Some(word) = mask.get_mut(usize::from(byte >> WORD_SHIFT)) {
        *word |= 1_u64 << (byte & WORD_MASK);
    }
}

/// Clears the bit corresponding to an ASCII byte in a 128-bit first-byte mask.
fn clear_ascii_bit(mask: &mut [u64; 2], byte: u8) {
    if let Some(word) = mask.get_mut(usize::from(byte >> WORD_SHIFT)) {
        *word &= !(1_u64 << (byte & WORD_MASK));
    }
}

/// Computes the union mask of first ASCII bytes for a slice of words, intersecting into `fb`.
fn intersect_word_set_first_bytes(fb: &mut [u64; 2], words: &[Box<[u8]>]) {
    let mut mask = [0_u64; 2];
    for word in words {
        match word.first().copied() {
            Some(byte) if byte < ASCII_LIMIT => set_ascii_bit(&mut mask, byte),
            _ => return,
        }
    }
    fb[0] &= mask[0];
    fb[1] &= mask[1];
}

/// Intersects `fb` with a single-byte ASCII constraint when `byte < ASCII_LIMIT`.
fn intersect_single_ascii_byte(fb: &mut [u64; 2], byte: u8) {
    if byte < ASCII_LIMIT {
        let mut mask = [0_u64; 2];
        set_ascii_bit(&mut mask, byte);
        fb[0] &= mask[0];
        fb[1] &= mask[1];
    }
}

/// Intersects `fb` with the first-byte constraints of all positive regexes on `shape`.
fn intersect_regex_first_bytes(fb: &mut [u64; 2], matches: &[CompiledRegex]) {
    for re in matches {
        match re {
            CompiledRegex::StartsWith(prefix) => {
                if let Some(&byte) = prefix.first() {
                    intersect_single_ascii_byte(fb, byte);
                }
            }
            CompiledRegex::SingleByteClass(mask) => {
                fb[0] &= mask[0];
                fb[1] &= mask[1];
            }
            CompiledRegex::PrefixAsciiClass(data) => {
                if let Some(&byte) = data.prefix.first() {
                    intersect_single_ascii_byte(fb, byte);
                } else if data.min_rep > 0 {
                    fb[0] &= data.class[0];
                    fb[1] &= data.class[1];
                } else {
                    // Empty prefix with zero minimum repetition places no first-byte bound.
                }
            }
            CompiledRegex::ExactOneOf(alts) => {
                if !alts.is_empty() {
                    intersect_word_set_first_bytes(fb, alts);
                }
            }
            CompiledRegex::StartsWithOneOf(data) => {
                if data.has_first_byte == Flag::Raised {
                    fb[0] &= data.first_byte[0];
                    fb[1] &= data.first_byte[1];
                }
            }
            CompiledRegex::Full(data) => {
                if data.has_first_byte == Flag::Raised {
                    fb[0] &= data.first_byte[0];
                    fb[1] &= data.first_byte[1];
                }
            }
            CompiledRegex::AnyAsciiOrWords(_) | CompiledRegex::EndsWith(_) => {}
        }
    }
}

/// First-byte allow-mask paired with whether non-ASCII or empty source slices remain possible.
#[derive(Clone, Copy)]
pub(super) struct FirstByteInfo {
    /// 128-bit ASCII first-byte allow mask.
    pub(super) mask: FirstByteMask,
    /// Raised when restriction came only from negative ASCII prefixes (`not starts_with`).
    pub(super) allows_non_ascii_or_empty: Flag,
}

/// Computes the 128-bit ASCII first-byte allow-mask and non-ASCII/empty eligibility of `shape`.
pub(super) fn shape_first_byte_info(shape: &CompiledShape) -> FirstByteInfo {
    let mut fb = [u64::MAX; 2];
    for set in &shape.source_one_of {
        if set.is_empty() {
            return FirstByteInfo {
                mask: FirstByteMask([0, 0]),
                allows_non_ascii_or_empty: Flag::Lowered,
            };
        }
        intersect_word_set_first_bytes(&mut fb, set);
    }
    intersect_regex_first_bytes(&mut fb, &shape.matches);
    let allows_non_ascii_or_empty = if fb == [u64::MAX; 2] {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    for re in &shape.excludes {
        if let CompiledRegex::StartsWith(prefix) = re
            && let [byte] = prefix.as_ref()
            && *byte < ASCII_LIMIT
        {
            clear_ascii_bit(&mut fb, *byte);
        }
    }
    FirstByteInfo {
        mask: FirstByteMask(fb),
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
                    bound: SpanBound::Start,
                });
            }
            (
                MatchValue::Read(ls, MatchProperty::Fact(prop)),
                MatchValue::Read(rs, MatchProperty::End),
            ) if *ls == slot && *rs == slot => {
                return RootFactSpanCmp::Found(FactSpanCmpKey {
                    property: *prop,
                    op,
                    bound: SpanBound::End,
                });
            }
            (
                MatchValue::Read(ls, MatchProperty::Start),
                MatchValue::Read(rs, MatchProperty::Fact(prop)),
            ) if *ls == slot && *rs == slot => {
                return RootFactSpanCmp::Found(FactSpanCmpKey {
                    property: *prop,
                    op: flip_cmp(op),
                    bound: SpanBound::Start,
                });
            }
            (
                MatchValue::Read(ls, MatchProperty::End),
                MatchValue::Read(rs, MatchProperty::Fact(prop)),
            ) if *ls == slot && *rs == slot => {
                return RootFactSpanCmp::Found(FactSpanCmpKey {
                    property: *prop,
                    op: flip_cmp(op),
                    bound: SpanBound::End,
                });
            }
            _ => {}
        }
    }
    RootFactSpanCmp::Absent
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
        let lim = match (
            &cond.condition.left,
            cond.condition.comparison,
            &cond.condition.right,
        ) {
            (
                MatchValue::Read(read_slot, MatchProperty::End),
                Comparison::AtMost | Comparison::Equal,
                MatchValue::Number(num),
            ) if *read_slot == slot => u32::try_from(i64::from(*num)).ok(),
            (
                MatchValue::Read(read_slot, MatchProperty::End),
                Comparison::Less,
                MatchValue::Number(num),
            ) if *read_slot == slot => i64::from(*num)
                .checked_sub(1)
                .and_then(|val| u32::try_from(val).ok()),
            (
                MatchValue::Number(num),
                Comparison::AtLeast | Comparison::Equal,
                MatchValue::Read(read_slot, MatchProperty::End),
            ) if *read_slot == slot => u32::try_from(i64::from(*num)).ok(),
            (
                MatchValue::Number(num),
                Comparison::Greater,
                MatchValue::Read(read_slot, MatchProperty::End),
            ) if *read_slot == slot => i64::from(*num)
                .checked_sub(1)
                .and_then(|val| u32::try_from(val).ok()),
            _ => None,
        };
        if let Some(bound) = lim {
            best = match best {
                MaxByteOffset::Unbounded => MaxByteOffset::AtMost(Offset(bound)),
                MaxByteOffset::AtMost(prev) => MaxByteOffset::AtMost(Offset(prev.0.min(bound))),
            };
        }
    }
    best
}

/// Precomputed inverted grammar reachability index from descendant kind to ancestor root bitsets.
struct GrammarReachIndex {
    /// Bitset of grammar root kinds present in the grammar table (for kinds `< KIND_MASK_BITS`).
    defined_roots: DescendBits,
    /// Map from descendant kind code to the bitset of grammar roots that can reach it.
    can_reach: FxHashMap<u16, DescendBits>,
    /// Whether the input grammar table was empty.
    has_grammar: Flag,
}

/// Sets bit `bit_idx` inside `bits` if it lies within `0..KIND_MASK_BITS`.
#[inline]
fn set_descend_bit(bits: &mut DescendBits, bit_idx: usize) {
    if let Some(word) = bits.0.get_mut(bit_idx >> u32::from(WORD_SHIFT)) {
        *word |= 1_u64 << (bit_idx & usize::from(WORD_MASK));
    }
}

/// Tests whether bit `bit_idx` is set inside `bits`.
#[inline]
fn has_descend_bit(bits: &DescendBits, bit_idx: usize) -> Flag {
    if bits
        .0
        .get(bit_idx >> u32::from(WORD_SHIFT))
        .is_some_and(|&word| (word & (1_u64 << (bit_idx & usize::from(WORD_MASK)))) != 0)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Records `root_code` as able to reach every kind in `descendants`.
fn index_closure_descendants(
    root_code: usize,
    descendants: &[u16],
    can_reach: &mut FxHashMap<u16, DescendBits>,
) {
    for &desc in descendants {
        let entry = can_reach.entry(desc).or_insert_with(DescendBits::empty);
        set_descend_bit(entry, root_code);
    }
}

/// Builds the inverted grammar reachability index once per compiled pack.
fn build_grammar_reach_index(grammar: &[GrammarClosure]) -> GrammarReachIndex {
    let mut defined_roots = DescendBits::empty();
    let mut can_reach: FxHashMap<u16, DescendBits> = FxHashMap::default();
    for closure in grammar {
        let root_code = usize::from(closure.root);
        if root_code < KIND_MASK_BITS && has_descend_bit(&defined_roots, root_code) == Flag::Lowered
        {
            set_descend_bit(&mut defined_roots, root_code);
            index_closure_descendants(root_code, &closure.descendants, &mut can_reach);
        }
    }
    GrammarReachIndex {
        defined_roots,
        can_reach,
        has_grammar: if grammar.is_empty() {
            Flag::Lowered
        } else {
            Flag::Raised
        },
    }
}

/// Bitwise-ORs every word of `src` into `dst`.
fn or_descend_bits(dst: &mut DescendBits, src: &DescendBits) {
    for (dst_word, &src_word) in dst.0.iter_mut().zip(&src.0) {
        *dst_word |= src_word;
    }
}

/// Computes the union of grammar root bitsets capable of reaching any kind in `target_kinds`.
fn union_reachable_roots(
    target_kinds: &[KindBits],
    can_reach: &FxHashMap<u16, DescendBits>,
) -> DescendBits {
    let mut acc = DescendBits::empty();
    for &kind in target_kinds {
        if let Some(roots) = can_reach.get(&u16::from(kind)) {
            or_descend_bits(&mut acc, roots);
        }
    }
    acc
}

/// Converts a `DescendBits` bitset into a `KindMask` in a single flat loop.
fn descend_bits_to_kind_mask(bits: &DescendBits) -> KindMask {
    let mut mask = KindMask::EMPTY;
    let mut word_idx = 0_usize;
    let mut word = bits.0[0];
    loop {
        if word == 0 {
            word_idx += 1;
            let Some(&next_word) = bits.0.get(word_idx) else {
                break;
            };
            word = next_word;
            continue;
        }
        let bit = usize::try_from(word.trailing_zeros()).unwrap_or(0);
        word &= word - 1;
        let raw = (word_idx << usize::from(WORD_SHIFT)) | bit;
        if let Ok(code) = u16::try_from(raw) {
            mask.extend([KindBits(code)]);
        }
    }
    mask
}

/// Computes the `skip_descend_mask` for a descendant edge targeting `target_kinds`.
fn compute_skip_mask(target_kinds: &[KindBits], index: &GrammarReachIndex) -> KindMask {
    let reachable = union_reachable_roots(target_kinds, &index.can_reach);
    let mut skip = DescendBits::empty();
    for (idx, dst) in skip.0.iter_mut().enumerate() {
        if let (Some(&def), Some(&reach)) = (index.defined_roots.0.get(idx), reachable.0.get(idx)) {
            *dst = def & !reach;
        }
    }
    descend_bits_to_kind_mask(&skip)
}

/// Computes the `DescendBits` mask for a clause targeting `target_kinds`.
fn compute_clause_descend_bits(
    target_kinds: &[KindBits],
    index: &GrammarReachIndex,
) -> DescendBits {
    let reachable = union_reachable_roots(target_kinds, &index.can_reach);
    let mut bits = DescendBits::empty();
    for (idx, dst) in bits.0.iter_mut().enumerate() {
        if let (Some(&def), Some(&reach)) = (index.defined_roots.0.get(idx), reachable.0.get(idx)) {
            *dst = (!def) | reach;
        }
    }
    bits
}

/// Iteratively populates per-edge `skip_descend_mask` using the precomputed grammar reach index.
fn fill_skip_masks(root: &mut CompiledShape, index: &GrammarReachIndex) {
    if index.has_grammar == Flag::Lowered {
        return;
    }
    let mut stack: Vec<&mut [CompiledEdge]> = Vec::new();
    if !root.edges.is_empty() {
        stack.push(&mut root.edges);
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
            edge.skip_descend_mask = compute_skip_mask(&edge.target.kinds, index);
        }
        if !edge.target.edges.is_empty() {
            stack.push(&mut edge.target.edges);
        }
    }
}

/// Computes grammar-based descent bitsets and descendant skip masks for every draft clause.
pub(super) fn build_descent(grammar: &[GrammarClosure], max_k: Count, drafts: &mut [DraftClause]) {
    let index = build_grammar_reach_index(grammar);
    for draft in drafts {
        let spatial_kinds: &[KindBits] = match &draft.clause.line_spatial {
            LineSpatialFilter::Outside(ks) | LineSpatialFilter::Inside(ks) => ks.as_slice(),
            LineSpatialFilter::Any => &[],
        };
        if matches!(draft.root.element, MatchElement::Token | MatchElement::File)
            || (draft.root.element == MatchElement::Line && spatial_kinds.is_empty())
        {
            draft.clause.descend_bits = DescendBits::empty();
            draft.clause.descend_unknown = Flag::Lowered;
            fill_skip_masks(&mut draft.root, &index);
            continue;
        }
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
            compute_clause_descend_bits(target_kinds, &index)
        };
        draft.clause.descend_unknown = if wild || max_k.0 > KIND_MASK_BITS {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        fill_skip_masks(&mut draft.root, &index);
    }
}

/// Returns [`Flag::Raised`] if `items` is non-empty and every entry is a non-empty byte slice.
fn all_slices_nonempty<T>(items: &[T]) -> Flag
where
    T: AsRef<[u8]>,
{
    if !items.is_empty() && items.iter().all(|item| !item.as_ref().is_empty()) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Returns whether a root shape's local constraints require a non-empty matched span.
pub(super) fn root_is_nonempty(root: &CompiledShape) -> Flag {
    for set in &root.source_one_of {
        if all_slices_nonempty(set) == Flag::Raised {
            return Flag::Raised;
        }
    }
    for RequiredNeedle::AnyOf(alts) in &root.required_needles {
        if all_slices_nonempty(alts) == Flag::Raised {
            return Flag::Raised;
        }
    }
    for re in &root.matches {
        let nonempty = match re {
            CompiledRegex::StartsWith(prefix) | CompiledRegex::EndsWith(prefix) => {
                !prefix.is_empty()
            }
            CompiledRegex::ExactOneOf(set) => all_slices_nonempty(set) == Flag::Raised,
            CompiledRegex::SingleByteClass(_) | CompiledRegex::AnyAsciiOrWords(_) => true,
            CompiledRegex::PrefixAsciiClass(data) => !data.prefix.is_empty() || data.min_rep > 0,
            CompiledRegex::StartsWithOneOf(data) => data.min_len > 0,
            CompiledRegex::Full(data) => data.min_len > 0,
        };
        if nonempty {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Lifts required substring needles into `root` and derives root token and first-byte flags.
pub(super) fn derive_needles_and_flags(
    root: &mut CompiledShape,
    node_kinds: KindMask,
    capabilities: ProviderCapabilities,
) -> NeedlesAndMask {
    let mut req_needles = Vec::new();
    let mut sink = Vec::new();
    let mut toks = Flag::Lowered;
    needles::collect_shape_needles(root, capabilities, &mut req_needles);
    for edge in &mut root.edges {
        if super::classify::pos_seal(edge.seal) == Flag::Raised
            && matches!(
                edge.navigation,
                Navigation::Child | Navigation::Field(_) | Navigation::Descendant
            )
        {
            needles::lift_needles(&mut edge.target, capabilities, &mut req_needles);
        } else {
            sink.clear();
            needles::lift_needles(&mut edge.target, capabilities, &mut sink);
        }
        if matches!(edge.navigation, Navigation::Child | Navigation::Field(_))
            && super::trie_select::is_node_only_target(&edge.target, node_kinds) == Flag::Lowered
        {
            toks = Flag::Raised;
        }
    }
    root.required_needles = req_needles.into_boxed_slice();
    NeedlesAndMask {
        root_needs_tokens: toks,
        first_byte: shape_first_byte(root),
    }
}
