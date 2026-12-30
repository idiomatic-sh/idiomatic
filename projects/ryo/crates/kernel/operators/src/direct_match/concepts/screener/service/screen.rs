//! Per-file guard, literal, regex, and admission merge screening stages for `ScreenerService`.

use super::super::types::{
    AsciiByteMask, ChunkIndex, ChunkScanState, DescendWordCount, HighByteMask, LitChunkState,
    LitIdIndex, LitIdRange, LiteralScreenIndex, LiteralTables, LocalNeedleIndex, RegexIdIndex,
    RegexIdRange, RegexTables, ScreenByteOffset, ScreenWorkerScratch, Verdict,
};
use super::ScreenerService;
use crate::direct_match::concepts::evaluator::interface::EvaluatorServicePort;
use crate::direct_match::concepts::program_ir::constants::{
    SC_DESCEND_UNKNOWN, SC_HAS_TOKEN_ROOT, SC_NEEDS_ANCESTORS, SC_NEEDS_CFG, SC_NEEDS_TOKENS,
};
use crate::direct_match::concepts::program_ir::schema::BaseAdmitState;
use crate::direct_match::concepts::screen_ir::schema::{
    ByteProfilePredicate, ChunkSlot, CiLiteralChunk, LiteralLane, LiteralScreen, RegexScreen,
    RegexScreenEntry, ScreenId,
};
use crate::direct_match::concepts::vm_ir::schema::{
    BitWord, ClauseId, DESCEND_BITS_EMPTY, DescendBits, SourceBytes,
};
use crate::direct_match::concepts::vm_search::schema::{
    CompiledMultiNeedle, MULTI_NEEDLE_SUB_WIDTH, MultiNeedleMatch,
};
use crate::direct_match::schema::{DirectProgram, FileContext};
use aho_corasick::packed::Searcher as PackedSearcher;
use instrumentation::Instruments;
use memchr::memmem::Finder;
use ryo_language::Flag;

/// Number of bits packed into one `BitWord`.
const WORD_BITS: usize = 64;
/// Bit shift converting an index into its 64-bit word index.
const WORD_SHIFT: u32 = 6;
/// Bit mask extracting a lane offset inside one 64-bit word.
const WORD_MASK: usize = 63;
/// High-water retain capacity for per-file screen scratch buffers.
const SCREEN_SCRATCH_RETAIN_CAP: usize = 256;
/// ASCII upper exclusive bound (`128`).
const ASCII_LIMIT: u8 = 128;

/// Find the leftmost match in `src` via chunk-level Teddy.
#[inline]
fn multi_find_first(ac: &CompiledMultiNeedle, src: SourceBytes<'_>) -> MultiNeedleMatch {
    match PackedSearcher::find(&ac.teddy, src.0) {
        Some(found) => MultiNeedleMatch::Found {
            pattern: found.pattern().as_usize(),
            resume_at: found.start(),
        },
        None => MultiNeedleMatch::Absent,
    }
}

/// Find the leftmost match within 8-needle sub-chunk `sub_idx` over `src`.
#[inline]
fn multi_find_sub_first(
    ac: &CompiledMultiNeedle,
    sub_idx: ChunkIndex,
    src: SourceBytes<'_>,
) -> MultiNeedleMatch {
    let Some(sub) = ac.sub_teddies.get(sub_idx.0) else {
        return MultiNeedleMatch::Absent;
    };
    match PackedSearcher::find(sub, src.0) {
        Some(found) => MultiNeedleMatch::Found {
            pattern: sub_idx.0 * MULTI_NEEDLE_SUB_WIDTH + found.pattern().as_usize(),
            resume_at: found.start(),
        },
        None => MultiNeedleMatch::Absent,
    }
}

