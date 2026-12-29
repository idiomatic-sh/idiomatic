//! Grammar descent bitmasks, first-byte masks, max-end bounds, and required root needles.

mod needles;

use self::needles::NeedleLifter;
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

/// Retained stack capacity cap for reusable edge-traversal worklists.
const MAX_EDGE_STACK_CAP: usize = 64;

/// Mutable 128-bit ASCII first-byte allow-mask builder.
struct FirstByteBuilder([u64; 2]);

impl FirstByteBuilder {
    /// Intersects `self` with the union of first ASCII bytes across `words`.
    fn intersect_word_set(&mut self, words: &[Box<[u8]>]) {
        let mut mask = [0_u64; 2];
        for word in words {
            match word.first().copied() {
                Some(byte) if byte < ASCII_LIMIT => {
                    if let Some(slot) = mask.get_mut(usize::from(byte >> WORD_SHIFT)) {
                        *slot |= 1_u64 << (byte & WORD_MASK);
                    }
                }
                _ => return,
            }
        }
        self.0[0] &= mask[0];
        self.0[1] &= mask[1];
    }

    /// Intersects `self` with a single-byte ASCII constraint when `byte < ASCII_LIMIT`.
    fn intersect_single_ascii(&mut self, byte: u8) {
        if byte < ASCII_LIMIT {
            let mut mask = [0_u64; 2];
            if let Some(slot) = mask.get_mut(usize::from(byte >> WORD_SHIFT)) {
                *slot |= 1_u64 << (byte & WORD_MASK);
            }
            self.0[0] &= mask[0];
            self.0[1] &= mask[1];
        }
    }

    /// Intersects `self` with the first-byte constraints of all positive regexes on `shape`.
    fn intersect_regexes(&mut self, matches: &[CompiledRegex]) {
        for re in matches {
            match re {
                CompiledRegex::StartsWith(prefix) => {
                    if let Some(&byte) = prefix.first() {
                        self.intersect_single_ascii(byte);
                    }
                }
                CompiledRegex::SingleByteClass(mask) => {
                    self.0[0] &= mask[0];
                    self.0[1] &= mask[1];
                }
                CompiledRegex::PrefixAsciiClass(data) => {
                    if let Some(&byte) = data.prefix.first() {
                        self.intersect_single_ascii(byte);
                    } else if data.min_rep > 0 {
                        self.0[0] &= data.class[0];
                        self.0[1] &= data.class[1];
                    } else {
                        // Empty prefix with zero minimum repetition places no first-byte bound.
                    }
                }
                CompiledRegex::ExactOneOf(alts) => {
                    if !alts.is_empty() {
                        self.intersect_word_set(alts);
                    }
                }
                CompiledRegex::StartsWithOneOf(data) => {
                    if data.has_first_byte == Flag::Raised {
                        self.0[0] &= data.first_byte[0];
                        self.0[1] &= data.first_byte[1];
                    }
                }
                CompiledRegex::Full(data) => {
                    if data.has_first_byte == Flag::Raised {
                        self.0[0] &= data.first_byte[0];
                        self.0[1] &= data.first_byte[1];
                    }
                }
                CompiledRegex::AnyAsciiOrWords(_) | CompiledRegex::EndsWith(_) => {}
            }
        }
    }
}

/// First-byte allow-mask paired with whether non-ASCII or empty source slices remain possible.
#[derive(Clone, Copy, Debug)]
pub(super) struct FirstByteInfo {
    /// 128-bit ASCII first-byte allow mask.
    pub(super) mask: FirstByteMask,
    /// Raised when restriction came only from negative ASCII prefixes (`not starts_with`).
    pub(super) allows_non_ascii_or_empty: Flag,
}

