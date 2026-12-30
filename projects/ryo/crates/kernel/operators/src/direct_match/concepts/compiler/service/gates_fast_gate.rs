//! Compact per-clause pre-matcher fast gate derivation (`ClauseFastGate`).

use super::classify;
use crate::direct_match::concepts::compiler::types::DraftClause;
use crate::direct_match::concepts::compiler_screening::types::{
    ByteMask256, ByteVec, NeedleBytes, NeedlePairChoice, NeedlePairRank, NeedlePairWork,
    SingleCoverOutcome, SourceGroups, TwiceForceAction, TwiceTask,
};
use crate::direct_match::concepts::compiler_shape::types::{
    CompilerByte, CompilerBytes, CostBucket, KindCodeKey, WordSlice,
};
use crate::direct_match::concepts::program_ir::constants::{
    FG_HAS_FIRST_BYTE, FG_HAS_MAX_END, FG_HAS_NEEDLES, FG_HAS_SCOPED_GUARDS, FG_NEEDLE_TWICE,
    FG_NEEDS_NEXT, FG_NEEDS_PREV,
};
use crate::direct_match::concepts::program_ir::schema::{CompiledShape, MaxByteOffset};
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, ClauseFastGate, CompiledNeedle, CompiledRegex, RequiredNeedle,
};
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, MatchElement, MatchProperty, MatchValue, Navigation,
};

/// Retained scratch capacity cap for reusable needle-pair picker buffers.
const MAX_PICKER_CAP: usize = 64;

/// Picks the rarest nonzero byte from `bytes`, or zero if none exists.
fn pick_rarest_byte(bytes: CompilerBytes<'_>) -> CompilerByte {
    bytes
        .0
        .iter()
        .copied()
        .filter(|&byte| byte != 0)
        .max_by_key(|&byte| classify::byte_rarity(CompilerByte(byte)))
        .map_or(CompilerByte(0), CompilerByte)
}

/// Builds a 256-bit byte membership mask for `bytes`.
fn slice_byte_mask(bytes: CompilerBytes<'_>) -> ByteMask256 {
    let mut mask = [0_u64; 4];
    for &byte in bytes.0 {
        if let Some(word) = mask.get_mut(usize::from(byte >> 6_u8)) {
            *word |= 1_u64 << (byte & 63_u8);
        }
    }
    ByteMask256(mask)
}

/// Checks for a single covering byte across `alts` and populates `work.alt_masks`.
fn try_pick_single(mut work: NeedlePairWork, alts: &[CompiledNeedle]) -> NeedlePairWork {
    if let [only] = alts {
        let rarest = pick_rarest_byte(CompilerBytes(only.as_ref()));
        work.outcome = SingleCoverOutcome::Decided(if rarest.0 != 0 {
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
        });
        return work;
    }
    let Some((first, rest)) = alts.split_first() else {
        work.outcome = SingleCoverOutcome::Decided(NeedlePairChoice::Absent);
        return work;
    };
    if rest.is_empty() {
        work.outcome = SingleCoverOutcome::Decided(NeedlePairChoice::Absent);
        return work;
    }
    work.alt_masks.clear();
    work.alt_masks.shrink_to(MAX_PICKER_CAP);
    let mut common_mask = [u64::MAX; 4];
    for alt in alts {
        let raw = alt.as_ref();
        if raw.is_empty() {
            work.outcome = SingleCoverOutcome::Decided(NeedlePairChoice::Absent);
            return work;
        }
        let mask = slice_byte_mask(CompilerBytes(raw));
        common_mask[0] &= mask.0[0];
        common_mask[1] &= mask.0[1];
        common_mask[2] &= mask.0[2];
        common_mask[3] &= mask.0[3];
        work.alt_masks.push(mask);
    }
    let common = first
        .as_ref()
        .iter()
        .copied()
        .filter(|&byte| {
            byte != 0
                && common_mask
                    .get(usize::from(byte >> 6_u8))
                    .is_some_and(|&word| (word & (1_u64 << (byte & 63_u8))) != 0)
        })
        .max_by_key(|&byte| classify::byte_rarity(CompilerByte(byte)));
    if let Some(byte) = common {
        work.outcome = SingleCoverOutcome::Decided(NeedlePairChoice::Pair {
            bytes: NeedleBytes {
                first: CompilerByte(byte),
                second: CompilerByte(0),
            },
            rank: NeedlePairRank {
                kind: CostBucket(2),
                score: KindCodeKey(u16::from(classify::byte_rarity(CompilerByte(byte)).0)),
            },
        });
        return work;
    }
    work.outcome = SingleCoverOutcome::NeedsPair;
    work
}

