//! Literal-screen policy ranking, compaction, and length-tiered SIMD Teddy chunking.

use super::{screening, screening_facts, screening_policy};
use crate::direct_match::concepts::compiler_screening::constants::{
    AMPERSAND_BYTES, BACKSLASH_BYTES, CHUNK_SIZE, ESCAPE_CR, ESCAPE_LOWER_U, ESCAPE_LOWER_X,
    ESCAPE_NEWLINE, ESCAPE_UPPER_U, MAX_LITERAL_GROUPS, SHORT_CHUNK_SIZE,
};
use crate::direct_match::concepts::compiler_screening::schema::{
    BestGroupSlot, CompactScreenState, SubStateBase, TierChunkAcc, TierPartition, TopLiteralGroups,
};
use crate::direct_match::concepts::compiler_screening::types::{
    ChunkItem, GroupScore, ScreenRemap,
};
use crate::direct_match::concepts::compiler_shape::types::{
    ByteBox, CompilerByte, CompilerBytes, KindCodeKey, RarityScore,
};
use crate::direct_match::concepts::screen_ir::schema::{
    ByteProfilePredicate, LiteralLane, LiteralScreen, ScreenId,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::CompiledClause;
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::{Count, Flag};
use ryo_relations::description::types::EscapeIntroducers;
use std::cmp::Ordering;

/// Returns [`Flag::Raised`] when `word` is an escape sentinel enabled by `introducers`.
pub(super) fn is_escape_sentinel(word: CompilerBytes<'_>, introducers: EscapeIntroducers) -> Flag {
    match introducers {
        EscapeIntroducers::None => Flag::Lowered,
        EscapeIntroducers::UnicodeEscapeOnly => {
            if word.0 == ESCAPE_LOWER_U {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        EscapeIntroducers::HexUnicodeOrLineJoin => {
            if word.0 == ESCAPE_LOWER_X
                || word.0 == ESCAPE_LOWER_U
                || word.0 == ESCAPE_UPPER_U
                || word.0 == ESCAPE_NEWLINE
                || word.0 == ESCAPE_CR
            {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        EscapeIntroducers::Backslash | EscapeIntroducers::DoubledQuote => {
            if word.0 == BACKSLASH_BYTES {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        EscapeIntroducers::BackslashAndAmpersand => {
            if word.0 == BACKSLASH_BYTES || word.0 == AMPERSAND_BYTES {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
    }
}

/// Scores a literal screen group by minimum length, escape cleanliness, byte rarity, and size.
fn score_literal_group(
    group: &[ScreenId],
    raw_needles: &[ByteBox],
    introducers: EscapeIntroducers,
) -> GroupScore {
    let mut min_len = usize::MAX;
    let mut min_rarity = RarityScore(u8::MAX);
    let mut saw_content = false;
    let mut has_escape = false;
    for id in group {
        let Some(needle) = raw_needles.get(id.0) else {
            continue;
        };
        let raw = needle.0.as_ref();
        if raw == BACKSLASH_BYTES
            || is_escape_sentinel(CompilerBytes(raw), introducers) == Flag::Raised
            || raw.is_empty()
        {
            has_escape = true;
            continue;
        }
        saw_content = true;
        if raw.len() < min_len {
            min_len = raw.len();
        }
        let rar = screening_facts::max_byte_rarity(CompilerBytes(raw));
        if rar < min_rarity {
            min_rarity = rar;
        }
    }
    if !saw_content {
        min_len = 0;
        min_rarity = RarityScore(0);
    }
    let no_escape = usize::from(!has_escape);
    GroupScore {
        min_len: Count(min_len.min(16)),
        bonus: Count(no_escape + usize::from(group.len() == 1)),
        min_rarity,
        inv_count: Count(usize::MAX - group.len()),
    }
}

/// Returns [`Flag::Raised`] if `pat` is at most 4 bytes and consists solely of ASCII lowercase letters.
fn is_short_ascii_lowercase(pat: CompilerBytes<'_>) -> Flag {
    if pat.0.len() > 4 {
        return Flag::Lowered;
    }
    for &byte in pat.0 {
        if !byte.is_ascii_lowercase() {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Returns [`Flag::Raised`] if every needle in `group` is selective enough for an unscreened pack.
pub(super) fn is_group_allowed_unscreened(
    group: &[ScreenId],
    raw_needles: &[ByteBox],
    introducers: EscapeIntroducers,
) -> Flag {
    for id in group {
        let Some(raw) = raw_needles.get(id.0) else {
            return Flag::Lowered;
        };
        let word = raw.0.as_ref();
        let ok = word.is_empty()
            || word == BACKSLASH_BYTES
            || is_escape_sentinel(CompilerBytes(word), introducers) == Flag::Raised
            || matches!(word, [byte] if screening_policy::is_rare_decoded_byte(CompilerByte(*byte)) == Flag::Raised)
            || screening_policy::is_high_value_screen_word(CompilerBytes(word)) == Flag::Raised;
        if !ok {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Returns [`Flag::Raised`] if every needle in `group` is a sound hoisted regex-screen guard
/// (`>= 2` bytes or a rare 1-byte ASCII punctuation/escape byte).
fn is_hoisted_regex_guard_group(group: &[ScreenId], raw_needles: &[ByteBox]) -> Flag {
    if group.is_empty() {
        return Flag::Lowered;
    }
    for id in group {
        let Some(raw) = raw_needles.get(id.0) else {
            return Flag::Lowered;
        };
        let word = raw.0.as_ref();
        let ok = word.len() >= 2
            || word == BACKSLASH_BYTES
            || matches!(word, [byte] if screening_policy::is_rare_decoded_byte(CompilerByte(*byte)) == Flag::Raised);
        if !ok {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Selects the top `1` or `2` literal groups by `GroupScore` for an all-screened pack.
fn select_top_all_screened(
    groups: &[Box<[ScreenId]>],
    raw_needles: &[ByteBox],
    introducers: EscapeIntroducers,
    cap: Count,
) -> TopLiteralGroups {
    const {
        assert!(
            MAX_LITERAL_GROUPS == 2,
            "select_top_all_screened tracks exactly two best literal group slots"
        );
    }
    let mut best1 = BestGroupSlot::Empty;
    let mut best2 = BestGroupSlot::Empty;
    for (idx, group) in groups.iter().enumerate() {
        let score = score_literal_group(group, raw_needles, introducers);
        match best1 {
            BestGroupSlot::Empty => {
                best1 = BestGroupSlot::At {
                    idx: Count(idx),
                    score,
                };
            }
            BestGroupSlot::At {
                idx: prev_idx,
                score: prev_score,
            } => {
                if score > prev_score {
                    best2 = BestGroupSlot::At {
                        idx: prev_idx,
                        score: prev_score,
                    };
                    best1 = BestGroupSlot::At {
                        idx: Count(idx),
                        score,
                    };
                } else {
                    let beats_second = match best2 {
                        BestGroupSlot::Empty => true,
                        BestGroupSlot::At {
                            score: second_score,
                            ..
                        } => score > second_score,
                    };
                    if beats_second {
                        best2 = BestGroupSlot::At {
                            idx: Count(idx),
                            score,
                        };
                    }
                }
            }
        }
    }
    match (best1, best2) {
        (BestGroupSlot::Empty, _) => TopLiteralGroups::None,
        (BestGroupSlot::At { idx: first, .. }, _) if cap.0 <= 1 => TopLiteralGroups::One(first),
        (BestGroupSlot::At { idx: first, .. }, BestGroupSlot::Empty) => {
            TopLiteralGroups::One(first)
        }
        (BestGroupSlot::At { idx: first, .. }, BestGroupSlot::At { idx: second, .. }) => {
            TopLiteralGroups::Two { first, second }
        }
    }
}

/// Selects the single highest-scoring selective literal group for an unscreened-pack clause without regex screens.
fn select_top_unscreened_lit_only(
    groups: &[Box<[ScreenId]>],
    raw_needles: &[ByteBox],
    introducers: EscapeIntroducers,
) -> TopLiteralGroups {
    let mut best = BestGroupSlot::Empty;
    for (idx, group) in groups.iter().enumerate() {
        if is_group_allowed_unscreened(group, raw_needles, introducers) == Flag::Lowered {
            continue;
        }
        let score = score_literal_group(group, raw_needles, introducers);
        let replace = match best {
            BestGroupSlot::Empty => true,
            BestGroupSlot::At {
                score: prev_score, ..
            } => score > prev_score,
        };
        if replace {
            best = BestGroupSlot::At {
                idx: Count(idx),
                score,
            };
        }
    }
    match best {
        BestGroupSlot::Empty => TopLiteralGroups::None,
        BestGroupSlot::At { idx, .. } => TopLiteralGroups::One(idx),
    }
}

/// Selects the single highest-scoring literal or hoisted-regex-guard group for an unscreened-pack clause with regex screens.
fn select_top_unscreened_with_regex(
    groups: &[Box<[ScreenId]>],
    raw_needles: &[ByteBox],
    introducers: EscapeIntroducers,
) -> TopLiteralGroups {
    let mut best = BestGroupSlot::Empty;
    for (idx, group) in groups.iter().enumerate() {
        let allowed = is_group_allowed_unscreened(group, raw_needles, introducers) == Flag::Raised
            || is_hoisted_regex_guard_group(group, raw_needles) == Flag::Raised;
        if !allowed {
            continue;
        }
        let score = score_literal_group(group, raw_needles, introducers);
        let replace = match best {
            BestGroupSlot::Empty => true,
            BestGroupSlot::At {
                score: prev_score, ..
            } => score > prev_score,
        };
        if replace {
            best = BestGroupSlot::At {
                idx: Count(idx),
                score,
            };
        }
    }
    match best {
        BestGroupSlot::Empty => TopLiteralGroups::None,
        BestGroupSlot::At { idx, .. } => TopLiteralGroups::One(idx),
    }
}

/// Ordering comparator for multi-needle items (longest and rarest first for optimal SIMD Teddy).
fn cmp_chunk_item(lhs: &ChunkItem<'_>, rhs: &ChunkItem<'_>) -> Ordering {
    let lhs_long = lhs.bytes.0.len() >= 6;
    let rhs_long = rhs.bytes.0.len() >= 6;
    let lhs_rar = screening_facts::max_byte_rarity(lhs.bytes);
    let rhs_rar = screening_facts::max_byte_rarity(rhs.bytes);
    rhs_long
        .cmp(&lhs_long)
        .then_with(|| rhs.bytes.0.len().cmp(&lhs.bytes.0.len()))
        .then_with(|| rhs_rar.cmp(&lhs_rar))
        .then_with(|| lhs.bytes.0.cmp(rhs.bytes.0))
        .then_with(|| lhs.id.0.cmp(&rhs.id.0))
}

/// Records chunk and local-slot lane mappings for every `ScreenId` in one compiled chunk.
pub(super) fn assign_chunk_lanes(
    ids: &[ScreenId],
    chunk_idx: KindCodeKey,
    lanes: &mut [LiteralLane],
) -> Result<(), DirectCompileError> {
    for (local_idx, &id) in ids.iter().enumerate() {
        let local_u8 = match u8::try_from(local_idx) {
            Ok(val) => val,
            Err(..) => return Err(DirectCompileError::LiteralAutomaton),
        };
        if let Some(lane) = lanes.get_mut(id.0) {
            *lane = LiteralLane::Chunk {
                chunk: chunk_idx.0,
                local: local_u8,
            };
        }
    }
    Ok(())
}

/// Sorts `items` and emits dedicated SIMD Teddy chunks of size `chunk_size` for one length tier.
pub(super) fn push_tier(
    mut items: Vec<ChunkItem<'_>>,
    chunk_size: Count,
    acc: &mut TierChunkAcc,
) -> Result<(), DirectCompileError> {
    if items.is_empty() {
        return Ok(());
    }
    items.sort_unstable_by(cmp_chunk_item);
    for slice in items.chunks(chunk_size.0) {
        let cidx_u16 = match u16::try_from(acc.chunks.len()) {
            Ok(val) => val,
            Err(..) => return Err(DirectCompileError::LiteralAutomaton),
        };
        let sub_base = match u32::try_from(acc.sub_chunk_total.0) {
            Ok(val) => SubStateBase(val),
            Err(..) => return Err(DirectCompileError::LiteralAutomaton),
        };
        let chunk = screening::build_chunk_exact(slice, sub_base)?;
        assign_chunk_lanes(&chunk.ids, KindCodeKey(cidx_u16), &mut acc.lanes)?;
        acc.sub_chunk_total.0 += chunk.ac.sub_teddies.len();
        acc.chunks.push(chunk);
    }
    Ok(())
}

/// Partitions retained needles into byte-profile lanes and length tiers for an all-screened pack.
fn partition_all_screened_tiers<'a>(
    kept_needles: &'a [ByteBox],
    kept_lazy: &FxHashSet<ScreenId>,
) -> TierPartition<'a> {
    let cap = kept_needles.len();
    let mut lanes = vec![LiteralLane::ByteProfile(ByteProfilePredicate::NonAscii); cap];
    let mut long_tier = Vec::with_capacity(cap);
    let mut lazy_long_tier = Vec::with_capacity(cap);
    let mut short_tier = Vec::with_capacity(cap);
    for (idx, pat) in kept_needles.iter().enumerate() {
        let raw = pat.0.as_ref();
        if raw.is_empty() {
            if let Some(lane) = lanes.get_mut(idx) {
                *lane = LiteralLane::ByteProfile(ByteProfilePredicate::NonAscii);
            }
            continue;
        }
        if let [only_byte] = raw {
            if let Some(lane) = lanes.get_mut(idx) {
                *lane = LiteralLane::ByteProfile(ByteProfilePredicate::Byte(*only_byte));
            }
            continue;
        }
        let item = ChunkItem {
            bytes: CompilerBytes(raw),
            id: ScreenId(idx),
        };
        if raw.len() <= 3 {
            short_tier.push(item);
        } else if kept_lazy.contains(&ScreenId(idx)) {
            lazy_long_tier.push(item);
        } else {
            long_tier.push(item);
        }
    }
    TierPartition {
        lanes,
        long_tier,
        lazy_long_tier,
        short_tier,
    }
}

/// Partitions retained needles into byte-profile lanes and length tiers for an unscreened pack.
fn partition_unscreened_tiers<'a>(
    kept_needles: &'a [ByteBox],
    kept_lazy: &FxHashSet<ScreenId>,
) -> TierPartition<'a> {
    let cap = kept_needles.len();
    let mut lanes = vec![LiteralLane::ByteProfile(ByteProfilePredicate::NonAscii); cap];
    let mut long_tier = Vec::with_capacity(cap);
    let mut lazy_long_tier = Vec::with_capacity(cap);
    let mut short_tier = Vec::with_capacity(cap);
    for (idx, pat) in kept_needles.iter().enumerate() {
        let raw = pat.0.as_ref();
        if raw.is_empty() {
            if let Some(lane) = lanes.get_mut(idx) {
                *lane = LiteralLane::ByteProfile(ByteProfilePredicate::NonAscii);
            }
            continue;
        }
        if let [only_byte] = raw {
            if let Some(lane) = lanes.get_mut(idx) {
                *lane = LiteralLane::ByteProfile(ByteProfilePredicate::Byte(*only_byte));
            }
            continue;
        }
        let item = ChunkItem {
            bytes: CompilerBytes(raw),
            id: ScreenId(idx),
        };
        if raw.len() <= 3 {
            short_tier.push(item);
        } else if kept_lazy.contains(&ScreenId(idx))
            || is_short_ascii_lowercase(CompilerBytes(raw)) == Flag::Raised
        {
            lazy_long_tier.push(item);
        } else {
            long_tier.push(item);
        }
    }
    TierPartition {
        lanes,
        long_tier,
        lazy_long_tier,
        short_tier,
    }
}

/// Compiles partitioned multi-needle tiers into the finalized `LiteralScreen::Automaton`.
fn finalize_tier_chunks(
    partition: TierPartition<'_>,
    pattern_count: Count,
) -> Result<LiteralScreen, DirectCompileError> {
    let mut acc = TierChunkAcc {
        chunks: Vec::with_capacity(pattern_count.0.div_ceil(CHUNK_SIZE) + 2),
        lanes: partition.lanes,
        sub_chunk_total: Count(0),
    };
    push_tier(partition.long_tier, Count(CHUNK_SIZE), &mut acc)?;
    push_tier(partition.lazy_long_tier, Count(CHUNK_SIZE), &mut acc)?;
    push_tier(partition.short_tier, Count(SHORT_CHUNK_SIZE), &mut acc)?;
    Ok(LiteralScreen::Automaton {
        chunks: acc.chunks.into_boxed_slice(),
        lanes: acc.lanes.into_boxed_slice(),
        pattern_count,
        sub_chunk_count: acc.sub_chunk_total,
    })
}

/// Interns one selected literal group into `state`, remapping each raw `ScreenId` to its dense ID.
pub(super) fn intern_kept_group(
    group: &[ScreenId],
    raw_needles: &[ByteBox],
    eager_needles: &FxHashSet<ScreenId>,
    state: &mut CompactScreenState,
) -> Box<[ScreenId]> {
    group
        .iter()
        .filter_map(|old_id| {
            let entry = state.remap.get_mut(old_id.0)?;
            match *entry {
                ScreenRemap::Mapped(new_id) => Some(new_id),
                ScreenRemap::Unmapped => {
                    let raw = raw_needles.get(old_id.0)?;
                    let nid = ScreenId(state.kept_needles.len());
                    state.kept_needles.push(ByteBox(Box::from(raw.0.as_ref())));
                    if !eager_needles.contains(old_id) {
                        state.kept_lazy.extend([nid]);
                    }
                    *entry = ScreenRemap::Mapped(nid);
                    Some(nid)
                }
            }
        })
        .collect()
}

/// Materializes the compacted literal groups selected by `picked` for one clause.
pub(super) fn materialize_picked_groups(
    picked: TopLiteralGroups,
    clause_groups: &[Box<[ScreenId]>],
    raw_needles: &[ByteBox],
    eager_needles: &FxHashSet<ScreenId>,
    state: &mut CompactScreenState,
) -> Box<[Box<[ScreenId]>]> {
    match picked {
        TopLiteralGroups::None => Box::new([]),
        TopLiteralGroups::One(i1) => match clause_groups.get(i1.0) {
            Some(g1) => Box::new([intern_kept_group(g1, raw_needles, eager_needles, state)]),
            None => Box::new([]),
        },
        TopLiteralGroups::Two { first, second } => {
            match (clause_groups.get(first.0), clause_groups.get(second.0)) {
                (Some(g1), Some(g2)) => {
                    let k1 = intern_kept_group(g1, raw_needles, eager_needles, state);
                    let k2 = intern_kept_group(g2, raw_needles, eager_needles, state);
                    Box::new([k1, k2])
                }
                (Some(g1), None) => {
                    Box::new([intern_kept_group(g1, raw_needles, eager_needles, state)])
                }
                _ => Box::new([]),
            }
        }
    }
}

/// Ranks, caps, and remaps clause literal groups into a compacted `LiteralScreen` for an all-screened pack.
pub(super) fn compact_all_screened(
    raw_needles: &[ByteBox],
    eager_needles: &FxHashSet<ScreenId>,
    lazy_recovered: &FxHashSet<Count>,
    introducers: EscapeIntroducers,
    clauses: &mut [CompiledClause],
) -> Result<LiteralScreen, DirectCompileError> {
    if raw_needles.is_empty() {
        return Ok(LiteralScreen::Disabled);
    }
    let mut state = CompactScreenState {
        kept_needles: Vec::with_capacity(raw_needles.len()),
        kept_lazy: FxHashSet::with_hasher(FxBuildHasher),
        remap: vec![ScreenRemap::Unmapped; raw_needles.len()],
    };
    for (cidx, clause) in clauses.iter_mut().enumerate() {
        if clause.literal_groups.is_empty() {
            continue;
        }
        let cap = if lazy_recovered.contains(&Count(cidx)) {
            Count(1)
        } else {
            Count(MAX_LITERAL_GROUPS)
        };
        let picked = select_top_all_screened(&clause.literal_groups, raw_needles, introducers, cap);
        clause.literal_groups = materialize_picked_groups(
            picked,
            &clause.literal_groups,
            raw_needles,
            eager_needles,
            &mut state,
        );
    }
    if state.kept_needles.is_empty() {
        return Ok(LiteralScreen::Disabled);
    }
    let partition = partition_all_screened_tiers(&state.kept_needles, &state.kept_lazy);
    finalize_tier_chunks(partition, Count(state.kept_needles.len()))
}

/// Ranks, caps, and remaps clause literal groups into a compacted `LiteralScreen` for a pack with unscreened clauses.
pub(super) fn compact_unscreened(
    raw_needles: &[ByteBox],
    eager_needles: &FxHashSet<ScreenId>,
    introducers: EscapeIntroducers,
    clauses: &mut [CompiledClause],
) -> Result<LiteralScreen, DirectCompileError> {
    if raw_needles.is_empty() {
        return Ok(LiteralScreen::Disabled);
    }
    let mut state = CompactScreenState {
        kept_needles: Vec::with_capacity(raw_needles.len()),
        kept_lazy: FxHashSet::with_hasher(FxBuildHasher),
        remap: vec![ScreenRemap::Unmapped; raw_needles.len()],
    };
    for clause in clauses.iter_mut() {
        if clause.literal_groups.is_empty() {
            continue;
        }
        let picked = if clause.regex_ids.is_empty() {
            select_top_unscreened_lit_only(&clause.literal_groups, raw_needles, introducers)
        } else {
            select_top_unscreened_with_regex(&clause.literal_groups, raw_needles, introducers)
        };
        clause.literal_groups = materialize_picked_groups(
            picked,
            &clause.literal_groups,
            raw_needles,
            eager_needles,
            &mut state,
        );
    }
    if state.kept_needles.is_empty() {
        return Ok(LiteralScreen::Disabled);
    }
    let partition = partition_unscreened_tiers(&state.kept_needles, &state.kept_lazy);
    finalize_tier_chunks(partition, Count(state.kept_needles.len()))
}