/// Computes the 128-bit ASCII first-byte allow-mask and non-ASCII/empty eligibility of `shape`.
pub(super) fn shape_first_byte_info(shape: &CompiledShape) -> FirstByteInfo {
    let mut fb = FirstByteBuilder([u64::MAX; 2]);
    for set in &shape.source_one_of {
        if set.is_empty() {
            return FirstByteInfo {
                mask: FirstByteMask([0, 0]),
                allows_non_ascii_or_empty: Flag::Lowered,
            };
        }
        fb.intersect_word_set(set);
    }
    fb.intersect_regexes(&shape.matches);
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
        mask: FirstByteMask(fb.0),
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

impl GrammarReachIndex {
    /// Records `root_code` as able to reach every kind in `descendants`.
    fn index_descendants(&mut self, root_code: usize, descendants: &[u16]) {
        let word_idx = root_code >> u32::from(WORD_SHIFT);
        let bit = 1_u64 << (root_code & usize::from(WORD_MASK));
        for &desc in descendants {
            let entry = self
                .can_reach
                .entry(desc)
                .or_insert_with(DescendBits::empty);
            if let Some(word) = entry.0.get_mut(word_idx) {
                *word |= bit;
            }
        }
    }

    /// Builds the inverted grammar reachability index once per compiled pack.
    fn from_grammar(grammar: &[GrammarClosure]) -> Self {
        let mut index = Self {
            defined_roots: DescendBits::empty(),
            can_reach: FxHashMap::default(),
            has_grammar: if grammar.is_empty() {
                Flag::Lowered
            } else {
                Flag::Raised
            },
        };
        for closure in grammar {
            let root_code = usize::from(closure.root);
            let word_idx = root_code >> u32::from(WORD_SHIFT);
            let bit = 1_u64 << (root_code & usize::from(WORD_MASK));
            if root_code < KIND_MASK_BITS
                && let Some(word) = index.defined_roots.0.get_mut(word_idx)
                && (*word & bit) == 0
            {
                *word |= bit;
                index.index_descendants(root_code, &closure.descendants);
            }
        }
        index
    }

    /// Computes the `skip_descend_mask` for a descendant edge targeting `target_kinds`.
    fn compute_skip_mask(&self, target_kinds: &[KindBits]) -> KindMask {
        let mut reach = [0_u64; 16];
        for &kind in target_kinds {
            if let Some(roots) = self.can_reach.get(&u16::from(kind)) {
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
        let def = &self.defined_roots.0;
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
    fn compute_clause_descend_bits(&self, target_kinds: &[KindBits]) -> DescendBits {
        let mut reach = [0_u64; 16];
        for &kind in target_kinds {
            if let Some(roots) = self.can_reach.get(&u16::from(kind)) {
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
        let def = &self.defined_roots.0;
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
}

/// Reusable iterative filler populating per-edge `skip_descend_mask` across all draft shapes.
struct SkipMaskFiller<'idx, 'drafts> {
    /// Precomputed grammar reachability index.
    index: &'idx GrammarReachIndex,
    /// Reusable explicit edge traversal stack.
    stack: Vec<&'drafts mut [CompiledEdge]>,
}

impl<'drafts> SkipMaskFiller<'_, 'drafts> {
    /// Iteratively populates per-edge `skip_descend_mask` for `root`.
    fn fill(&mut self, root: &'drafts mut CompiledShape) {
        if self.index.has_grammar == Flag::Lowered {
            return;
        }
        self.stack.clear();
        self.stack.shrink_to(MAX_EDGE_STACK_CAP);
        if !root.edges.is_empty() {
            self.stack.push(&mut root.edges);
        }
        while let Some(edges) = self.stack.pop() {
            let Some((edge, rest)) = edges.split_first_mut() else {
                continue;
            };
            if !rest.is_empty() {
                self.stack.push(rest);
            }
            if edge.navigation == Navigation::Descendant
                && edge.target.element == MatchElement::Node
                && !edge.target.kinds.is_empty()
            {
                edge.skip_descend_mask = self.index.compute_skip_mask(&edge.target.kinds);
            }
            if !edge.target.edges.is_empty() {
                self.stack.push(&mut edge.target.edges);
            }
        }
    }
}

/// Computes grammar-based descent bitsets and descendant skip masks for every draft clause.
pub(super) fn build_descent(
    grammar: &[GrammarClosure],
    max_k: Count,
    binding_root_flags: &[Flag],
    drafts: &mut [DraftClause],
) {
    let index = GrammarReachIndex::from_grammar(grammar);
    let mut filler = SkipMaskFiller {
        index: &index,
        stack: Vec::with_capacity(16),
    };
    for (idx, draft) in drafts.iter_mut().enumerate() {
        if binding_root_flags.get(idx).copied() == Some(Flag::Raised) {
            draft.clause.descend_bits = DescendBits::empty();
            draft.clause.descend_unknown = Flag::Lowered;
            filler.fill(&mut draft.root);
            continue;
        }
        let spatial_kinds: &[KindBits] = match &draft.clause.line_spatial {
            LineSpatialFilter::Outside(ks) | LineSpatialFilter::Inside(ks) => ks.as_slice(),
            LineSpatialFilter::Any => &[],
        };
        if matches!(draft.root.element, MatchElement::Token | MatchElement::File)
            || (draft.root.element == MatchElement::Line && spatial_kinds.is_empty())
        {
            draft.clause.descend_bits = DescendBits::empty();
            draft.clause.descend_unknown = Flag::Lowered;
            filler.fill(&mut draft.root);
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
            index.compute_clause_descend_bits(target_kinds)
        };
        draft.clause.descend_unknown = if wild || max_k.0 > KIND_MASK_BITS {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        filler.fill(&mut draft.root);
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

/// Lifts required substring needles into `root` and derives root token and first-byte flags.
pub(super) fn derive_needles_and_flags(
    root: &mut CompiledShape,
    node_kinds: KindMask,
    capabilities: ProviderCapabilities,
) -> NeedlesAndMask {
    let mut lifter = NeedleLifter::new(capabilities);
    lifter.lift_root(root);
    let mut toks = Flag::Lowered;
    for edge in &root.edges {
        if matches!(edge.navigation, Navigation::Child | Navigation::Field(_))
            && super::trie_select::is_node_only_target(&edge.target, node_kinds) == Flag::Lowered
        {
            toks = Flag::Raised;
        }
    }
    NeedlesAndMask {
        root_needs_tokens: toks,
        first_byte: shape_first_byte(root),
    }
}