/// Intersects the byte masks of all alternatives not already covered by `covered_byte`.
fn intersect_uncovered_masks(alt_masks: &[ByteMask256], covered_byte: CompilerByte) -> ByteMask256 {
    let word_idx = usize::from(covered_byte.0 >> 6_u8);
    let bit = 1_u64 << (covered_byte.0 & 63_u8);
    let mut rem_common = [u64::MAX; 4];
    for &alt_mask in alt_masks {
        if alt_mask
            .0
            .get(word_idx)
            .is_some_and(|&word| (word & bit) == 0)
        {
            rem_common[0] &= alt_mask.0[0];
            rem_common[1] &= alt_mask.0[1];
            rem_common[2] &= alt_mask.0[2];
            rem_common[3] &= alt_mask.0[3];
        }
    }
    ByteMask256(rem_common)
}

/// Picks the candidate in `rest_cands` present in `rem_common` with highest rarity.
fn pick_best_second_cand(rest_cands: CompilerBytes<'_>, rem_common: ByteMask256) -> CompilerByte {
    let mut best_byte = 0_u8;
    let mut best_rar = 0_u8;
    for &second_byte in rest_cands.0 {
        if rem_common
            .0
            .get(usize::from(second_byte >> 6_u8))
            .is_some_and(|&word| (word & (1_u64 << (second_byte & 63_u8))) != 0)
        {
            let rar = classify::byte_rarity(CompilerByte(second_byte)).0;
            if rar > best_rar {
                best_rar = rar;
                best_byte = second_byte;
            }
        }
    }
    CompilerByte(best_byte)
}

