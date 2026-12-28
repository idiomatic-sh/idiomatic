//! Per-file guard, literal, regex, and admission merge screening stages for `ScreenerService`.

use super::bytes;
use crate::direct_match::concepts::evaluator::interface::EvaluatorServicePort;
use crate::direct_match::concepts::screener::types::{
    ChunkScanState, LitChunkState, ScreenWorkerScratch, Verdict,
};
use crate::direct_match::concepts::vm_ir::search::{MULTI_NEEDLE_SUB_WIDTH, MultiNeedleMatch};
use crate::direct_match::schema::internal::{
    ByteProfilePredicate, ChunkSlot, CiLiteralChunk, LiteralChunk, LiteralLane, LiteralScreen,
    RegexScreen, RegexScreenEntry, SC_DESCEND_UNKNOWN, SC_HAS_TOKEN_ROOT, SC_NEEDS_ANCESTORS,
    SC_NEEDS_CFG, SC_NEEDS_TOKENS, ScreenId,
};
use crate::direct_match::schema::{BitWord, DescendBits, DirectProgram, FileContext, SourceBytes};
use ryo_language::Flag;

/// Borrowed slices of `LiteralScreen::Automaton` for lazy per-group evaluation.
struct LiteralTables<'a> {
    /// Length-tiered multi-needle SIMD Teddy chunks scanned lazily at most once per file.
    chunks: &'a [LiteralChunk],
    /// Dense per-`ScreenId` execution lane dispatch table (`Chunk` or `ByteProfile`).
    lanes: &'a [LiteralLane],
}

/// Borrowed tables of `RegexScreen::Patterns` for lazy per-clause evaluation.
struct RegexTables<'a> {
    /// Per-`ScreenId` regex screen entries.
    entries: &'a [RegexScreenEntry],
    /// Lazy case-insensitive multi-needle chunks.
    ci_chunks: &'a [CiLiteralChunk],
    /// Map from CI word ordinal to owning chunk index.
    ci_word_chunk: &'a [ChunkSlot],
}

/// Cohesive per-file screening runner pairing worker scratch with the borrowed source slice.
struct ScreenRunner<'a> {
    /// Reusable per-worker screening buffers.
    scratch: &'a mut ScreenWorkerScratch,
    /// Borrowed source bytes for the file currently being screened.
    src: SourceBytes<'a>,
}

