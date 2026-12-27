//! Pre-parse literal screening, Aho-Corasick chunking, and screen compaction.

mod facts;

use super::super::constants::{AMPERSAND_BYTES, BACKSLASH_BYTES, CHUNK_SIZE, MAX_LITERAL_GROUPS};
use super::super::types::{
    ByteBox, ByteSliceRef, ChunkItem, CompilerByte, GroupScore, NeedleInterner, RarityScore,
    RegexScreenSpec, ScreenRemap, WordSlice,
};
use super::classify;
use crate::direct_match::concepts::vm_ir::schema::OpSpellingFilter;
use crate::direct_match::concepts::vm_ir::search::{
    CompiledAsciiCiMultiNeedle, CompiledByteFinder, CompiledMultiNeedle,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::CompiledClause;
use crate::direct_match::schema::internal::{
    ChunkSlot, CiLiteralChunk, CompiledEdge, CompiledShape, LiteralChunk, LiteralLane,
    LiteralScreen, NonAsciiScreen, ScreenId,
};
use rustc_hash::FxHashSet;
use ryo_language::{Flag, SyntaxProperty};
use ryo_relations::description::types::{
    ProviderCapabilities, RawNameNormalization, StringDecodedSource,
};
use ryo_table::table::types::Count;

/// Returns whether a byte sequence is selective enough for pre-parse literal screening.
fn is_high_value_screen_word(bytes: ByteSliceRef<'_>) -> Flag {
    let ok_chars = bytes.0.iter().all(|byte| {
        byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'_' | b'$' | b'<' | b'/' | b'\\' | b'.' | b':' | b'-' | b'(' | b')' | b'@'
            )
    });
    let ok_len = bytes.0.len() >= 4
        || (bytes.0.len() == 3 && bytes.0.iter().any(u8::is_ascii_uppercase))
        || (bytes.0.len() >= 2
            && bytes
                .0
                .iter()
                .any(|byte| matches!(byte, b'_' | b'$' | b'<' | b'/' | b'\\' | b'-' | b'(')));
    if ok_chars && ok_len {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Returns whether `byte` is a rare non-alphanumeric ASCII punctuation byte safe for `StringDecoded` screening.
const fn is_rare_decoded_byte(byte: u8) -> Flag {
    if matches!(
        byte,
        b'<' | b'>' | b'(' | b')' | b'$' | b'@' | b'#' | b'!' | b'?' | b'~' | b'^' | b'`' | b'|'
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Screens a small disjunction of candidate words if every word is high-value.
pub(super) fn screen_words(
    words: WordSlice<'_>,
    needles: &mut NeedleInterner,
    groups: &mut Vec<Box<[ScreenId]>>,
) {
    if words.0.is_empty()
        || words.0.len() > 8
        || !words
            .0
            .iter()
            .all(|bytes| is_high_value_screen_word(ByteSliceRef(bytes.as_ref())) == Flag::Raised)
    {
        return;
    }
    push_screen_group(words, needles, groups);
}

/// Interns each word in `words` into `needles` and appends the deduplicated ID group.
fn push_screen_group(
    words: WordSlice<'_>,
    needles: &mut NeedleInterner,
    groups: &mut Vec<Box<[ScreenId]>>,
) {
    let group: Box<[ScreenId]> = words
        .0
        .iter()
        .map(|bytes| {
            if let Some(&id) = needles.index.get(bytes.as_ref()) {
                id
            } else {
                let id = ScreenId(needles.items.len());
                needles.items.push(ByteBox(bytes.clone()));
                let prev = needles.index.insert(bytes.clone(), id);
                debug_assert!(
                    prev.is_none(),
                    "needle index must not overwrite an existing interned ScreenId"
                );
                id
            }
        })
        .collect();
    if !groups
        .iter()
        .any(|existing| existing.as_ref() == group.as_ref())
    {
        groups.push(group);
    }
}

/// Extracts local pre-parse literal and regex screens directly attached to `shape`.
fn screen_shape_local(
    shape: &CompiledShape,
    capabilities: ProviderCapabilities,
    needles: &mut NeedleInterner,
    groups: &mut Vec<Box<[ScreenId]>>,
    regexes: &mut Vec<RegexScreenSpec>,
    regex_ids: &mut Vec<ScreenId>,
) {
    for set in &shape.source_one_of {
        screen_words(WordSlice(set), needles, groups);
    }
    if let OpSpellingFilter::OneOf(set) = &shape.op_spellings {
        screen_words(WordSlice(set), needles, groups);
    }
    facts::screen_shape_matches(&shape.matches, needles, groups, regexes, regex_ids);
    for ft in &shape.fact_tests {
        if ft.property == SyntaxProperty::BindingTarget
            && capabilities.static_name_raw_bytes
                == RawNameNormalization::VerbatimOrBackslashEscaped
        {
            facts::screen_binding_target_fact(ft, needles, groups);
        } else if ft.property == SyntaxProperty::StringDecoded
            && capabilities.string_decoded_source == StringDecodedSource::LocalSpan
        {
            facts::screen_string_decoded_fact(ft, needles, groups);
        } else if ft.property == SyntaxProperty::StaticName
            && capabilities.static_name_raw_bytes
                == RawNameNormalization::VerbatimOrBackslashEscaped
        {
            facts::screen_static_name_fact(ft, needles, groups, regexes, regex_ids);
        } else {
            // Other properties (including synthesized QualifiedName, alias-resolved StringDecoded,
            // or normalized StaticName/BindingTarget providers) do not yield sound raw-source screens.
        }
    }
}

/// Iteratively walks a compiled shape's positive edges and extracts pre-parse literal and regex screens.
pub(super) fn screen_pushed_shape(
    root: &CompiledShape,
    capabilities: ProviderCapabilities,
    needles: &mut NeedleInterner,
    groups: &mut Vec<Box<[ScreenId]>>,
    regexes: &mut Vec<RegexScreenSpec>,
    regex_ids: &mut Vec<ScreenId>,
) {
    screen_shape_local(root, capabilities, needles, groups, regexes, regex_ids);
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
        if classify::pos_seal(edge.seal) == Flag::Raised {
            screen_shape_local(
                &edge.target,
                capabilities,
                needles,
                groups,
                regexes,
                regex_ids,
            );
            if !edge.target.edges.is_empty() {
                stack.push(&edge.target.edges);
            }
        }
    }
}

/// Precomputed pattern slice, IDs, max pattern length, and local-all bitmask for one chunk.
struct PreparedChunk<'a> {
    /// Sorted pattern byte slices fed to Aho-Corasick.
    pats: Vec<&'a [u8]>,
    /// Mask of all local pattern bits in this chunk.
    local_all: u64,
    /// Longest pattern byte length in this chunk (pats are sorted longest-first).
    max_pat_len: usize,
    /// Interned screening IDs corresponding to `pats`.
    ids: Box<[ScreenId]>,
}

/// Sorts chunk items and builds the pattern and ID tables without compiling the automaton.
fn prepare_chunk<'a>(items: &[ChunkItem<'a>]) -> PreparedChunk<'a> {
    let mut sorted: Vec<ChunkItem<'a>> = items.to_vec();
    sorted.sort_unstable_by(|lhs, rhs| {
        rhs.bytes
            .0
            .len()
            .cmp(&lhs.bytes.0.len())
            .then_with(|| lhs.bytes.0.cmp(rhs.bytes.0))
            .then_with(|| lhs.id.0.cmp(&rhs.id.0))
    });
    let max_pat_len = sorted.first().map_or(0, |it| it.bytes.0.len());
    let pats: Vec<&'a [u8]> = sorted.iter().map(|it| it.bytes.0).collect();
    let ids: Vec<ScreenId> = sorted.iter().map(|it| it.id).collect();
    let local_all = if pats.len() >= 64 {
        u64::MAX
    } else {
        (1_u64 << pats.len()) - 1
    };
    PreparedChunk {
        pats,
        local_all,
        max_pat_len,
        ids: ids.into_boxed_slice(),
    }
}

