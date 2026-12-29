//! Literal-screen policy ranking, compaction, and length-tiered SIMD Teddy chunking.

use super::super::super::constants::{
    BACKSLASH_BYTES, CHUNK_SIZE, MAX_LITERAL_GROUPS, SHORT_CHUNK_SIZE,
};
use super::super::super::types::{
    ByteBox, ByteSliceRef, ChunkItem, GroupScore, RarityScore, ScreenRemap,
};
use super::{build_chunk_exact, facts, is_high_value_screen_word, is_rare_decoded_byte};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::CompiledClause;
use crate::direct_match::schema::internal::{
    ByteProfilePredicate, LiteralChunk, LiteralLane, LiteralScreen, ScreenId,
};
use rustc_hash::FxHashSet;
use ryo_language::Flag;
use ryo_relations::description::types::EscapeIntroducers;
use ryo_table::table::types::Count;

/// Returns [`Flag::Raised`] when `word` is an escape sentinel enabled by `introducers`.
const fn is_escape_sentinel(word: &[u8], introducers: EscapeIntroducers) -> Flag {
    match introducers {
        EscapeIntroducers::None => Flag::Lowered,
        EscapeIntroducers::UnicodeEscapeOnly => {
            if matches!(word, b"\\u") {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        EscapeIntroducers::HexUnicodeOrLineJoin => {
            if matches!(word, b"\\x" | b"\\u" | b"\\U" | b"\\\n" | b"\\\r") {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        EscapeIntroducers::Backslash | EscapeIntroducers::DoubledQuote => {
            if matches!(word, b"\\") {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        EscapeIntroducers::BackslashAndAmpersand => {
            if matches!(word, b"\\" | b"&") {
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
            || is_escape_sentinel(raw, introducers) == Flag::Raised
            || raw.is_empty()
        {
            has_escape = true;
            continue;
        }
        saw_content = true;
        if raw.len() < min_len {
            min_len = raw.len();
        }
        let rar = facts::max_byte_rarity(raw);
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
fn is_short_ascii_lowercase(pat: &[u8]) -> Flag {
    if pat.len() > 4 {
        return Flag::Lowered;
    }
    for &byte in pat {
        if !byte.is_ascii_lowercase() {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Returns [`Flag::Raised`] if every needle in `group` is selective enough for an unscreened pack.
pub(in super::super) fn is_group_allowed_unscreened(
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
            || is_escape_sentinel(word, introducers) == Flag::Raised
            || matches!(word, [byte] if is_rare_decoded_byte(*byte) == Flag::Raised)
            || is_high_value_screen_word(ByteSliceRef(word)) == Flag::Raised;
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
            || matches!(word, [byte] if is_rare_decoded_byte(*byte) == Flag::Raised);
        if !ok {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Static pack-level screening policy distinguishing fully screened vs unscreened packs.
pub(in super::super) trait PackScreenPolicy {
    /// Whether `pat` should be separated from the eager `>= 4`-byte Teddy tier.
    fn is_short_common_lower(pat: &[u8]) -> Flag;

    /// Whether `group` is eligible to remain as a literal screen group.
    fn group_allowed(
        group: &[ScreenId],
        raw_needles: &[ByteBox],
        introducers: EscapeIntroducers,
        has_regex_screen: Flag,
    ) -> Flag;

    /// Maximum number of literal groups retained for clause `cidx`.
    fn clause_cap(cidx: usize, lazy_recovered: &FxHashSet<usize>) -> usize;
}

/// Policy for packs where every clause has a pre-parse or file screen.
pub(in super::super) struct AllScreenedPack;

impl PackScreenPolicy for AllScreenedPack {
    fn is_short_common_lower(_: &[u8]) -> Flag {
        Flag::Lowered
    }

    fn group_allowed(_: &[ScreenId], _: &[ByteBox], _: EscapeIntroducers, _: Flag) -> Flag {
        Flag::Raised
    }

    fn clause_cap(cidx: usize, lazy_recovered: &FxHashSet<usize>) -> usize {
        if lazy_recovered.contains(&cidx) {
            1
        } else {
            MAX_LITERAL_GROUPS
        }
    }
}

/// Policy for packs containing at least one unscreened clause.
pub(in super::super) struct UnscreenedPack;

impl PackScreenPolicy for UnscreenedPack {
    fn is_short_common_lower(pat: &[u8]) -> Flag {
        is_short_ascii_lowercase(pat)
    }

    fn group_allowed(
        group: &[ScreenId],
        raw_needles: &[ByteBox],
        introducers: EscapeIntroducers,
        has_regex_screen: Flag,
    ) -> Flag {
        if is_group_allowed_unscreened(group, raw_needles, introducers) == Flag::Raised {
            Flag::Raised
        } else if has_regex_screen == Flag::Raised {
            is_hoisted_regex_guard_group(group, raw_needles)
        } else {
            Flag::Lowered
        }
    }

    fn clause_cap(_: usize, _: &FxHashSet<usize>) -> usize {
        1
    }
}

/// Candidate slot tracked during single-pass top-2 literal group selection.
enum BestGroupSlot {
    /// No eligible group observed yet.
    Empty,
    /// Best eligible group index and score observed so far.
    At {
        /// Index within `clause.literal_groups`.
        idx: usize,
        /// Quality score of the group.
        score: GroupScore,
    },
}

/// Up to two highest-scoring literal group indices for a clause (`MAX_LITERAL_GROUPS == 2`).
enum TopLiteralGroups {
    /// No eligible literal groups survived filtering.
    None,
    /// Single highest-scoring group index.
    One(usize),
    /// Top two group indices in descending score order (stable on ties).
    Two(usize, usize),
}

/// Selects the top `1` or `2` literal groups by `GroupScore` in a single pass without sorting.
fn select_top_literal_groups<P>(
    groups: &[Box<[ScreenId]>],
    raw_needles: &[ByteBox],
    introducers: EscapeIntroducers,
    has_regex_screen: Flag,
    cap: usize,
) -> TopLiteralGroups
where
    P: PackScreenPolicy,
{
    const {
        assert!(
            MAX_LITERAL_GROUPS == 2,
            "select_top_literal_groups tracks exactly two best literal group slots"
        );
    }
    let mut best1 = BestGroupSlot::Empty;
    let mut best2 = BestGroupSlot::Empty;
    for (idx, group) in groups.iter().enumerate() {
        if P::group_allowed(group, raw_needles, introducers, has_regex_screen) == Flag::Lowered {
            continue;
        }
        let score = score_literal_group(group, raw_needles, introducers);
        match best1 {
            BestGroupSlot::Empty => {
                best1 = BestGroupSlot::At { idx, score };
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
                    best1 = BestGroupSlot::At { idx, score };
                } else {
                    let beats_second = match best2 {
                        BestGroupSlot::Empty => true,
                        BestGroupSlot::At {
                            score: second_score,
                            ..
                        } => score > second_score,
                    };
                    if beats_second {
                        best2 = BestGroupSlot::At { idx, score };
                    }
                }
            }
        }
    }
    match (best1, best2) {
        (BestGroupSlot::Empty, _) => TopLiteralGroups::None,
        (BestGroupSlot::At { idx: first, .. }, _) if cap <= 1 => TopLiteralGroups::One(first),
        (BestGroupSlot::At { idx: first, .. }, BestGroupSlot::Empty) => {
            TopLiteralGroups::One(first)
        }
        (BestGroupSlot::At { idx: first, .. }, BestGroupSlot::At { idx: second, .. }) => {
            TopLiteralGroups::Two(first, second)
        }
    }
}

/// Ordering comparator for multi-needle items (longest and rarest first for optimal SIMD Teddy).
fn cmp_chunk_item(lhs: &ChunkItem<'_>, rhs: &ChunkItem<'_>) -> std::cmp::Ordering {
    let lhs_long = lhs.bytes.0.len() >= 6;
    let rhs_long = rhs.bytes.0.len() >= 6;
    let lhs_rar = facts::max_byte_rarity(lhs.bytes.0);
    let rhs_rar = facts::max_byte_rarity(rhs.bytes.0);
    rhs_long
        .cmp(&lhs_long)
        .then_with(|| rhs.bytes.0.len().cmp(&lhs.bytes.0.len()))
        .then_with(|| rhs_rar.cmp(&lhs_rar))
        .then_with(|| lhs.bytes.0.cmp(rhs.bytes.0))
        .then_with(|| lhs.id.0.cmp(&rhs.id.0))
}

/// Accumulator emitting length-tiered SIMD Teddy chunks into a shared chunk table and lane array.
struct TierChunkBuilder {
    /// Compiled multi-needle SIMD Teddy chunks across all length tiers.
    chunks: Vec<LiteralChunk>,
    /// Dense per-`ScreenId` execution lane dispatch table.
    lanes: Vec<LiteralLane>,
    /// Running total of 8-needle sub-chunk states across emitted chunks.
    sub_chunk_total: usize,
}

impl TierChunkBuilder {
    /// Sorts `items` and emits dedicated SIMD Teddy chunks of size `chunk_size` for one length tier.
    fn push_tier(
        &mut self,
        mut items: Vec<ChunkItem<'_>>,
        chunk_size: usize,
    ) -> Result<(), DirectCompileError> {
        if items.is_empty() {
            return Ok(());
        }
        items.sort_unstable_by(cmp_chunk_item);
        for slice in items.chunks(chunk_size) {
            let cidx_u16 = u16::try_from(self.chunks.len())
                .ok()
                .ok_or(DirectCompileError::LiteralAutomaton)?;
            let sub_base = u32::try_from(self.sub_chunk_total)
                .ok()
                .ok_or(DirectCompileError::LiteralAutomaton)?;
            let chunk = build_chunk_exact(slice, sub_base)?;
            for (local_idx, &id) in chunk.ids.iter().enumerate() {
                let local_u8 = u8::try_from(local_idx)
                    .ok()
                    .ok_or(DirectCompileError::LiteralAutomaton)?;
                if let Some(lane) = self.lanes.get_mut(id.0) {
                    *lane = LiteralLane::Chunk {
                        chunk: cidx_u16,
                        local: local_u8,
                    };
                }
            }
            self.sub_chunk_total += chunk.ac.sub_chunk_count();
            self.chunks.push(chunk);
        }
        Ok(())
    }
}

/// Partitions retained needles into `FileByteProfile` lanes (length `0..=1`) and length-tiered
/// 2-level SIMD Teddy chunks (`>= 4`-byte eager, `>= 4`-byte lazy/common, and `2..=3`-byte short).
fn build_literal_screen_automaton<P>(
    kept_needles: &[Box<[u8]>],
    kept_lazy: &FxHashSet<usize>,
) -> Result<LiteralScreen, DirectCompileError>
where
    P: PackScreenPolicy,
{
    let cap = kept_needles.len();
    let mut builder = TierChunkBuilder {
        chunks: Vec::with_capacity(cap.div_ceil(CHUNK_SIZE) + 2),
        lanes: vec![LiteralLane::ByteProfile(ByteProfilePredicate::NonAscii); cap],
        sub_chunk_total: 0_usize,
    };
    let mut long_tier = Vec::with_capacity(cap);
    let mut lazy_long_tier = Vec::new();
    let mut short_tier = Vec::new();
    for (idx, pat) in kept_needles.iter().enumerate() {
        if pat.is_empty() {
            if let Some(lane) = builder.lanes.get_mut(idx) {
                *lane = LiteralLane::ByteProfile(ByteProfilePredicate::NonAscii);
            }
            continue;
        }
        if let [only_byte] = pat.as_ref() {
            if let Some(lane) = builder.lanes.get_mut(idx) {
                *lane = LiteralLane::ByteProfile(ByteProfilePredicate::Byte(*only_byte));
            }
            continue;
        }
        let item = ChunkItem {
            bytes: ByteSliceRef(pat.as_ref()),
            id: ScreenId(idx),
        };
        if pat.len() <= 3 {
            short_tier.push(item);
        } else if kept_lazy.contains(&idx) || P::is_short_common_lower(pat) == Flag::Raised {
            lazy_long_tier.push(item);
        } else {
            long_tier.push(item);
        }
    }
    builder.push_tier(long_tier, CHUNK_SIZE)?;
    builder.push_tier(lazy_long_tier, CHUNK_SIZE)?;
    builder.push_tier(short_tier, SHORT_CHUNK_SIZE)?;
    Ok(LiteralScreen::Automaton {
        chunks: builder.chunks.into_boxed_slice(),
        lanes: builder.lanes.into_boxed_slice(),
        pattern_count: Count(kept_needles.len()),
        sub_chunk_count: Count(builder.sub_chunk_total),
    })
}

/// Ranks, caps, and remaps clause literal groups into a compacted `LiteralScreen` under policy `P`.
pub(in super::super) fn compact_literal_screen<P>(
    raw_needles: &[ByteBox],
    eager_needles: &FxHashSet<usize>,
    lazy_recovered: &FxHashSet<usize>,
    introducers: EscapeIntroducers,
    clauses: &mut [CompiledClause],
) -> Result<LiteralScreen, DirectCompileError>
where
    P: PackScreenPolicy,
{
    if raw_needles.is_empty() {
        return Ok(LiteralScreen::Disabled);
    }
    let mut kept_needles: Vec<Box<[u8]>> = Vec::new();
    let mut kept_lazy: FxHashSet<usize> = FxHashSet::default();
    let mut remap: Vec<ScreenRemap> = vec![ScreenRemap::Unmapped; raw_needles.len()];
    let mut intern_group = |group: &[ScreenId]| -> Box<[ScreenId]> {
        group
            .iter()
            .filter_map(|old_id| {
                let entry = remap.get_mut(old_id.0)?;
                match *entry {
                    ScreenRemap::Mapped(new_id) => Some(new_id),
                    ScreenRemap::Unmapped => {
                        let raw = raw_needles.get(old_id.0)?;
                        let nid = ScreenId(kept_needles.len());
                        kept_needles.push(Box::<[u8]>::from(raw.0.as_ref()));
                        if !eager_needles.contains(&old_id.0) {
                            kept_lazy.extend([nid.0]);
                        }
                        *entry = ScreenRemap::Mapped(nid);
                        Some(nid)
                    }
                }
            })
            .collect()
    };
    for (cidx, clause) in clauses.iter_mut().enumerate() {
        if clause.literal_groups.is_empty() {
            continue;
        }
        let has_regex_screen = if clause.regex_ids.is_empty() {
            Flag::Lowered
        } else {
            Flag::Raised
        };
        let cap = P::clause_cap(cidx, lazy_recovered);
        let picked = select_top_literal_groups::<P>(
            &clause.literal_groups,
            raw_needles,
            introducers,
            has_regex_screen,
            cap,
        );
        clause.literal_groups = match picked {
            TopLiteralGroups::None => Box::new([]),
            TopLiteralGroups::One(i1) => clause
                .literal_groups
                .get(i1)
                .map_or_else(Box::default, |g1| Box::new([intern_group(g1)])),
            TopLiteralGroups::Two(i1, i2) => {
                match (clause.literal_groups.get(i1), clause.literal_groups.get(i2)) {
                    (Some(g1), Some(g2)) => Box::new([intern_group(g1), intern_group(g2)]),
                    (Some(g1), None) => Box::new([intern_group(g1)]),
                    _ => Box::new([]),
                }
            }
        };
    }
    if kept_needles.is_empty() {
        return Ok(LiteralScreen::Disabled);
    }
    build_literal_screen_automaton::<P>(&kept_needles, &kept_lazy)
}