/// Test whether local pattern `local_idx` occurs anywhere in `src` via SIMD `memmem`.
#[inline]
fn multi_pattern_matches(
    ac: &CompiledMultiNeedle,
    local_idx: LocalNeedleIndex,
    src: SourceBytes<'_>,
) -> Flag {
    if ac
        .finders
        .get(local_idx.0)
        .is_some_and(|finder| Finder::find(&finder.0, src.0).is_some())
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

impl<E: EvaluatorServicePort, I: Instruments> ScreenerService<E, I> {
    /// Evaluate file-path guards for all guard groups and return whether any clause remains admitted.
    pub(super) fn run_file_guards(
        &self,
        scratch: &mut ScreenWorkerScratch,
        program: &DirectProgram,
        file: FileContext<'_>,
    ) -> Flag {
        scratch.admitted.clear();
        scratch
            .admitted
            .resize(program.body.clauses.len(), Flag::Raised);
        for group in &program.body.file_guard_groups {
            let Some(rep) = program.body.clauses.get(group.representative.0) else {
                continue;
            };
            if self
                .eval
                .file_guards_hold(&rep.file_guards, &rep.file_or_groups, file)
                == Flag::Lowered
            {
                scratch.reject_clause_members(&group.members);
            }
        }
        if program.body.base_admit.any_unscreened == Flag::Raised
            || scratch.admitted.contains(&Flag::Raised)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

impl ScreenWorkerScratch {
    /// Lower admission flags for all members of a failed file-guard group.
    #[inline]
    fn reject_clause_members(&mut self, members: &[ClauseId]) {
        for &cid in members {
            if let Some(slot) = self.admitted.get_mut(cid.0) {
                *slot = Flag::Lowered;
            }
        }
    }

    /// Bitwise-OR `words` leading words of `src` into `self.file_descend`.
    #[inline]
    pub(super) fn or_file_descend(&mut self, src: &DescendBits, words: DescendWordCount) {
        for (dst_word, &src_word) in self.file_descend.0.iter_mut().zip(&src.0).take(words.0) {
            *dst_word |= src_word;
        }
    }

    /// Evaluate cached `present_bits` and combined `FileByteProfile` lanes for one literal disjunction group.
    #[inline]
    fn lit_group_fast_lanes(
        &mut self,
        src: SourceBytes<'_>,
        base: &BaseAdmitState,
        range: LitIdRange,
        tables: &LiteralTables<'_>,
    ) -> Flag {
        let Some(group_ids) = base.flat_lit_ids.get(range.start.0..range.end.0) else {
            return Flag::Lowered;
        };
        for &raw_id in group_ids {
            if let Ok(id) = usize::try_from(raw_id)
                && self
                    .present_bits
                    .get(id >> WORD_SHIFT)
                    .is_some_and(|word| (word.0 & (1_u64 << (id & WORD_MASK))) != 0)
            {
                return Flag::Raised;
            }
        }
        let mut ascii_mask = 0_u128;
        let mut high_mask = 0_u128;
        for &raw_id in group_ids {
            let Ok(id) = usize::try_from(raw_id) else {
                continue;
            };
            if let Some(LiteralLane::ByteProfile(pred)) = tables.lanes.get(id).copied() {
                match pred {
                    ByteProfilePredicate::Byte(byte) if byte < ASCII_LIMIT => {
                        ascii_mask |= 1_u128 << byte;
                    }
                    ByteProfilePredicate::Byte(byte) => {
                        high_mask |= 1_u128 << (byte - ASCII_LIMIT);
                    }
                    ByteProfilePredicate::NonAscii => {
                        high_mask = u128::MAX;
                    }
                }
            }
        }
        if ascii_mask != 0 || high_mask != 0 {
            return self.byte_profile.has_any_mask(
                src,
                AsciiByteMask(ascii_mask),
                HighByteMask(high_mask),
            );
        }
        Flag::Lowered
    }

    /// Mark one chunk pattern hit as checked and present in worker bitsets.
    #[inline]
    fn mark_chunk_pattern_present(&mut self, ids: &[ScreenId], pattern: LocalNeedleIndex) {
        if let Some(&hit_id) = ids.get(pattern.0) {
            let hw = hit_id.0 >> WORD_SHIFT;
            let hb = 1_u64 << (hit_id.0 & WORD_MASK);
            if let Some(word) = self.checked_bits.get_mut(hw) {
                word.0 |= hb;
            }
            if let Some(word) = self.present_bits.get_mut(hw) {
                word.0 |= hb;
            }
        }
    }

    /// Lazily evaluate one literal pattern `id` inside a 2-level SIMD Teddy + per-needle `Finder` chunk.
    #[inline]
    pub(super) fn check_chunk_literal(
        &mut self,
        src: SourceBytes<'_>,
        id: LiteralScreenIndex,
        cidx: ChunkIndex,
        local_idx: LocalNeedleIndex,
        tables: &LiteralTables<'_>,
    ) -> Flag {
        let word_idx = id.0 >> WORD_SHIFT;
        let bit = 1_u64 << (id.0 & WORD_MASK);
        if self
            .checked_bits
            .get(word_idx)
            .is_some_and(|word| (word.0 & bit) != 0)
        {
            let present = self
                .present_bits
                .get(word_idx)
                .is_some_and(|word| (word.0 & bit) != 0);
            return if present { Flag::Raised } else { Flag::Lowered };
        }
        let Some(chunk) = tables.chunks.get(cidx.0) else {
            return Flag::Lowered;
        };
        let chunk_start = match self.lit_chunk_state.get(cidx.0).copied() {
            Some(LitChunkState::AllAbsent) | None => return Flag::Lowered,
            Some(LitChunkState::HitAt(start)) => start.0,
            Some(LitChunkState::Unscanned) => match multi_find_first(&chunk.ac, src) {
                MultiNeedleMatch::Absent => {
                    if let Some(slot) = self.lit_chunk_state.get_mut(cidx.0) {
                        *slot = LitChunkState::AllAbsent;
                    }
                    return Flag::Lowered;
                }
                MultiNeedleMatch::Found { pattern, resume_at } => {
                    if let Some(slot) = self.lit_chunk_state.get_mut(cidx.0) {
                        *slot = LitChunkState::HitAt(ScreenByteOffset(resume_at));
                    }
                    self.mark_chunk_pattern_present(&chunk.ids, LocalNeedleIndex(pattern));
                    if pattern == local_idx.0 {
                        return Flag::Raised;
                    }
                    resume_at
                }
            },
        };
        let search_start = if !chunk.ac.sub_teddies.is_empty() {
            let sub_local = local_idx.0 / MULTI_NEEDLE_SUB_WIDTH;
            let Ok(sub_base) = usize::try_from(chunk.sub_state_base) else {
                return Flag::Lowered;
            };
            let sub_slot = sub_base + sub_local;
            match self.lit_sub_state.get(sub_slot).copied() {
                Some(LitChunkState::AllAbsent) | None => return Flag::Lowered,
                Some(LitChunkState::HitAt(start)) => start.0,
                Some(LitChunkState::Unscanned) => {
                    let Some(tail) = src.0.get(chunk_start..) else {
                        return Flag::Lowered;
                    };
                    match multi_find_sub_first(&chunk.ac, ChunkIndex(sub_local), SourceBytes(tail))
                    {
                        MultiNeedleMatch::Absent => {
                            if let Some(slot) = self.lit_sub_state.get_mut(sub_slot) {
                                *slot = LitChunkState::AllAbsent;
                            }
                            return Flag::Lowered;
                        }
                        MultiNeedleMatch::Found { pattern, resume_at } => {
                            let abs_start = chunk_start + resume_at;
                            if let Some(slot) = self.lit_sub_state.get_mut(sub_slot) {
                                *slot = LitChunkState::HitAt(ScreenByteOffset(abs_start));
                            }
                            self.mark_chunk_pattern_present(&chunk.ids, LocalNeedleIndex(pattern));
                            if pattern == local_idx.0 {
                                return Flag::Raised;
                            }
                            abs_start
                        }
                    }
                }
            }
        } else {
            chunk_start
        };
        let hit = match src.0.get(search_start..) {
            Some(tail) => multi_pattern_matches(&chunk.ac, local_idx, SourceBytes(tail)),
            None => Flag::Lowered,
        };
        if let Some(word) = self.checked_bits.get_mut(word_idx) {
            word.0 |= bit;
        }
        if hit == Flag::Raised
            && let Some(word) = self.present_bits.get_mut(word_idx)
        {
            word.0 |= bit;
        }
        hit
    }

    /// Evaluate fast byte-profile and lazy 2-level SIMD Teddy lanes for one literal disjunction group.
    #[inline]
    pub(super) fn lit_group_matches(
        &mut self,
        src: SourceBytes<'_>,
        base: &BaseAdmitState,
        range: LitIdRange,
        tables: &LiteralTables<'_>,
    ) -> Flag {
        if self.lit_group_fast_lanes(src, base, range, tables) == Flag::Raised {
            return Flag::Raised;
        }
        let Some(group_ids) = base.flat_lit_ids.get(range.start.0..range.end.0) else {
            return Flag::Lowered;
        };
        for &raw_id in group_ids {
            let Ok(id) = usize::try_from(raw_id) else {
                continue;
            };
            if let Some(LiteralLane::Chunk { chunk, local }) = tables.lanes.get(id).copied()
                && self.check_chunk_literal(
                    src,
                    LiteralScreenIndex(id),
                    ChunkIndex(usize::from(chunk)),
                    LocalNeedleIndex(usize::from(local)),
                    tables,
                ) == Flag::Raised
            {
                return Flag::Raised;
            }
        }
        Flag::Lowered
    }

    /// Lazily scan case-insensitive screen chunks to test whether any ID in `ids` appears in `src`.
    fn ci_ids_match(
        &mut self,
        src: SourceBytes<'_>,
        ids: &[ScreenId],
        ci_chunks: &[CiLiteralChunk],
        ci_word_chunk: &[ChunkSlot],
    ) -> Flag {
        for &wid in ids {
            if self
                .ci_present_bits
                .get(wid.0 >> WORD_SHIFT)
                .is_some_and(|word| (word.0 & (1_u64 << (wid.0 & WORD_MASK))) != 0)
            {
                return Flag::Raised;
            }
            if let Some(&ChunkSlot::At(cidx_u16)) = ci_word_chunk.get(wid.0) {
                let cidx = usize::from(cidx_u16);
                if self.ci_chunk_scanned.get(cidx) == Some(&ChunkScanState::Unscanned) {
                    if let Some(state) = self.ci_chunk_scanned.get_mut(cidx) {
                        *state = ChunkScanState::Scanned;
                    }
                    if let Some(chunk) = ci_chunks.get(cidx) {
                        self.scan_ci_chunk(chunk, src);
                    }
                    if self
                        .ci_present_bits
                        .get(wid.0 >> WORD_SHIFT)
                        .is_some_and(|word| (word.0 & (1_u64 << (wid.0 & WORD_MASK))) != 0)
                    {
                        return Flag::Raised;
                    }
                }
            }
        }
        Flag::Lowered
    }

    /// Check whether every regex pre-screen entry referenced by `range` matches `src`.
    fn regex_ids_all_match(
        &mut self,
        src: SourceBytes<'_>,
        base: &BaseAdmitState,
        range: RegexIdRange,
        tables: &RegexTables<'_>,
    ) -> Flag {
        let Some(ids) = base.flat_regex_ids.get(range.start.0..range.end.0) else {
            return Flag::Lowered;
        };
        for &raw_id in ids {
            let Ok(id) = usize::try_from(raw_id) else {
                return Flag::Lowered;
            };
            let Some(&cur) = self.regex_cache.get(id) else {
                return Flag::Lowered;
            };
            if cur != Verdict::Pending {
                if cur == Verdict::Missed {
                    return Flag::Lowered;
                }
                continue;
            }
            let matched = match tables.entries.get(id) {
                Some(RegexScreenEntry::CiAscii(ci_ids)) => {
                    self.ci_ids_match(src, ci_ids, tables.ci_chunks, tables.ci_word_chunk)
                        == Flag::Raised
                }
                Some(RegexScreenEntry::CiAsciiEscape(ci_ids)) => {
                    self.byte_profile.has_any_mask(
                        src,
                        AsciiByteMask(1_u128 << b'\\'),
                        HighByteMask(u128::MAX),
                    ) == Flag::Raised
                        || self.ci_ids_match(src, ci_ids, tables.ci_chunks, tables.ci_word_chunk)
                            == Flag::Raised
                }
                Some(re_entry) => {
                    self.byte_profile.regex_screen_matches(re_entry, src) == Flag::Raised
                }
                None => false,
            };
            if let Some(cell) = self.regex_cache.get_mut(id) {
                *cell = if matched {
                    Verdict::Matched
                } else {
                    Verdict::Missed
                };
            }
            if !matched {
                return Flag::Lowered;
            }
        }
        Flag::Raised
    }

    /// Return whether every literal disjunction group in `group_range` matches `src`.
    #[inline]
    fn lit_groups_all_match(
        &mut self,
        src: SourceBytes<'_>,
        base: &BaseAdmitState,
        group_range: LitIdRange,
        tables: &LiteralTables<'_>,
    ) -> Flag {
        let Some(groups) = base
            .flat_lit_groups
            .get(group_range.start.0..group_range.end.0)
        else {
            return Flag::Raised;
        };
        for &(id_start, id_len) in groups {
            let Ok(start_idx) = usize::try_from(id_start) else {
                return Flag::Lowered;
            };
            let range = LitIdRange {
                start: LitIdIndex(start_idx),
                end: LitIdIndex(start_idx + usize::from(id_len)),
            };
            if self.lit_group_matches(src, base, range, tables) == Flag::Lowered {
                return Flag::Lowered;
            }
        }
        Flag::Raised
    }

    /// Run lazy literal pre-screening over `src` and return whether regex screening is needed next.
    pub(super) fn run_literal_screen(
        &mut self,
        program: &DirectProgram,
        src: SourceBytes<'_>,
    ) -> Flag {
        self.byte_profile.reset();
        let mut tables = LiteralTables {
            chunks: &[],
            lanes: &[],
        };
        if let LiteralScreen::Automaton {
            chunks,
            lanes,
            pattern_count,
            sub_chunk_count,
        } = &program.body.literal_screen
        {
            let bit_words = pattern_count.0.div_ceil(WORD_BITS);
            self.present_bits.clear();
            self.present_bits
                .shrink_to(bit_words.max(SCREEN_SCRATCH_RETAIN_CAP));
            self.present_bits.resize(bit_words, BitWord(0));
            self.checked_bits.clear();
            self.checked_bits
                .shrink_to(bit_words.max(SCREEN_SCRATCH_RETAIN_CAP));
            self.checked_bits.resize(bit_words, BitWord(0));
            self.lit_chunk_state.clear();
            self.lit_chunk_state
                .shrink_to(chunks.len().max(SCREEN_SCRATCH_RETAIN_CAP));
            self.lit_chunk_state
                .resize(chunks.len(), LitChunkState::Unscanned);
            self.lit_sub_state.clear();
            self.lit_sub_state
                .shrink_to(sub_chunk_count.0.max(SCREEN_SCRATCH_RETAIN_CAP));
            self.lit_sub_state
                .resize(sub_chunk_count.0, LitChunkState::Unscanned);
            tables = LiteralTables { chunks, lanes };
        }
        let base = &program.body.base_admit;
        for entry in &base.flat_lit_clauses {
            let cidx = usize::from(entry.cid);
            if self.admitted.get(cidx) != Some(&Flag::Raised) {
                continue;
            }
            let Ok(gstart) = usize::try_from(entry.group_start) else {
                continue;
            };
            let group_range = LitIdRange {
                start: LitIdIndex(gstart),
                end: LitIdIndex(gstart + usize::from(entry.group_len)),
            };
            if self.lit_groups_all_match(src, base, group_range, &tables) == Flag::Lowered
                && let Some(slot) = self.admitted.get_mut(cidx)
            {
                *slot = Flag::Lowered;
            }
        }
        if base.flat_regex_clauses.is_empty() {
            Flag::Lowered
        } else {
            Flag::Raised
        }
    }

    /// Evaluate file-wide regex pre-screens against `src`, lowering rejected clauses in `self`.
    pub(super) fn run_regex_screen(&mut self, program: &DirectProgram, src: SourceBytes<'_>) {
        let RegexScreen::Patterns {
            entries,
            ci_chunks,
            ci_word_chunk,
            ci_word_count,
        } = &program.body.regex_screen
        else {
            return;
        };
        let ci_words = ci_word_count.0.div_ceil(WORD_BITS);
        self.regex_cache.clear();
        self.regex_cache
            .shrink_to(entries.len().max(SCREEN_SCRATCH_RETAIN_CAP));
        self.regex_cache.resize(entries.len(), Verdict::Pending);
        self.ci_present_bits.clear();
        self.ci_present_bits
            .shrink_to(ci_words.max(SCREEN_SCRATCH_RETAIN_CAP));
        self.ci_present_bits.resize(ci_words, BitWord(0));
        self.ci_chunk_scanned.clear();
        self.ci_chunk_scanned
            .shrink_to(ci_chunks.len().max(SCREEN_SCRATCH_RETAIN_CAP));
        self.ci_chunk_scanned
            .resize(ci_chunks.len(), ChunkScanState::Unscanned);
        let tables = RegexTables {
            entries,
            ci_chunks,
            ci_word_chunk,
        };
        let base = &program.body.base_admit;
        for entry in &base.flat_regex_clauses {
            let cidx = usize::from(entry.cid);
            if self.admitted.get(cidx) != Some(&Flag::Raised) {
                continue;
            }
            let Ok(rstart) = usize::try_from(entry.id_start) else {
                continue;
            };
            let range = RegexIdRange {
                start: RegexIdIndex(rstart),
                end: RegexIdIndex(rstart + usize::from(entry.id_len)),
            };
            if self.regex_ids_all_match(src, base, range, &tables) == Flag::Lowered
                && let Some(slot) = self.admitted.get_mut(cidx)
            {
                *slot = Flag::Lowered;
            }
        }
    }

    /// Merge admitted emit and exclude clauses into file-level descent and parser-demand flags.
    pub(super) fn run_admit_merge(&mut self, program: &DirectProgram) -> Flag {
        let base = &program.body.base_admit;
        self.rule_has_emit.clear();
        self.rule_has_emit
            .shrink_to(base.base_rule_has_emit.len().max(SCREEN_SCRATCH_RETAIN_CAP));
        self.rule_has_emit
            .extend_from_slice(&base.base_rule_has_emit);
        self.admitted_bits.clear();
        self.admitted_bits
            .shrink_to(base.admitted_bits.len().max(SCREEN_SCRATCH_RETAIN_CAP));
        self.admitted_bits.extend_from_slice(&base.admitted_bits);
        self.file_descend = base.descend_bits;
        self.descend_unknown = base.descend_unknown;
        self.has_token_roots = base.has_token_roots;
        self.needs_tokens = base.needs_tokens;
        self.needs_cfg = base.needs_cfg;
        self.file_needs_ancestors = base.needs_ancestors;
        let mut any = base.any_unscreened;
        let descend_words = DescendWordCount(base.descend_words);
        for meta in &base.emit_screened_meta {
            let cidx = usize::from(meta.cid);
            if self.admitted.get(cidx) != Some(&Flag::Raised) {
                continue;
            }
            if let Some(slot) = self.rule_has_emit.get_mut(usize::from(meta.rule)) {
                *slot = Flag::Raised;
            }
            any = Flag::Raised;
            if let Some(word) = self.admitted_bits.get_mut(cidx >> WORD_SHIFT) {
                word.0 |= 1_u64 << (cidx & WORD_MASK);
            }
            if let Some(pool_bits) = base.descend_pool.get(usize::from(meta.descend_idx)) {
                self.or_file_descend(pool_bits, descend_words);
            }
            if (meta.flags & SC_DESCEND_UNKNOWN) != 0 {
                self.descend_unknown = Flag::Raised;
            }
            if (meta.flags & SC_HAS_TOKEN_ROOT) != 0 {
                self.has_token_roots = Flag::Raised;
            }
            if (meta.flags & SC_NEEDS_TOKENS) != 0 {
                self.needs_tokens = Flag::Raised;
            }
            if (meta.flags & SC_NEEDS_CFG) != 0 {
                self.needs_cfg = Flag::Raised;
            }
            if (meta.flags & SC_NEEDS_ANCESTORS) != 0 {
                self.file_needs_ancestors = Flag::Raised;
            }
        }
        for meta in &base.exclude_screened_meta {
            let cidx = usize::from(meta.cid);
            if self.admitted.get(cidx) != Some(&Flag::Raised) {
                continue;
            }
            match self.rule_has_emit.get(usize::from(meta.rule)) {
                Some(&Flag::Raised) => {
                    if (meta.flags & SC_NEEDS_TOKENS) != 0 {
                        self.needs_tokens = Flag::Raised;
                    }
                    if (meta.flags & SC_NEEDS_CFG) != 0 {
                        self.needs_cfg = Flag::Raised;
                    }
                }
                Some(&Flag::Lowered) | None => {
                    if let Some(slot) = self.admitted.get_mut(cidx) {
                        *slot = Flag::Lowered;
                    }
                }
            }
        }
        any
    }

    /// Reset per-file screen flags when file guards reject every clause.
    pub(super) fn clear_screen_state(&mut self, program: &DirectProgram) {
        self.admitted_bits.clear();
        self.admitted_bits.shrink_to(
            program
                .body
                .base_admit
                .admitted_bits
                .len()
                .max(SCREEN_SCRATCH_RETAIN_CAP),
        );
        self.admitted_bits
            .resize(program.body.base_admit.admitted_bits.len(), BitWord(0));
        self.file_descend = DESCEND_BITS_EMPTY;
        self.descend_unknown = Flag::Lowered;
        self.has_token_roots = Flag::Lowered;
        self.needs_tokens = Flag::Lowered;
        self.needs_cfg = Flag::Lowered;
        self.file_needs_ancestors = Flag::Lowered;
    }
}