/// Searches for the highest-rarity 2-byte cover across `alts` using populated `work.alt_masks`.
fn pick_pair_cover(mut work: NeedlePairWork, alts: &[CompiledNeedle]) -> NeedlePairWork {
    work.cands.0.clear();
    work.cands.0.shrink_to(MAX_PICKER_CAP);
    let mut seen = [0_u64; 4];
    if let Some(shortest) = alts.iter().min_by_key(|alt| alt.as_ref().len()) {
        for &byte in shortest.as_ref() {
            if byte != 0
                && let Some(word) = seen.get_mut(usize::from(byte >> 6_u8))
                && (*word & (1_u64 << (byte & 63_u8))) == 0
            {
                *word |= 1_u64 << (byte & 63_u8);
                work.cands.0.push(byte);
            }
        }
    }
    for alt in alts {
        let rarest = pick_rarest_byte(CompilerBytes(alt.as_ref())).0;
        if rarest != 0
            && let Some(word) = seen.get_mut(usize::from(rarest >> 6_u8))
            && (*word & (1_u64 << (rarest & 63_u8))) == 0
        {
            *word |= 1_u64 << (rarest & 63_u8);
            work.cands.0.push(rarest);
        }
        if let Some(&lead) = alt.as_ref().first()
            && lead != 0
            && let Some(word) = seen.get_mut(usize::from(lead >> 6_u8))
            && (*word & (1_u64 << (lead & 63_u8))) == 0
        {
            *word |= 1_u64 << (lead & 63_u8);
            work.cands.0.push(lead);
        }
    }
    let mut cover = NeedleBytes {
        first: CompilerByte(0),
        second: CompilerByte(0),
    };
    let mut best_sc = 0_u16;
    for (idx, &first_byte) in work.cands.0.iter().enumerate() {
        let rem_common = intersect_uncovered_masks(&work.alt_masks, CompilerByte(first_byte));
        let rest_cands = match work.cands.0.get(idx + 1..) {
            Some(slice) => slice,
            None => &[],
        };
        let second = pick_best_second_cand(CompilerBytes(rest_cands), rem_common);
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
    work.outcome = SingleCoverOutcome::Decided(if cover.first.0 != 0 {
        NeedlePairChoice::Pair {
            bytes: cover,
            rank: NeedlePairRank {
                kind: CostBucket(1),
                score: KindCodeKey(best_sc),
            },
        }
    } else {
        NeedlePairChoice::Absent
    });
    work
}

/// Returns [`Flag::Raised`] if `set` is non-empty and every literal in `set` contains `byte`.
fn word_set_forces_byte(set: WordSlice<'_>, byte: CompilerByte) -> Flag {
    if set.0.is_empty() {
        return Flag::Lowered;
    }
    for word in set.0 {
        if memchr::memchr(byte.0, word.as_ref()).is_none() {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Iteratively checks whether matching `root` forces at least two distinct occurrences of `byte`.
fn requires_byte_twice(root: &CompiledShape, byte: CompilerByte) -> Flag {
    let mut stack: Vec<TwiceTask<'_>> = Vec::with_capacity(16);
    if !root.edges.is_empty() {
        stack.push(TwiceTask::Descend(&root.edges));
        if root.element == MatchElement::Token && !root.source_one_of.is_empty() {
            stack.push(TwiceTask::CheckForceSets {
                sets: SourceGroups(&root.source_one_of),
                action: TwiceForceAction::InspectSiblings(&root.edges),
            });
        }
    }
    while let Some(task) = stack.pop() {
        match task {
            TwiceTask::CheckForceSets { sets, action } => {
                let Some((set, rest)) = sets.0.split_first() else {
                    continue;
                };
                if word_set_forces_byte(WordSlice(set), byte) == Flag::Raised {
                    match action {
                        TwiceForceAction::ConfirmTwice => return Flag::Raised,
                        TwiceForceAction::InspectSiblings(edges) => {
                            stack.push(TwiceTask::CheckSiblings(edges));
                        }
                    }
                } else if !rest.is_empty() {
                    stack.push(TwiceTask::CheckForceSets {
                        sets: SourceGroups(rest),
                        action,
                    });
                } else {
                    // Exhausted all sets on this shape without forcing `byte`.
                }
            }
            TwiceTask::CheckSiblings(edges) => {
                let Some((edge, rest)) = edges.split_first() else {
                    continue;
                };
                if !rest.is_empty() {
                    stack.push(TwiceTask::CheckSiblings(rest));
                }
                if classify::pos_seal(edge.seal) == Flag::Raised
                    && matches!(
                        edge.navigation,
                        Navigation::Prior
                            | Navigation::Prev
                            | Navigation::After
                            | Navigation::Before
                            | Navigation::Next
                    )
                    && edge.target.element == MatchElement::Token
                    && !edge.target.source_one_of.is_empty()
                {
                    stack.push(TwiceTask::CheckForceSets {
                        sets: SourceGroups(&edge.target.source_one_of),
                        action: TwiceForceAction::ConfirmTwice,
                    });
                }
            }
            TwiceTask::Descend(edges) => {
                let Some((edge, rest)) = edges.split_first() else {
                    continue;
                };
                if !rest.is_empty() {
                    stack.push(TwiceTask::Descend(rest));
                }
                if classify::pos_seal(edge.seal) == Flag::Raised
                    && matches!(
                        edge.navigation,
                        Navigation::Child | Navigation::Field(_) | Navigation::Descendant
                    )
                    && !edge.target.edges.is_empty()
                {
                    stack.push(TwiceTask::Descend(&edge.target.edges));
                    if edge.target.element == MatchElement::Token
                        && !edge.target.source_one_of.is_empty()
                    {
                        stack.push(TwiceTask::CheckForceSets {
                            sets: SourceGroups(&edge.target.source_one_of),
                            action: TwiceForceAction::InspectSiblings(&edge.target.edges),
                        });
                    }
                }
            }
        }
    }
    Flag::Lowered
}

/// Returns the minimum byte length across `words`, or `0` if empty.
fn min_word_slice_len(words: WordSlice<'_>) -> Count {
    let mut best = usize::MAX;
    for word in words.0 {
        best = best.min(word.len());
    }
    Count(if best == usize::MAX { 0 } else { best })
}

/// Returns the minimum byte length across `alts`, or `0` if empty.
fn min_needle_slice_len(alts: &[CompiledNeedle]) -> Count {
    let mut best = usize::MAX;
    for alt in alts {
        best = best.min(alt.as_ref().len());
    }
    Count(if best == usize::MAX { 0 } else { best })
}

/// Computes the minimum required UTF-8 byte length of a root match from all positive predicates.
fn compute_root_min_len(draft: &DraftClause) -> Count {
    let root = &draft.root;
    let mut min_len = 0_usize;
    for set in &root.source_one_of {
        min_len = min_len.max(min_word_slice_len(WordSlice(set)).0);
    }
    for RequiredNeedle::AnyOf(alts) in &root.required_needles {
        min_len = min_len.max(min_needle_slice_len(alts).0);
    }
    if let CapturePattern::Group(re) = &root.capture_pattern
        && let Ok(hir) = regex_syntax::parse(re.0.as_str())
        && let Some(len) = hir.properties().minimum_len()
    {
        min_len = min_len.max(len);
    }
    for re in &root.matches {
        min_len = min_len.max(match re {
            CompiledRegex::StartsWith(prefix) => prefix.len(),
            CompiledRegex::EndsWith(suffix) => suffix.len(),
            CompiledRegex::ExactOneOf(set) => min_word_slice_len(WordSlice(set)).0,
            CompiledRegex::SingleByteClass(_) => 1,
            CompiledRegex::PrefixAsciiClass(data) => data.prefix.len() + usize::from(data.min_rep),
            CompiledRegex::AnyAsciiOrWords(data) => {
                if data.mask == [0, 0] {
                    min_word_slice_len(WordSlice(&data.words)).0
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
            CaptureMode::Local => return Count(min_len),
        };
        let is_root_text = |inner: &MatchValue| {
            matches!(
                inner,
                MatchValue::Read(read_slot, MatchProperty::Text) if *read_slot == slot
            )
        };
        for cond in &draft.clause.conditions {
            let bound = match (
                &cond.condition.left,
                cond.condition.comparison,
                &cond.condition.right,
            ) {
                (MatchValue::CharLen(inner), Comparison::Greater, MatchValue::Number(num))
                | (MatchValue::Number(num), Comparison::Less, MatchValue::CharLen(inner))
                    if is_root_text(inner) =>
                {
                    if let Some(next) = i64::from(*num).checked_add(1)
                        && let Ok(val) = usize::try_from(next)
                    {
                        val
                    } else {
                        0
                    }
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
                ) if is_root_text(inner) => {
                    if let Ok(val) = usize::try_from(i64::from(*num)) {
                        val
                    } else {
                        0
                    }
                }
                _ => 0,
            };
            min_len = min_len.max(bound);
        }
    }
    Count(min_len)
}

/// Builds the common base fields of a `ClauseFastGate` before needle/first-byte gating.
fn compute_fast_gate_base(draft: &DraftClause, min_len: Count) -> ClauseFastGate {
    let root = &draft.root;
    let max_end = match draft.max_end {
        MaxByteOffset::AtMost(offset) => offset.0,
        MaxByteOffset::Unbounded => u32::MAX,
    };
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
    if draft.clause.scoped_guards.req != 0 || draft.clause.scoped_guards.forbid != 0 {
        flags |= FG_HAS_SCOPED_GUARDS;
    }
    let clamped_min = if let Ok(val) = u16::try_from(min_len.0) {
        val
    } else {
        u16::MAX
    };
    ClauseFastGate {
        min_len: clamped_min,
        needle_a: 0,
        needle_b: 0,
        flags,
        max_end,
    }
}

/// Strips needle and first-byte gate fields when the clause is already fully text-indexed by the DAG.
pub(super) fn strip_text_indexed_fields(gate: &mut ClauseFastGate) {
    gate.needle_a = 0;
    gate.needle_b = 0;
    gate.flags &= !(FG_HAS_FIRST_BYTE | FG_HAS_NEEDLES | FG_NEEDLE_TWICE);
}

/// Strips `FG_HAS_SCOPED_GUARDS` when `DagAtom::ScopedGuards` is already proven by `DecisionDag`.
pub(super) fn strip_dag_proven_scoped_guards(gate: &mut ClauseFastGate) {
    gate.flags &= !FG_HAS_SCOPED_GUARDS;
}

/// Derives the compact pre-matcher `ClauseFastGate` for a non-text-indexed draft clause.
pub(super) fn compute_fast_gate_unindexed(draft: &DraftClause) -> ClauseFastGate {
    let root = &draft.root;
    let min_len = compute_root_min_len(draft);
    let mut gate = compute_fast_gate_base(draft, min_len);
    let mut has_needles = Flag::Lowered;
    let mut best_rank = NeedlePairRank {
        kind: CostBucket(0),
        score: KindCodeKey(0),
    };
    let mut work = NeedlePairWork {
        alt_masks: Vec::with_capacity(16),
        cands: ByteVec(Vec::with_capacity(32)),
        outcome: SingleCoverOutcome::Decided(NeedlePairChoice::Absent),
    };
    for RequiredNeedle::AnyOf(alts) in &root.required_needles {
        has_needles = Flag::Raised;
        work = try_pick_single(work, alts);
        if matches!(work.outcome, SingleCoverOutcome::NeedsPair) {
            work = pick_pair_cover(work, alts);
        }
        if let SingleCoverOutcome::Decided(NeedlePairChoice::Pair { bytes, rank }) = work.outcome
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
        && requires_byte_twice(root, CompilerByte(gate.needle_a)) == Flag::Raised
    {
        gate.flags |= FG_NEEDLE_TWICE;
    }
    gate
}
