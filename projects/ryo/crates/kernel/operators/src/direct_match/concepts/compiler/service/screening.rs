//! Pre-parse literal screening, Aho-Corasick chunking, and screen compaction.

mod facts;

use super::super::constants::{BACKSLASH_BYTES, CHUNK_SIZE, MAX_LITERAL_GROUPS};
use super::super::types::{
    ByteBox, ByteSliceRef, ChunkItem, GroupScore, NeedleInterner, RarityScore, RegexScreenSpec,
    ScreenRemap, WordSlice,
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
    BindingTargetSource, EscapeIntroducers, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource,
};
use ryo_table::table::types::Count;

/// Returns whether a byte sequence is selective enough for pre-parse literal screening.
fn is_high_value_screen_word(bytes: ByteSliceRef<'_>) -> Flag {
    let mut has_upper = false;
    let mut has_punct = false;
    for &byte in bytes.0 {
        if byte.is_ascii_uppercase() {
            has_upper = true;
        }
        if matches!(byte, b'_' | b'$' | b'<' | b'/' | b'\\' | b'-' | b'(') {
            has_punct = true;
        } else if !byte.is_ascii_alphanumeric() && !matches!(byte, b'.' | b':' | b')' | b'@') {
            return Flag::Lowered;
        } else {
            // Allowed non-punct alphanumeric or delimiter character.
        }
    }
    let ok_len = bytes.0.len() >= 4
        || (bytes.0.len() == 3 && has_upper)
        || (bytes.0.len() >= 2 && has_punct);
    if ok_len { Flag::Raised } else { Flag::Lowered }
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

/// Mutable literal-screen sink bundling the pack needle interner and clause literal-group buffer.
pub(super) struct LiteralScreenSink<'a> {
    /// Pack-wide literal needle interning table.
    pub(super) needles: &'a mut NeedleInterner,
    /// Per-clause literal screen groups buffer.
    pub(super) groups: &'a mut Vec<Box<[ScreenId]>>,
}

impl LiteralScreenSink<'_> {
    /// Screens a small disjunction of candidate words if every word is high-value.
    pub(super) fn screen_words(&mut self, words: WordSlice<'_>) {
        if words.0.is_empty() || words.0.len() > 8 {
            return;
        }
        for bytes in words.0 {
            if is_high_value_screen_word(ByteSliceRef(bytes.as_ref())) == Flag::Lowered {
                return;
            }
        }
        self.push_group(words);
    }

    /// Interns each word in `words` into `self.needles` and appends the deduplicated ID group.
    pub(super) fn push_group(&mut self, words: WordSlice<'_>) {
        let group: Box<[ScreenId]> = words
            .0
            .iter()
            .map(|bytes| {
                if let Some(&id) = self.needles.index.get(bytes.as_ref()) {
                    id
                } else {
                    let id = ScreenId(self.needles.items.len());
                    self.needles.items.push(ByteBox(bytes.clone()));
                    let prev = self.needles.index.insert(bytes.clone(), id);
                    debug_assert!(
                        prev.is_none(),
                        "needle index must not overwrite an existing interned ScreenId"
                    );
                    id
                }
            })
            .collect();
        for existing in self.groups.iter() {
            if existing.as_ref() == group.as_ref() {
                return;
            }
        }
        self.groups.push(group);
    }
}

/// Mutable literal-and-regex screen sink bundling pack tables and clause screen ID buffers.
pub(super) struct ShapeScreenSink<'a> {
    /// Pack-wide literal needle interning table.
    pub(super) needles: &'a mut NeedleInterner,
    /// Per-clause literal screen groups buffer.
    pub(super) groups: &'a mut Vec<Box<[ScreenId]>>,
    /// Pack-wide regex/CI screen specification table.
    pub(super) regexes: &'a mut Vec<RegexScreenSpec>,
    /// Per-clause regex screen IDs buffer.
    pub(super) regex_ids: &'a mut Vec<ScreenId>,
}