/// Builds a case-sensitive standard Aho-Corasick + mandatory SIMD Teddy multi-needle chunk.
fn build_chunk_exact(items: &[ChunkItem<'_>]) -> Result<LiteralChunk, DirectCompileError> {
    let prep = prepare_chunk(items);
    let ac = CompiledMultiNeedle::build_standard_case_sensitive(&prep.pats)
        .ok()
        .ok_or(DirectCompileError::LiteralAutomaton)?;
    Ok(LiteralChunk {
        ac,
        local_all: prep.local_all,
        ids: prep.ids,
    })
}

/// Builds an ASCII case-insensitive standard Aho-Corasick multi-needle chunk for overlapping scans.
fn build_chunk_ci(items: &[ChunkItem<'_>]) -> Result<CiLiteralChunk, DirectCompileError> {
    let prep = prepare_chunk(items);
    let ac = CompiledAsciiCiMultiNeedle::build(&prep.pats)
        .ok()
        .ok_or(DirectCompileError::LiteralAutomaton)?;
    Ok(CiLiteralChunk {
        ac,
        local_all: prep.local_all,
        max_pat_len: prep.max_pat_len,
        ids: prep.ids,
    })
}

/// Compiled case-insensitive Aho-Corasick chunks and per-word chunk ownership index.
pub(super) struct CiChunks {
    /// Compiled case-insensitive multi-needle chunks.
    pub(super) chunks: Box<[CiLiteralChunk]>,
    /// Maps each CI word ordinal to the chunk index that owns it.
    pub(super) word_chunk: Box<[ChunkSlot]>,
}

/// Chunks case-insensitive ASCII words into Aho-Corasick automata and maps each word to its chunk.
pub(super) fn build_ci_chunks(words: &[ByteBox]) -> Result<CiChunks, DirectCompileError> {
    if words.is_empty() {
        return Ok(CiChunks {
            chunks: Box::new([]),
            word_chunk: Box::new([]),
        });
    }
    let mut items: Vec<ChunkItem<'_>> = words
        .iter()
        .enumerate()
        .map(|(idx, word)| ChunkItem {
            bytes: ByteSliceRef(word.0.as_ref()),
            id: ScreenId(idx),
        })
        .collect();
    items.sort_unstable_by(|lhs, rhs| {
        let lhs_long = lhs.bytes.0.len() >= 6;
        let rhs_long = rhs.bytes.0.len() >= 6;
        rhs_long
            .cmp(&lhs_long)
            .then_with(|| rhs.bytes.0.len().cmp(&lhs.bytes.0.len()))
            .then_with(|| lhs.bytes.0.cmp(rhs.bytes.0))
            .then_with(|| lhs.id.0.cmp(&rhs.id.0))
    });
    let mut word_chunk = vec![ChunkSlot::Absent; words.len()];
    for (item_idx, it) in items.iter().enumerate() {
        let cidx_u16 = u16::try_from(item_idx / CHUNK_SIZE)
            .ok()
            .ok_or(DirectCompileError::LiteralAutomaton)?;
        if let Some(slot) = word_chunk.get_mut(it.id.0) {
            *slot = ChunkSlot::At(cidx_u16);
        }
    }
    let mut chunks = Vec::new();
    for part in items.chunks(CHUNK_SIZE) {
        chunks.push(build_chunk_ci(part)?);
    }
    Ok(CiChunks {
        chunks: chunks.into_boxed_slice(),
        word_chunk: word_chunk.into_boxed_slice(),
    })
}

/// Returns whether a needle is a sentinel or escape fallback marker rather than a content word.
fn is_escape_needle(word: ByteSliceRef<'_>) -> Flag {
    if word.0 == BACKSLASH_BYTES || word.0 == AMPERSAND_BYTES || word.0.is_empty() {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Scores a literal screen group by minimum length, escape cleanliness, byte rarity, and size.
fn score_literal_group(group: &[ScreenId], raw_needles: &[ByteBox]) -> GroupScore {
    let min_len = group
        .iter()
        .filter_map(|id| raw_needles.get(id.0))
        .filter(|needle| is_escape_needle(ByteSliceRef(needle.0.as_ref())) == Flag::Lowered)
        .map(|needle| needle.0.len())
        .min()
        .unwrap_or(0);
    let no_escape = usize::from(!group.iter().any(|id| {
        raw_needles
            .get(id.0)
            .is_some_and(|needle| is_escape_needle(ByteSliceRef(needle.0.as_ref())) == Flag::Raised)
    }));
    let min_rarity = group
        .iter()
        .filter_map(|id| raw_needles.get(id.0))
        .filter(|needle| is_escape_needle(ByteSliceRef(needle.0.as_ref())) == Flag::Lowered)
        .map(|needle| {
            needle
                .0
                .iter()
                .copied()
                .map(|byte| classify::byte_rarity(CompilerByte(byte)))
                .max()
                .unwrap_or(RarityScore(0))
        })
        .min()
        .unwrap_or(RarityScore(0));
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
fn is_group_allowed_unscreened(group: &[ScreenId], raw_needles: &[ByteBox]) -> Flag {
    for id in group {
        let Some(raw) = raw_needles.get(id.0) else {
            return Flag::Lowered;
        };
        let word = raw.0.as_ref();
        let ok = word.is_empty()
            || word == BACKSLASH_BYTES
            || word == AMPERSAND_BYTES
            || matches!(word, [byte] if is_rare_decoded_byte(*byte) == Flag::Raised)
            || is_high_value_screen_word(ByteSliceRef(word)) == Flag::Raised;
        if !ok {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Static pack-level screening policy distinguishing fully screened vs unscreened packs.
trait PackScreenPolicy {
    /// Whether `pat` should be demoted from AC chunks to a lazy `memmem` finder.
    fn is_short_common_lower(pat: &[u8]) -> Flag;

    /// Whether `group` is eligible to remain as a literal screen group.
    fn group_allowed(group: &[ScreenId], raw_needles: &[ByteBox]) -> Flag;

    /// Maximum number of literal groups retained for clause `cidx`.
    fn clause_cap(cidx: usize, lazy_recovered: &FxHashSet<usize>) -> usize;
}

/// Policy for packs where every clause has a pre-parse or file screen.
struct AllScreenedPack;

impl PackScreenPolicy for AllScreenedPack {
    fn is_short_common_lower(_: &[u8]) -> Flag {
        Flag::Lowered
    }

    fn group_allowed(_: &[ScreenId], _: &[ByteBox]) -> Flag {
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
struct UnscreenedPack;

impl PackScreenPolicy for UnscreenedPack {
    fn is_short_common_lower(pat: &[u8]) -> Flag {
        is_short_ascii_lowercase(pat)
    }

    fn group_allowed(group: &[ScreenId], raw_needles: &[ByteBox]) -> Flag {
        is_group_allowed_unscreened(group, raw_needles)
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
        if P::group_allowed(group, raw_needles) == Flag::Lowered {
            continue;
        }
        let score = score_literal_group(group, raw_needles);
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

/// Partitions retained needles into sentinel flags, single-byte checks, memmem finders, and AC chunks.
fn build_literal_screen_automaton<P>(
    kept_needles: &[Box<[u8]>],
    kept_lazy: &FxHashSet<usize>,
) -> Result<LiteralScreen, DirectCompileError>
where
    P: PackScreenPolicy,
{
    let mut single_bytes = Vec::new();
    let mut finders = Vec::new();
    let mut lanes = vec![LiteralLane::NonAscii; kept_needles.len()];
    let mut non_ascii = NonAsciiScreen::Absent;
    let mut teddy = Vec::new();
    for (idx, pat) in kept_needles.iter().enumerate() {
        if pat.is_empty() {
            non_ascii = NonAsciiScreen::At(ScreenId(idx));
            if let Some(lane) = lanes.get_mut(idx) {
                *lane = LiteralLane::NonAscii;
            }
            continue;
        }
        let short_common_lower = P::is_short_common_lower(pat);
        if let [only_byte] = pat.as_ref() {
            let slot = u16::try_from(single_bytes.len())
                .ok()
                .ok_or(DirectCompileError::LiteralAutomaton)?;
            single_bytes.push((*only_byte, ScreenId(idx)));
            if let Some(lane) = lanes.get_mut(idx) {
                *lane = LiteralLane::SingleByte {
                    byte: *only_byte,
                    slot,
                };
            }
        } else if pat.len() <= 3 || kept_lazy.contains(&idx) || short_common_lower == Flag::Raised {
            let slot = u32::try_from(finders.len())
                .ok()
                .ok_or(DirectCompileError::LiteralAutomaton)?;
            if let Some(lane) = lanes.get_mut(idx) {
                *lane = LiteralLane::Finder(slot);
            }
            finders.push((CompiledByteFinder::new(pat), ScreenId(idx)));
        } else {
            teddy.push(ChunkItem {
                bytes: ByteSliceRef(pat.as_ref()),
                id: ScreenId(idx),
            });
        }
    }
    teddy.sort_unstable_by(|lhs, rhs| {
        let lhs_long = lhs.bytes.0.len() >= 6;
        let rhs_long = rhs.bytes.0.len() >= 6;
        let lhs_rar = lhs
            .bytes
            .0
            .iter()
            .copied()
            .map(|byte| classify::byte_rarity(CompilerByte(byte)))
            .max()
            .unwrap_or(RarityScore(0));
        let rhs_rar = rhs
            .bytes
            .0
            .iter()
            .copied()
            .map(|byte| classify::byte_rarity(CompilerByte(byte)))
            .max()
            .unwrap_or(RarityScore(0));
        rhs_long
            .cmp(&lhs_long)
            .then_with(|| rhs.bytes.0.len().cmp(&lhs.bytes.0.len()))
            .then_with(|| rhs_rar.cmp(&lhs_rar))
            .then_with(|| lhs.bytes.0.cmp(rhs.bytes.0))
            .then_with(|| lhs.id.0.cmp(&rhs.id.0))
    });
    for (item_idx, it) in teddy.iter().enumerate() {
        let cidx_u16 = u16::try_from(item_idx / CHUNK_SIZE)
            .ok()
            .ok_or(DirectCompileError::LiteralAutomaton)?;
        if let Some(lane) = lanes.get_mut(it.id.0) {
            *lane = LiteralLane::Chunk(cidx_u16);
        }
    }
    let mut chunks = Vec::new();
    for part in teddy.chunks(CHUNK_SIZE) {
        chunks.push(build_chunk_exact(part)?);
    }
    Ok(LiteralScreen::Automaton {
        chunks: chunks.into_boxed_slice(),
        single_bytes: single_bytes.into_boxed_slice(),
        finders: finders.into_boxed_slice(),
        lanes: lanes.into_boxed_slice(),
        non_ascii,
        pattern_count: Count(kept_needles.len()),
    })
}

/// Ranks, caps, and remaps clause literal groups into a compacted `LiteralScreen` under policy `P`.
fn compact_literal_screen_with<P>(
    raw_needles: &[ByteBox],
    eager_needles: &FxHashSet<usize>,
    lazy_recovered: &FxHashSet<usize>,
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
        let cap = P::clause_cap(cidx, lazy_recovered);
        let picked = select_top_literal_groups::<P>(&clause.literal_groups, raw_needles, cap);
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

/// Compacts literal screens for a pack where every clause is screened.
pub(super) fn compact_literal_screen_all_screened(
    raw_needles: &[ByteBox],
    eager_needles: &FxHashSet<usize>,
    lazy_recovered: &FxHashSet<usize>,
    clauses: &mut [CompiledClause],
) -> Result<LiteralScreen, DirectCompileError> {
    compact_literal_screen_with::<AllScreenedPack>(
        raw_needles,
        eager_needles,
        lazy_recovered,
        clauses,
    )
}

/// Compacts literal screens for a pack containing at least one unscreened clause.
pub(super) fn compact_literal_screen_unscreened(
    raw_needles: &[ByteBox],
    eager_needles: &FxHashSet<usize>,
    lazy_recovered: &FxHashSet<usize>,
    clauses: &mut [CompiledClause],
) -> Result<LiteralScreen, DirectCompileError> {
    compact_literal_screen_with::<UnscreenedPack>(
        raw_needles,
        eager_needles,
        lazy_recovered,
        clauses,
    )
}
