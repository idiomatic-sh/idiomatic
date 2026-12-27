//! Compact per-clause pre-matcher fast gate derivation (`ClauseFastGate`).

use super::super::types::{
    ByteSliceRef, CompilerByte, CostBucket, DraftClause, KindCodeKey, NeedleBytes,
    NeedlePairChoice, NeedlePairRank,
};
use super::classify;
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, ClauseFastGate, CompiledNeedle, CompiledRegex, RequiredNeedle,
};
use crate::direct_match::schema::internal::{
    CompiledEdge, CompiledShape, FG_HAS_FIRST_BYTE, FG_HAS_MAX_END, FG_HAS_NEEDLES,
    FG_NEEDLE_TWICE, FG_NEEDS_NEXT, FG_NEEDS_PREV, MaxByteOffset,
};
use ryo_language::Flag;
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, MatchElement, MatchProperty, MatchValue, Navigation,
};
use ryo_table::table::types::Count;

/// Sets the bit for `byte` in a 256-bit four-word byte mask.
#[inline]
fn mask_set_byte(mask: &mut [u64; 4], byte: u8) {
    if let Some(word) = mask.get_mut(usize::from(byte >> 6_u8)) {
        *word |= 1_u64 << (byte & 63_u8);
    }
}

/// Tests whether `byte` is present in a 256-bit four-word byte mask.
#[inline]
fn mask_has_byte(mask: [u64; 4], byte: u8) -> Flag {
    if mask
        .get(usize::from(byte >> 6_u8))
        .is_some_and(|&word| (word & (1_u64 << (byte & 63_u8))) != 0)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Builds a 256-bit byte membership mask for `bytes`.
fn slice_byte_mask(bytes: &[u8]) -> [u64; 4] {
    let mut mask = [0_u64; 4];
    for &byte in bytes {
        mask_set_byte(&mut mask, byte);
    }
    mask
}

/// Adds `byte` to `cands` if nonzero and not yet marked in `seen_mask`.
#[inline]
fn add_cand_byte(byte: u8, seen_mask: &mut [u64; 4], cands: &mut Vec<u8>) {
    if byte != 0 && mask_has_byte(*seen_mask, byte) == Flag::Lowered {
        mask_set_byte(seen_mask, byte);
        cands.push(byte);
    }
}

/// Adds every unique nonzero byte from `bytes` into `cands` using `seen_mask`.
fn add_slice_cands(bytes: &[u8], seen_mask: &mut [u64; 4], cands: &mut Vec<u8>) {
    for &byte in bytes {
        add_cand_byte(byte, seen_mask, cands);
    }
}

/// Intersects the byte masks of all alternatives not already covered by `covered_byte`.
fn intersect_uncovered_masks(alt_masks: &[[u64; 4]], covered_byte: u8) -> [u64; 4] {
    let mut rem_common = [u64::MAX; 4];
    for &alt_mask in alt_masks {
        if mask_has_byte(alt_mask, covered_byte) == Flag::Lowered {
            rem_common[0] &= alt_mask[0];
            rem_common[1] &= alt_mask[1];
            rem_common[2] &= alt_mask[2];
            rem_common[3] &= alt_mask[3];
        }
    }
    rem_common
}

/// Picks the first candidate in `rest_cands` present in `rem_common` with highest rarity.
fn pick_best_second_cand(rest_cands: &[u8], rem_common: [u64; 4]) -> CompilerByte {
    let mut best_byte = 0_u8;
    let mut best_rar = 0_u8;
    for &second_byte in rest_cands {
        if mask_has_byte(rem_common, second_byte) == Flag::Raised {
            let rar = classify::byte_rarity(CompilerByte(second_byte)).0;
            if rar > best_rar {
                best_rar = rar;
                best_byte = second_byte;
            }
        }
    }
    CompilerByte(best_byte)
}

/// Picks the rarest nonzero byte from `bytes`, or zero if none exists.
fn pick_rarest_byte(bytes: ByteSliceRef<'_>) -> CompilerByte {
    bytes
        .0
        .iter()
        .copied()
        .filter(|&byte| byte != 0)
        .max_by_key(|&byte| classify::byte_rarity(CompilerByte(byte)))
        .map_or(CompilerByte(0), CompilerByte)
}

/// Finds the single byte or 2-byte covering pair with highest rarity across all alternatives.
fn best_needle_pair(alts: &[CompiledNeedle]) -> NeedlePairChoice {
    if let [only] = alts {
        let rarest = pick_rarest_byte(ByteSliceRef(only.as_ref()));
        return if rarest.0 != 0 {
            NeedlePairChoice::Pair {
                bytes: NeedleBytes {
                    first: rarest,
                    second: CompilerByte(0),
                },
                rank: NeedlePairRank {
                    kind: CostBucket(2),
                    score: KindCodeKey(u16::from(classify::byte_rarity(rarest).0)),
                },
            }
        } else {
            NeedlePairChoice::Absent
        };
    }
    let Some((first, rest)) = alts.split_first() else {
        return NeedlePairChoice::Absent;
    };
    if rest.is_empty() {
        return NeedlePairChoice::Absent;
    }
    let mut alt_masks = Vec::with_capacity(alts.len());
    let mut common_mask = [u64::MAX; 4];
    for alt in alts {
        let raw = alt.as_ref();
        if raw.is_empty() {
            return NeedlePairChoice::Absent;
        }
        let mask = slice_byte_mask(raw);
        common_mask[0] &= mask[0];
        common_mask[1] &= mask[1];
        common_mask[2] &= mask[2];
        common_mask[3] &= mask[3];
        alt_masks.push(mask);
    }
    let common = first
        .as_ref()
        .iter()
        .copied()
        .filter(|&byte| byte != 0 && mask_has_byte(common_mask, byte) == Flag::Raised)
        .max_by_key(|&byte| classify::byte_rarity(CompilerByte(byte)));
    if let Some(byte) = common {
        return NeedlePairChoice::Pair {
            bytes: NeedleBytes {
                first: CompilerByte(byte),
                second: CompilerByte(0),
            },
            rank: NeedlePairRank {
                kind: CostBucket(2),
                score: KindCodeKey(u16::from(classify::byte_rarity(CompilerByte(byte)).0)),
            },
        };
    }
    let mut cands = Vec::new();
    let mut seen_mask = [0_u64; 4];
    if let Some(shortest) = alts.iter().min_by_key(|alt| alt.as_ref().len()) {
        add_slice_cands(shortest.as_ref(), &mut seen_mask, &mut cands);
    }
    for alt in alts {
        let rarest = pick_rarest_byte(ByteSliceRef(alt.as_ref())).0;
        add_cand_byte(rarest, &mut seen_mask, &mut cands);
        if let Some(&lead) = alt.as_ref().first() {
            add_cand_byte(lead, &mut seen_mask, &mut cands);
        }
    }
    let mut cover = NeedleBytes {
        first: CompilerByte(0),
        second: CompilerByte(0),
    };
    let mut best_sc = 0_u16;
    for (idx, &first_byte) in cands.iter().enumerate() {
        let rem_common = intersect_uncovered_masks(&alt_masks, first_byte);
        let second = pick_best_second_cand(cands.get(idx + 1..).unwrap_or(&[]), rem_common);
        if second.0 != 0 {
            let score = u16::from(classify::byte_rarity(CompilerByte(first_byte)).0)
                + u16::from(classify::byte_rarity(second).0);
            if score > best_sc {
                best_sc = score;
                cover = NeedleBytes {
                    first: CompilerByte(first_byte),
                    second,
                };
            }
        }
    }
    if cover.first.0 != 0 {
        NeedlePairChoice::Pair {
            bytes: cover,
            rank: NeedlePairRank {
                kind: CostBucket(1),
                score: KindCodeKey(best_sc),
            },
        }
    } else {
        NeedlePairChoice::Absent
    }
}

/// Returns [`Flag::Raised`] if `set` is non-empty and every literal in `set` contains `byte`.
fn word_set_forces_byte(set: &[Box<[u8]>], byte: u8) -> Flag {
    if set.is_empty() {
        return Flag::Lowered;
    }
    for word in set {
        if memchr::memchr(byte, word.as_ref()).is_none() {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Returns whether every matching source string for `shape` contains `byte`.
fn shape_forces_byte(shape: &CompiledShape, byte: u8) -> Flag {
    for set in &shape.source_one_of {
        if word_set_forces_byte(set, byte) == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Returns whether `shape` directly forces two distinct token occurrences of `byte`.
fn shape_requires_byte_twice_local(shape: &CompiledShape, byte: u8) -> Flag {
    if shape.element == MatchElement::Token
        && shape_forces_byte(shape, byte) == Flag::Raised
        && shape.edges.iter().any(|edge| {
            classify::pos_seal(edge.seal) == Flag::Raised
                && matches!(
                    edge.navigation,
                    Navigation::Prior
                        | Navigation::Prev
                        | Navigation::After
                        | Navigation::Before
                        | Navigation::Next
                )
                && edge.target.element == MatchElement::Token
                && shape_forces_byte(&edge.target, byte) == Flag::Raised
        })
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Iteratively checks whether matching `root` forces at least two distinct occurrences of `byte`.
fn requires_byte_twice(root: &CompiledShape, byte: u8) -> Flag {
    if shape_requires_byte_twice_local(root, byte) == Flag::Raised {
        return Flag::Raised;
    }
    let mut stack: Vec<&[CompiledEdge]> = Vec::new();
    if !root.edges.is_empty() {
        stack.push(&root.edges);
    }
    while let Some(edges) = stack.pop() {
        let Some((edge, rest)) = edges.split_first() else {
            continue;
        };
        if !rest.is_empty() {
            stack.push(rest);
        }
        if classify::pos_seal(edge.seal) == Flag::Raised
            && matches!(
                edge.navigation,
                Navigation::Child | Navigation::Field(_) | Navigation::Descendant
            )
        {
            if shape_requires_byte_twice_local(&edge.target, byte) == Flag::Raised {
                return Flag::Raised;
            }
            if !edge.target.edges.is_empty() {
                stack.push(&edge.target.edges);
            }
        }
    }
    Flag::Lowered
}

/// Extracts a lower bound on root text byte length from a single `CharLen(Read(slot, Text))` condition.
fn char_len_min_bound(cond: &crate::direct_match::schema::CompiledCondition, slot: Count) -> usize {
    let is_root_text = |inner: &MatchValue| {
        matches!(
            inner,
            MatchValue::Read(read_slot, MatchProperty::Text) if *read_slot == slot
        )
    };
    match (
        &cond.condition.left,
        cond.condition.comparison,
        &cond.condition.right,
    ) {
        (MatchValue::CharLen(inner), Comparison::Greater, MatchValue::Number(num))
        | (MatchValue::Number(num), Comparison::Less, MatchValue::CharLen(inner))
            if is_root_text(inner) =>
        {
            i64::from(*num)
                .checked_add(1)
                .and_then(|val| usize::try_from(val).ok())
                .unwrap_or(0)
        }
        (
            MatchValue::CharLen(inner),
            Comparison::AtLeast | Comparison::Equal,
            MatchValue::Number(num),
        )
        | (
            MatchValue::Number(num),
            Comparison::AtMost | Comparison::Equal,
            MatchValue::CharLen(inner),
        ) if is_root_text(inner) => usize::try_from(i64::from(*num)).unwrap_or(0),
        _ => 0,
    }
}

/// Computes the minimum required UTF-8 byte length of a root match from all positive predicates.
fn compute_root_min_len(draft: &DraftClause) -> usize {
    let root = &draft.root;
    let mut min_len = 0_usize;
    for set in &root.source_one_of {
        if let Some(len) = set.iter().map(|bytes| bytes.len()).min() {
            min_len = min_len.max(len);
        }
    }
    for RequiredNeedle::AnyOf(alts) in &root.required_needles {
        if let Some(len) = alts.iter().map(|bytes| bytes.as_ref().len()).min() {
            min_len = min_len.max(len);
        }
    }
    if let CapturePattern::Group(re) = &root.capture_pattern
        && let Ok(hir) = regex_syntax::parse(re.as_str())
        && let Some(len) = hir.properties().minimum_len()
    {
        min_len = min_len.max(len);
    }
    for re in &root.matches {
        min_len = min_len.max(match re {
            CompiledRegex::StartsWith(prefix) => prefix.len(),
            CompiledRegex::EndsWith(suffix) => suffix.len(),
            CompiledRegex::ExactOneOf(set) => set.iter().map(|word| word.len()).min().unwrap_or(0),
            CompiledRegex::SingleByteClass(_) => 1,
            CompiledRegex::PrefixAsciiClass(data) => data.prefix.len() + usize::from(data.min_rep),
            CompiledRegex::AnyAsciiOrWords(data) => {
                if data.mask == [0, 0] {
                    data.words.iter().map(|word| word.len()).min().unwrap_or(0)
                } else {
                    1
                }
            }
            CompiledRegex::StartsWithOneOf(data) => data.min_len,
            CompiledRegex::Full(data) => data.min_len,
        });
    }
    if matches!(root.capture_pattern, CapturePattern::Whole) {
        let slot = match root.capture {
            CaptureMode::Project => Count(0),
            CaptureMode::Operand(operand) | CaptureMode::KeyOnly(operand) => operand,
            CaptureMode::Local => return min_len,
        };
        for cond in &draft.clause.conditions {
            min_len = min_len.max(char_len_min_bound(cond, slot));
        }
    }
    min_len
}

/// Builds the common base fields of a `ClauseFastGate` before needle/first-byte gating.
fn compute_fast_gate_base(draft: &DraftClause) -> ClauseFastGate {
    let root = &draft.root;
    let max_end = match draft.max_end {
        MaxByteOffset::AtMost(offset) => offset.0,
        MaxByteOffset::Unbounded => u32::MAX,
    };
    let min_len = compute_root_min_len(draft);
    let mut flags = 0_u8;
    if max_end != u32::MAX {
        flags |= FG_HAS_MAX_END;
    }
    if root.requires_after == Flag::Raised {
        flags |= FG_NEEDS_PREV;
    }
    if root.requires_before == Flag::Raised {
        flags |= FG_NEEDS_NEXT;
    }
    ClauseFastGate {
        min_len: u16::try_from(min_len).unwrap_or(u16::MAX),
        needle_a: 0,
        needle_b: 0,
        flags,
        max_end,
    }
}

/// Derives the compact pre-matcher `ClauseFastGate` for a fully text-indexed draft clause.
pub(super) fn compute_fast_gate_indexed(draft: &DraftClause) -> ClauseFastGate {
    compute_fast_gate_base(draft)
}

/// Derives the compact pre-matcher `ClauseFastGate` for a non-text-indexed draft clause.
pub(super) fn compute_fast_gate_unindexed(draft: &DraftClause) -> ClauseFastGate {
    let root = &draft.root;
    let mut gate = compute_fast_gate_base(draft);
    let mut has_needles = Flag::Lowered;
    let mut best_rank = NeedlePairRank {
        kind: CostBucket(0),
        score: KindCodeKey(0),
    };
    for RequiredNeedle::AnyOf(alts) in &root.required_needles {
        has_needles = Flag::Raised;
        if let NeedlePairChoice::Pair { bytes, rank } = best_needle_pair(alts)
            && rank > best_rank
        {
            best_rank = rank;
            gate.needle_a = bytes.first.0;
            gate.needle_b = bytes.second.0;
        }
    }
    if draft.clause.first_byte != [u64::MAX; 2] {
        gate.flags |= FG_HAS_FIRST_BYTE;
    }
    if has_needles == Flag::Raised {
        gate.flags |= FG_HAS_NEEDLES;
    }
    if gate.needle_a != 0
        && gate.needle_b == 0
        && requires_byte_twice(root, gate.needle_a) == Flag::Raised
    {
        gate.flags |= FG_NEEDLE_TWICE;
    }
    gate
}