impl ScreenRunner<'_> {
    /// Evaluate cached `present_bits` and combined `FileByteProfile` lanes for one literal disjunction group.
    #[inline]
    fn lit_group_fast_lanes(&mut self, group_ids: &[u32], tables: &LiteralTables<'_>) -> Flag {
        for &raw_id in group_ids {
            if let Ok(id) = usize::try_from(raw_id)
                && self
                    .scratch
                    .present_bits
                    .get(id >> 6_u32)
                    .is_some_and(|word| (word.0 & (1_u64 << (id & 63))) != 0)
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
                    ByteProfilePredicate::Byte(byte) if byte < 128 => {
                        ascii_mask |= 1_u128 << byte;
                    }
                    ByteProfilePredicate::Byte(byte) => {
                        high_mask |= 1_u128 << (byte - 128);
                    }
                    ByteProfilePredicate::NonAscii => {
                        high_mask = u128::MAX;
                    }
                }
            }
        }
        if ascii_mask != 0 || high_mask != 0 {
            return bytes::ByteProfileScanner {
                profile: &mut self.scratch.byte_profile,
                src: self.src,
            }
            .has_any_mask(ascii_mask, high_mask);
        }
        Flag::Lowered
    }

    /// Record a resolved literal pattern `id` as checked and (when `matched`) present.
    #[inline]
    fn mark_literal_resolved(&mut self, id: usize, matched: Flag) {
        let word_idx = id >> 6_u32;
        let bit = 1_u64 << (id & 63);
        if let Some(word) = self.scratch.checked_bits.get_mut(word_idx) {
            word.0 |= bit;
        }
        if matched == Flag::Raised
            && let Some(word) = self.scratch.present_bits.get_mut(word_idx)
        {
            word.0 |= bit;
        }
    }

    /// Lazily evaluate one literal pattern `id` inside a 2-level SIMD Teddy + per-needle `Finder` chunk.
    #[inline]
    fn check_chunk_literal(
        &mut self,
        id: usize,
        cidx: usize,
        local_idx: usize,
        tables: &LiteralTables<'_>,
    ) -> Flag {
        if self
            .scratch
            .checked_bits
            .get(id >> 6_u32)
            .is_some_and(|word| (word.0 & (1_u64 << (id & 63))) != 0)
        {
            return if self
                .scratch
                .present_bits
                .get(id >> 6_u32)
                .is_some_and(|word| (word.0 & (1_u64 << (id & 63))) != 0)
            {
                Flag::Raised
            } else {
                Flag::Lowered
            };
        }
        let Some(chunk) = tables.chunks.get(cidx) else {
            return Flag::Lowered;
        };
        let chunk_start = match self.scratch.lit_chunk_state.get(cidx).copied() {
            Some(LitChunkState::AllAbsent) | None => return Flag::Lowered,
            Some(LitChunkState::HitAt(start)) => start,
            Some(LitChunkState::Unscanned) => match chunk.ac.find_first(self.src.0) {
                MultiNeedleMatch::Absent => {
                    if let Some(slot) = self.scratch.lit_chunk_state.get_mut(cidx) {
                        *slot = LitChunkState::AllAbsent;
                    }
                    return Flag::Lowered;
                }
                MultiNeedleMatch::Found { pattern, resume_at } => {
                    if let Some(slot) = self.scratch.lit_chunk_state.get_mut(cidx) {
                        *slot = LitChunkState::HitAt(resume_at);
                    }
                    if let Some(&hit_id) = chunk.ids.get(pattern) {
                        self.mark_literal_resolved(hit_id.0, Flag::Raised);
                    }
                    if pattern == local_idx {
                        return Flag::Raised;
                    }
                    resume_at
                }
            },
        };
        let search_start = if chunk.ac.sub_chunk_count() > 0 {
            let sub_local = local_idx / MULTI_NEEDLE_SUB_WIDTH;
            let Ok(sub_base) = usize::try_from(chunk.sub_state_base) else {
                return Flag::Lowered;
            };
            let sub_slot = sub_base + sub_local;
            match self.scratch.lit_sub_state.get(sub_slot).copied() {
                Some(LitChunkState::AllAbsent) | None => return Flag::Lowered,
                Some(LitChunkState::HitAt(start)) => start,
                Some(LitChunkState::Unscanned) => {
                    let Some(tail) = self.src.0.get(chunk_start..) else {
                        return Flag::Lowered;
                    };
                    match chunk.ac.find_sub_first(sub_local, tail) {
                        MultiNeedleMatch::Absent => {
                            if let Some(slot) = self.scratch.lit_sub_state.get_mut(sub_slot) {
                                *slot = LitChunkState::AllAbsent;
                            }
                            return Flag::Lowered;
                        }
                        MultiNeedleMatch::Found { pattern, resume_at } => {
                            let abs_start = chunk_start + resume_at;
                            if let Some(slot) = self.scratch.lit_sub_state.get_mut(sub_slot) {
                                *slot = LitChunkState::HitAt(abs_start);
                            }
                            if let Some(&hit_id) = chunk.ids.get(pattern) {
                                self.mark_literal_resolved(hit_id.0, Flag::Raised);
                            }
                            if pattern == local_idx {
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
        let hit = self
            .src
            .0
            .get(search_start..)
            .map_or(Flag::Lowered, |tail| {
                chunk.ac.pattern_matches(local_idx, tail)
            });
        self.mark_literal_resolved(id, hit);
        hit
    }

    /// Evaluate lazy 2-level SIMD Teddy chunks for one literal disjunction group.
    #[inline]
    fn lit_group_slow_lanes(&mut self, group_ids: &[u32], tables: &LiteralTables<'_>) -> Flag {
        for &raw_id in group_ids {
            let Ok(id) = usize::try_from(raw_id) else {
                continue;
            };
            if let Some(LiteralLane::Chunk { chunk, local }) = tables.lanes.get(id).copied()
                && self.check_chunk_literal(id, usize::from(chunk), usize::from(local), tables)
                    == Flag::Raised
            {
                return Flag::Raised;
            }
        }
        Flag::Lowered
    }

    /// Check whether every literal disjunction group for one clause is satisfied.
    #[inline]
    fn lit_groups_all_match(
        &mut self,
        groups: &[(u32, u16)],
        flat_lit_ids: &[u32],
        tables: &LiteralTables<'_>,
    ) -> Flag {
        for &(id_start, id_len) in groups {
            let Ok(start_idx) = usize::try_from(id_start) else {
                return Flag::Lowered;
            };
            let end_idx = start_idx + usize::from(id_len);
            let Some(group_ids) = flat_lit_ids.get(start_idx..end_idx) else {
                return Flag::Lowered;
            };
            if self.lit_group_fast_lanes(group_ids, tables) == Flag::Lowered
                && self.lit_group_slow_lanes(group_ids, tables) == Flag::Lowered
            {
                return Flag::Lowered;
            }
        }
        Flag::Raised
    }

    /// Lazily scan case-insensitive screen chunks to test whether any ID in `ids` appears in `self.src`.
    fn ci_ids_match(
        &mut self,
        ids: &[ScreenId],
        ci_chunks: &[CiLiteralChunk],
        ci_word_chunk: &[ChunkSlot],
    ) -> Flag {
        for &wid in ids {
            if self
                .scratch
                .ci_present_bits
                .get(wid.0 >> 6_u32)
                .is_some_and(|word| (word.0 & (1_u64 << (wid.0 & 63))) != 0)
            {
                return Flag::Raised;
            }
            if let Some(&ChunkSlot::At(cidx_u16)) = ci_word_chunk.get(wid.0) {
                let cidx = usize::from(cidx_u16);
                if self.scratch.ci_chunk_scanned.get(cidx) == Some(&ChunkScanState::Unscanned) {
                    if let Some(state) = self.scratch.ci_chunk_scanned.get_mut(cidx) {
                        *state = ChunkScanState::Scanned;
                    }
                    if let Some(chunk) = ci_chunks.get(cidx) {
                        bytes::scan_ci_chunk(chunk, self.src, &mut self.scratch.ci_present_bits);
                    }
                    if self
                        .scratch
                        .ci_present_bits
                        .get(wid.0 >> 6_u32)
                        .is_some_and(|word| (word.0 & (1_u64 << (wid.0 & 63))) != 0)
                    {
                        return Flag::Raised;
                    }
                }
            }
        }
        Flag::Lowered
    }

    /// Check whether every regex pre-screen entry referenced by `ids` matches `self.src`.
    fn regex_ids_all_match(&mut self, ids: &[u32], tables: &RegexTables<'_>) -> Flag {
        for &raw_id in ids {
            let Ok(id) = usize::try_from(raw_id) else {
                return Flag::Lowered;
            };
            let Some(&cur) = self.scratch.regex_cache.get(id) else {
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
                    self.ci_ids_match(ci_ids, tables.ci_chunks, tables.ci_word_chunk)
                        == Flag::Raised
                }
                Some(RegexScreenEntry::CiAsciiEscape(ci_ids)) => {
                    bytes::ByteProfileScanner {
                        profile: &mut self.scratch.byte_profile,
                        src: self.src,
                    }
                    .has_any_mask(1_u128 << b'\\', u128::MAX)
                        == Flag::Raised
                        || self.ci_ids_match(ci_ids, tables.ci_chunks, tables.ci_word_chunk)
                            == Flag::Raised
                }
                Some(re_entry) => {
                    bytes::regex_screen_matches(re_entry, self.src, &mut self.scratch.byte_profile)
                        == Flag::Raised
                }
                None => false,
            };
            if let Some(cell) = self.scratch.regex_cache.get_mut(id) {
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
}

/// Bitwise-OR `words` leading words of `src` into `dst`.
#[inline]
pub(super) fn or_descend_bits(dst: &mut DescendBits, src: &DescendBits, words: usize) {
    for (dst_word, &src_word) in dst.0.iter_mut().zip(&src.0).take(words) {
        *dst_word |= src_word;
    }
}

/// Evaluate file-path guards for all guard groups and return whether any clause remains admitted.
pub(super) fn run_file_guards<E>(
    eval: &E,
    scratch: &mut ScreenWorkerScratch,
    program: &DirectProgram,
    file: FileContext<'_>,
) -> Flag
where
    E: EvaluatorServicePort,
{
    scratch.admitted.clear();
    scratch
        .admitted
        .resize(program.body.clauses.len(), Flag::Raised);
    for group in &program.body.file_guard_groups {
        let Some(rep) = program.body.clauses.get(group.representative.0) else {
            continue;
        };
        if eval.file_guards_hold(&rep.file_guards, &rep.file_or_groups, file) == Flag::Lowered {
            for &cid in &group.members {
                if let Some(slot) = scratch.admitted.get_mut(cid.0) {
                    *slot = Flag::Lowered;
                }
            }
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

/// Run lazy literal pre-screening over `src` and return whether regex screening is needed next.
pub(super) fn run_literal_screen(
    scratch: &mut ScreenWorkerScratch,
    program: &DirectProgram,
    src: SourceBytes<'_>,
) -> Flag {
    bytes::reset_byte_profile(&mut scratch.byte_profile, program.body.has_min_line_len);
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
        let bit_words = pattern_count.0.div_ceil(64);
        scratch.present_bits.clear();
        scratch.present_bits.resize(bit_words, BitWord(0));
        scratch.checked_bits.clear();
        scratch.checked_bits.resize(bit_words, BitWord(0));
        scratch.lit_chunk_state.clear();
        scratch
            .lit_chunk_state
            .resize(chunks.len(), LitChunkState::Unscanned);
        scratch.lit_sub_state.clear();
        scratch
            .lit_sub_state
            .resize(sub_chunk_count.0, LitChunkState::Unscanned);
        tables = LiteralTables { chunks, lanes };
    }
    let base = &program.body.base_admit;
    let mut runner = ScreenRunner { scratch, src };
    for entry in &base.flat_lit_clauses {
        let cidx = usize::from(entry.cid);
        if runner.scratch.admitted.get(cidx) != Some(&Flag::Raised) {
            continue;
        }
        let Ok(gstart) = usize::try_from(entry.group_start) else {
            continue;
        };
        let gend = gstart + usize::from(entry.group_len);
        let Some(groups) = base.flat_lit_groups.get(gstart..gend) else {
            continue;
        };
        let lit_ok = runner.lit_groups_all_match(groups, &base.flat_lit_ids, &tables);
        if lit_ok == Flag::Lowered
            && let Some(slot) = runner.scratch.admitted.get_mut(cidx)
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

/// Evaluate file-wide regex pre-screens against `src`, lowering rejected clauses in `scratch`.
pub(super) fn run_regex_screen(
    scratch: &mut ScreenWorkerScratch,
    program: &DirectProgram,
    src: SourceBytes<'_>,
) {
    let RegexScreen::Patterns {
        entries,
        ci_chunks,
        ci_word_chunk,
        ci_word_count,
    } = &program.body.regex_screen
    else {
        return;
    };
    scratch.regex_cache.clear();
    scratch.regex_cache.resize(entries.len(), Verdict::Pending);
    scratch.ci_present_bits.clear();
    scratch
        .ci_present_bits
        .resize(ci_word_count.0.div_ceil(64), BitWord(0));
    scratch.ci_chunk_scanned.clear();
    scratch
        .ci_chunk_scanned
        .resize(ci_chunks.len(), ChunkScanState::Unscanned);
    let tables = RegexTables {
        entries,
        ci_chunks,
        ci_word_chunk,
    };
    let base = &program.body.base_admit;
    let mut runner = ScreenRunner { scratch, src };
    for entry in &base.flat_regex_clauses {
        let cidx = usize::from(entry.cid);
        if runner.scratch.admitted.get(cidx) != Some(&Flag::Raised) {
            continue;
        }
        let Ok(rstart) = usize::try_from(entry.id_start) else {
            continue;
        };
        let rend = rstart + usize::from(entry.id_len);
        let Some(ids) = base.flat_regex_ids.get(rstart..rend) else {
            continue;
        };
        if runner.regex_ids_all_match(ids, &tables) == Flag::Lowered
            && let Some(slot) = runner.scratch.admitted.get_mut(cidx)
        {
            *slot = Flag::Lowered;
        }
    }
}

/// Merge admitted emit and exclude clauses into file-level descent and parser-demand flags.
pub(super) fn run_admit_merge(scratch: &mut ScreenWorkerScratch, program: &DirectProgram) -> Flag {
    let base = &program.body.base_admit;
    scratch.rule_has_emit.clear();
    scratch
        .rule_has_emit
        .extend_from_slice(&base.base_rule_has_emit);
    scratch.admitted_bits.clear();
    scratch.admitted_bits.extend_from_slice(&base.admitted_bits);
    scratch.file_descend = base.descend_bits;
    scratch.descend_unknown = base.descend_unknown;
    scratch.has_token_roots = base.has_token_roots;
    scratch.needs_tokens = base.needs_tokens;
    scratch.needs_cfg = base.needs_cfg;
    scratch.file_needs_ancestors = base.needs_ancestors;
    let mut any = base.any_unscreened;
    let descend_words = base.descend_words;
    for meta in &base.emit_screened_meta {
        let cidx = usize::from(meta.cid);
        if scratch.admitted.get(cidx) != Some(&Flag::Raised) {
            continue;
        }
        if let Some(slot) = scratch.rule_has_emit.get_mut(usize::from(meta.rule)) {
            *slot = Flag::Raised;
        }
        any = Flag::Raised;
        if let Some(word) = scratch.admitted_bits.get_mut(cidx >> 6_u32) {
            word.0 |= 1_u64 << (cidx & 63);
        }
        if let Some(pool_bits) = base.descend_pool.get(usize::from(meta.descend_idx)) {
            or_descend_bits(&mut scratch.file_descend, pool_bits, descend_words);
        }
        if (meta.flags & SC_DESCEND_UNKNOWN) != 0 {
            scratch.descend_unknown = Flag::Raised;
        }
        if (meta.flags & SC_HAS_TOKEN_ROOT) != 0 {
            scratch.has_token_roots = Flag::Raised;
        }
        if (meta.flags & SC_NEEDS_TOKENS) != 0 {
            scratch.needs_tokens = Flag::Raised;
        }
        if (meta.flags & SC_NEEDS_CFG) != 0 {
            scratch.needs_cfg = Flag::Raised;
        }
        if (meta.flags & SC_NEEDS_ANCESTORS) != 0 {
            scratch.file_needs_ancestors = Flag::Raised;
        }
    }
    for meta in &base.exclude_screened_meta {
        let cidx = usize::from(meta.cid);
        if scratch.admitted.get(cidx) != Some(&Flag::Raised) {
            continue;
        }
        match scratch.rule_has_emit.get(usize::from(meta.rule)) {
            Some(&Flag::Raised) => {
                if (meta.flags & SC_NEEDS_TOKENS) != 0 {
                    scratch.needs_tokens = Flag::Raised;
                }
                if (meta.flags & SC_NEEDS_CFG) != 0 {
                    scratch.needs_cfg = Flag::Raised;
                }
            }
            Some(&Flag::Lowered) | None => {
                if let Some(slot) = scratch.admitted.get_mut(cidx) {
                    *slot = Flag::Lowered;
                }
            }
        }
    }
    any
}

/// Reset per-file screen flags when file guards reject every clause.
pub(super) fn clear_screen_state(scratch: &mut ScreenWorkerScratch, program: &DirectProgram) {
    scratch.admitted_bits.clear();
    scratch
        .admitted_bits
        .resize(program.body.base_admit.admitted_bits.len(), BitWord(0));
    scratch.file_descend = DescendBits::empty();
    scratch.descend_unknown = Flag::Lowered;
    scratch.has_token_roots = Flag::Lowered;
    scratch.needs_tokens = Flag::Lowered;
    scratch.needs_cfg = Flag::Lowered;
    scratch.file_needs_ancestors = Flag::Lowered;
}