impl ShapeScreenSink<'_> {
    /// Borrows the literal-screen projection of this sink.
    pub(super) fn literals(&mut self) -> LiteralScreenSink<'_> {
        LiteralScreenSink {
            needles: self.needles,
            groups: self.groups,
        }
    }

    /// Interns `spec` into `self.regexes` and records its deduplicated screen ID in `self.regex_ids`.
    pub(super) fn intern_regex_spec(&mut self, spec: RegexScreenSpec) {
        let id = self
            .regexes
            .iter()
            .position(|existing| *existing == spec)
            .map_or_else(
                || {
                    self.regexes.push(spec);
                    ScreenId(self.regexes.len() - 1)
                },
                ScreenId,
            );
        if !self.regex_ids.contains(&id) {
            self.regex_ids.push(id);
        }
    }

    /// Extracts local pre-parse literal and regex screens directly attached to `shape`.
    fn screen_shape_local(&mut self, shape: &CompiledShape, capabilities: ProviderCapabilities) {
        for set in &shape.source_one_of {
            self.literals().screen_words(WordSlice(set));
        }
        if let OpSpellingFilter::OneOf(set) = &shape.op_spellings {
            self.literals().screen_words(WordSlice(set));
        }
        facts::screen_shape_matches(&shape.matches, self);
        for ft in &shape.fact_tests {
            if ft.property == SyntaxProperty::BindingTarget
                && capabilities.binding_target_source == BindingTargetSource::Verbatim
                && capabilities.static_name_raw_bytes
                    == RawNameNormalization::VerbatimOrBackslashEscaped
            {
                facts::screen_binding_target_fact(ft, &mut self.literals());
            } else if ft.property == SyntaxProperty::StringDecoded
                && capabilities.string_decoded_source == StringDecodedSource::LocalSpan
            {
                facts::screen_string_decoded_fact(
                    ft,
                    capabilities.escape_introducers,
                    &mut self.literals(),
                );
            } else if ft.property == SyntaxProperty::StaticName
                && capabilities.static_name_raw_bytes
                    == RawNameNormalization::VerbatimOrBackslashEscaped
            {
                facts::screen_static_name_fact(ft, self);
            } else {
                // Other properties (including synthesized QualifiedName, alias-resolved StringDecoded,
                // normalized StaticName, or synthetic BindingTarget providers) do not yield sound raw-source screens.
            }
        }
    }

    /// Iteratively walks a compiled shape's positive edges and extracts pre-parse literal and regex screens.
    pub(super) fn screen_pushed_shape(
        &mut self,
        root: &CompiledShape,
        capabilities: ProviderCapabilities,
    ) {
        self.screen_shape_local(root, capabilities);
        let mut stack: Vec<&[CompiledEdge]> = Vec::with_capacity(8);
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
                self.screen_shape_local(&edge.target, capabilities);
                if !edge.target.edges.is_empty() {
                    stack.push(&edge.target.edges);
                }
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

/// Builds a case-sensitive 2-level SIMD Teddy + per-needle `Finder` multi-needle chunk.
fn build_chunk_exact(
    items: &[ChunkItem<'_>],
    sub_state_base: u32,
) -> Result<LiteralChunk, DirectCompileError> {
    let prep = prepare_chunk(items);
    let ac = CompiledMultiNeedle::build_standard_case_sensitive(&prep.pats)
        .ok()
        .ok_or(DirectCompileError::LiteralAutomaton)?;
    Ok(LiteralChunk {
        ac,
        sub_state_base,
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
    let chunks: Box<[CiLiteralChunk]> = items
        .chunks(CHUNK_SIZE)
        .map(build_chunk_ci)
        .collect::<Result<Box<[_]>, _>>()?;
    Ok(CiChunks {
        chunks,
        word_chunk: word_chunk.into_boxed_slice(),
    })
}

/// Returns [`Flag::Raised`] when `word` is an escape sentinel enabled by `introducers`.
const fn is_escape_sentinel(word: &[u8], introducers: EscapeIntroducers) -> Flag {
    match introducers {
        EscapeIntroducers::None => Flag::Lowered,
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
fn is_group_allowed_unscreened(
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

/// Static pack-level screening policy distinguishing fully screened vs unscreened packs.
pub(super) trait PackScreenPolicy {
    /// Whether `pat` should be demoted from AC chunks to a lazy `memmem` finder.
    fn is_short_common_lower(pat: &[u8]) -> Flag;

    /// Whether `group` is eligible to remain as a literal screen group.
    fn group_allowed(
        group: &[ScreenId],
        raw_needles: &[ByteBox],
        introducers: EscapeIntroducers,
    ) -> Flag;

    /// Maximum number of literal groups retained for clause `cidx`.
    fn clause_cap(cidx: usize, lazy_recovered: &FxHashSet<usize>) -> usize;
}

/// Policy for packs where every clause has a pre-parse or file screen.
pub(super) struct AllScreenedPack;

impl PackScreenPolicy for AllScreenedPack {
    fn is_short_common_lower(_: &[u8]) -> Flag {
        Flag::Lowered
    }

    fn group_allowed(_: &[ScreenId], _: &[ByteBox], _: EscapeIntroducers) -> Flag {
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
pub(super) struct UnscreenedPack;

impl PackScreenPolicy for UnscreenedPack {
    fn is_short_common_lower(pat: &[u8]) -> Flag {
        is_short_ascii_lowercase(pat)
    }

    fn group_allowed(
        group: &[ScreenId],
        raw_needles: &[ByteBox],
        introducers: EscapeIntroducers,
    ) -> Flag {
        is_group_allowed_unscreened(group, raw_needles, introducers)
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
        if P::group_allowed(group, raw_needles, introducers) == Flag::Lowered {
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

/// Partitions retained needles into sentinel flags, single-byte checks, lazy `memmem` finders, and 2-level SIMD Teddy chunks.
fn build_literal_screen_automaton<P>(
    kept_needles: &[Box<[u8]>],
    kept_lazy: &FxHashSet<usize>,
) -> Result<LiteralScreen, DirectCompileError>
where
    P: PackScreenPolicy,
{
    let cap = kept_needles.len();
    let mut single_bytes = Vec::with_capacity(cap);
    let mut finders = Vec::with_capacity(cap);
    let mut lanes = vec![LiteralLane::NonAscii; cap];
    let mut non_ascii = NonAsciiScreen::Absent;
    let mut primary = Vec::with_capacity(cap);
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
            primary.push(ChunkItem {
                bytes: ByteSliceRef(pat.as_ref()),
                id: ScreenId(idx),
            });
        }
    }
    primary.sort_unstable_by(cmp_chunk_item);
    let mut chunks = Vec::with_capacity(primary.len().div_ceil(CHUNK_SIZE));
    let mut sub_chunk_total = 0_usize;
    for slice in primary.chunks(CHUNK_SIZE) {
        let cidx_u16 = u16::try_from(chunks.len())
            .ok()
            .ok_or(DirectCompileError::LiteralAutomaton)?;
        let sub_base = u32::try_from(sub_chunk_total)
            .ok()
            .ok_or(DirectCompileError::LiteralAutomaton)?;
        let chunk = build_chunk_exact(slice, sub_base)?;
        for (local_idx, &id) in chunk.ids.iter().enumerate() {
            let local_u8 = u8::try_from(local_idx)
                .ok()
                .ok_or(DirectCompileError::LiteralAutomaton)?;
            if let Some(lane) = lanes.get_mut(id.0) {
                *lane = LiteralLane::Chunk {
                    chunk: cidx_u16,
                    local: local_u8,
                };
            }
        }
        sub_chunk_total += chunk.ac.sub_chunk_count();
        chunks.push(chunk);
    }
    Ok(LiteralScreen::Automaton {
        chunks: chunks.into_boxed_slice(),
        single_bytes: single_bytes.into_boxed_slice(),
        finders: finders.into_boxed_slice(),
        lanes: lanes.into_boxed_slice(),
        non_ascii,
        pattern_count: Count(kept_needles.len()),
        sub_chunk_count: Count(sub_chunk_total),
    })
}

/// Ranks, caps, and remaps clause literal groups into a compacted `LiteralScreen` under policy `P`.
pub(super) fn compact_literal_screen<P>(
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
        let cap = P::clause_cap(cidx, lazy_recovered);
        let picked =
            select_top_literal_groups::<P>(&clause.literal_groups, raw_needles, introducers, cap);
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
