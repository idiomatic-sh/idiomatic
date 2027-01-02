//! Per-file guard, single-level literal, 2-variant regex, and admission merge screening stages.

use super::super::types::{
    ByteGuardState, ChunkIndex, DescendWordCount, LitChunkState, LitIdIndex, LitIdRange,
    LiteralScreenIndex, LiteralTables, LocalNeedleIndex, RawBitMask, RegexIdIndex, RegexIdRange,
    ScreenByteOffset, ScreenWorkerScratch, Verdict, WordIndex,
};
use super::ScreenerService;
use crate::direct_match::concepts::evaluator::interface::EvaluatorServicePort;
use crate::direct_match::concepts::program_ir::constants::{
    SC_DESCEND_UNKNOWN, SC_HAS_TOKEN_ROOT, SC_NEEDS_ANCESTORS, SC_NEEDS_CFG, SC_NEEDS_TOKENS,
};
use crate::direct_match::concepts::program_ir::schema::BaseAdmitState;
use crate::direct_match::concepts::screen_ir::schema::{
    LiteralLane, LiteralScreen, RegexByteGuard, RegexScreen, RegexScreenEntry,
};
use crate::direct_match::concepts::vm_ir::schema::{
    BitWord, ClauseId, DESCEND_BITS_EMPTY, DescendBits, SourceBytes,
};
use crate::direct_match::schema::{DirectProgram, FileContext};
use aho_corasick::packed::Searcher as PackedSearcher;
use instrumentation::Instruments;
use memchr::memmem::Finder;
use ryo_language::{Count, Flag};

/// Number of bits packed into one `BitWord`.
const WORD_BITS: usize = 64;
/// Bit shift converting an index into its 64-bit word index.
const WORD_SHIFT: u32 = 6;
/// Bit mask extracting a lane offset inside one 64-bit word.
const WORD_MASK: usize = 63;
/// High-water retain capacity for per-file screen scratch buffers.
const SCREEN_SCRATCH_RETAIN_CAP: usize = 256;

/// Carry-free 8-byte SWAR scan testing whether `src` has any non-ASCII byte (`>= 0x80`) or rare
/// control byte (`< 0x20` excluding `\t`, `\n`, `\r`).
#[inline]
fn scan_non_printable_or_non_ascii(src: SourceBytes<'_>) -> Flag {
    const HIGH: u64 = 0x8080_8080_8080_8080;
    const PRINT: u64 = 0x6060_6060_6060_6060;
    const LOW5: u64 = 0x1F1F_1F1F_1F1F_1F1F;
    const BIAS: u64 = 0x7F7F_7F7F_7F7F_7F7F;
    const LF: u64 = 0x0A0A_0A0A_0A0A_0A0A;
    const TAB: u64 = 0x0909_0909_0909_0909;
    const CR: u64 = 0x0D0D_0D0D_0D0D_0D0D;
    let (chunks, tail) = src.0.as_chunks::<8>();
    for &chunk in chunks {
        let raw = u64::from_le_bytes(chunk);
        let high = raw & HIGH;
        let lt20 = !((raw & PRINT) + PRINT) & !raw & HIGH;
        let lo5 = raw & LOW5;
        let rare = lt20 & ((lo5 ^ LF) + BIAS) & ((lo5 ^ TAB) + BIAS) & ((lo5 ^ CR) + BIAS);
        if (high | rare) != 0 {
            return Flag::Raised;
        }
    }
    for &byte in tail {
        if byte >= 0x80 || (byte < 0x20 && !matches!(byte, b'\t' | b'\n' | b'\r')) {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Test whether `src` contains any line of at least `min_len` bytes via SIMD `memchr_iter(b'\n')`.
#[inline]
fn has_line_at_least(src: SourceBytes<'_>, min_len: Count) -> Flag {
    if src.0.len() < min_len.0 {
        return Flag::Lowered;
    }
    let mut start = 0_usize;
    for nl in memchr::memchr_iter(b'\n', src.0) {
        if nl - start >= min_len.0 {
            return Flag::Raised;
        }
        start = nl + 1;
    }
    if src.0.len() - start >= min_len.0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

impl<E: EvaluatorServicePort, I: Instruments> ScreenerService<E, I> {
    /// Evaluate file-path guards for all guard groups and return whether any emit clause survives.
    pub(super) fn run_file_guards(
        &self,
        scratch: &mut ScreenWorkerScratch,
        program: &DirectProgram,
        file: FileContext<'_>,
    ) -> Flag {
        let clause_count = program.body.clauses.len();
        let word_count = program.body.base_admit.emit_clause_bits.len();
        let admit_retain = word_count.max(SCREEN_SCRATCH_RETAIN_CAP);
        scratch.admitted_bits.clear();
        if scratch.admitted_bits.capacity() > admit_retain.saturating_mul(2) {
            scratch.admitted_bits.shrink_to(admit_retain);
        }
        scratch.admitted_bits.resize(word_count, BitWord(u64::MAX));
        let rem = clause_count & WORD_MASK;
        if rem != 0
            && let Some(last) = scratch.admitted_bits.last_mut()
        {
            last.0 = (1_u64 << rem) - 1;
        }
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
        if program.body.base_admit.any_unscreened == Flag::Raised {
            return Flag::Raised;
        }
        for (admit, &emit_mask) in scratch
            .admitted_bits
            .iter()
            .zip(&program.body.base_admit.emit_clause_bits)
        {
            if (admit.0 & emit_mask) != 0 {
                return Flag::Raised;
            }
        }
        Flag::Lowered
    }
}

impl ScreenWorkerScratch {
    /// Clear admission bits for all members of a failed file-guard group.
    #[inline]
    fn reject_clause_members(&mut self, members: &[ClauseId]) {
        for &cid in members {
            if let Some(word) = self.admitted_bits.get_mut(cid.0 >> WORD_SHIFT) {
                word.0 &= !(1_u64 << (cid.0 & WORD_MASK));
            }
        }
    }

    /// Clear clause `cid`'s bit in `admitted_bits`.
    #[inline]
    pub(super) fn clear_admitted_bit(&mut self, cid: ClauseId) {
        if let Some(word) = self.admitted_bits.get_mut(cid.0 >> WORD_SHIFT) {
            word.0 &= !(1_u64 << (cid.0 & WORD_MASK));
        }
    }

    /// Bitwise-OR `words` leading words of `src` into `self.file_descend`.
    #[inline]
    pub(super) fn or_file_descend(&mut self, src: &DescendBits, words: DescendWordCount) {
        for (dst_word, &src_word) in self.file_descend.0.iter_mut().zip(&src.0).take(words.0) {
            *dst_word |= src_word;
        }
    }

    /// Lazily evaluate one literal pattern `id` across single-byte, non-ASCII, or single-level Teddy lanes.
    #[inline]
    fn check_literal(
        &mut self,
        src: SourceBytes<'_>,
        id: LiteralScreenIndex,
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
        let Some(lane) = tables.lanes.get(id.0).copied() else {
            return Flag::Lowered;
        };
        let hit = match lane {
            LiteralLane::Byte(byte) => {
                if memchr::memchr(byte, src.0).is_some() {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            LiteralLane::NonAscii => match self.non_ascii_state {
                ByteGuardState::Present => Flag::Raised,
                ByteGuardState::Absent => Flag::Lowered,
                ByteGuardState::Unchecked => {
                    if src.0.is_ascii() {
                        self.non_ascii_state = ByteGuardState::Absent;
                        Flag::Lowered
                    } else {
                        self.non_ascii_state = ByteGuardState::Present;
                        self.non_printable_state = ByteGuardState::Present;
                        Flag::Raised
                    }
                }
            },
            LiteralLane::Chunk { chunk, local } => {
                let cidx = ChunkIndex(usize::from(chunk));
                let local_idx = LocalNeedleIndex(usize::from(local));
                let Some(lit_chunk) = tables.chunks.get(cidx.0) else {
                    return Flag::Lowered;
                };
                let search_start = match self.lit_chunk_state.get(cidx.0).copied() {
                    Some(LitChunkState::AllAbsent) | None => return Flag::Lowered,
                    Some(LitChunkState::HitAt(start)) => start.0,
                    Some(LitChunkState::Unscanned) => {
                        match PackedSearcher::find(&lit_chunk.ac.teddy, src.0) {
                            None => {
                                if let Some(slot) = self.lit_chunk_state.get_mut(cidx.0) {
                                    *slot = LitChunkState::AllAbsent;
                                }
                                return Flag::Lowered;
                            }
                            Some(found) => {
                                let pat = found.pattern().as_usize();
                                let start = found.start();
                                if let Some(slot) = self.lit_chunk_state.get_mut(cidx.0) {
                                    *slot = LitChunkState::HitAt(ScreenByteOffset(start));
                                }
                                if let Some(&hit_id) = lit_chunk.ids.get(pat) {
                                    let hw = hit_id.0 >> WORD_SHIFT;
                                    let hb = 1_u64 << (hit_id.0 & WORD_MASK);
                                    if let Some(w) = self.checked_bits.get_mut(hw) {
                                        w.0 |= hb;
                                    }
                                    if let Some(w) = self.present_bits.get_mut(hw) {
                                        w.0 |= hb;
                                    }
                                }
                                if pat == local_idx.0 {
                                    return Flag::Raised;
                                }
                                start
                            }
                        }
                    }
                };
                let found_tail = src.0.get(search_start..).is_some_and(|tail| {
                    lit_chunk
                        .ac
                        .finders
                        .get(local_idx.0)
                        .is_some_and(|finder| Finder::find(&finder.0, tail).is_some())
                });
                if found_tail {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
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

    /// Evaluate one literal disjunction group against `src`.
    #[inline]
    pub(super) fn lit_group_matches(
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
        for &raw_id in group_ids {
            if let Ok(id) = usize::try_from(raw_id)
                && self.check_literal(src, LiteralScreenIndex(id), tables) == Flag::Raised
            {
                return Flag::Raised;
            }
        }
        Flag::Lowered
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

    /// Lazily test and cache whether `src` contains any non-ASCII byte (`>= 0x80`).
    #[inline]
    fn check_non_ascii(&mut self, src: SourceBytes<'_>) -> Flag {
        match self.non_ascii_state {
            ByteGuardState::Present => Flag::Raised,
            ByteGuardState::Absent => Flag::Lowered,
            ByteGuardState::Unchecked => {
                if src.0.is_ascii() {
                    self.non_ascii_state = ByteGuardState::Absent;
                    Flag::Lowered
                } else {
                    self.non_ascii_state = ByteGuardState::Present;
                    self.non_printable_state = ByteGuardState::Present;
                    Flag::Raised
                }
            }
        }
    }

    /// Lazily test and cache whether `src` contains a backslash (`\`).
    #[inline]
    fn check_backslash(&mut self, src: SourceBytes<'_>) -> Flag {
        match self.backslash_state {
            ByteGuardState::Present => Flag::Raised,
            ByteGuardState::Absent => Flag::Lowered,
            ByteGuardState::Unchecked => {
                if memchr::memchr(b'\\', src.0).is_some() {
                    self.backslash_state = ByteGuardState::Present;
                    Flag::Raised
                } else {
                    self.backslash_state = ByteGuardState::Absent;
                    Flag::Lowered
                }
            }
        }
    }

    /// Check whether every regex pre-screen entry referenced by `range` matches `src`.
    fn regex_ids_all_match(
        &mut self,
        src: SourceBytes<'_>,
        base: &BaseAdmitState,
        range: RegexIdRange,
        entries: &[RegexScreenEntry],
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
            let matched = match entries.get(id) {
                Some(RegexScreenEntry::ByteRegex { regex, guard }) => match guard {
                    RegexByteGuard::None => regex.0.is_match(src.0),
                    RegexByteGuard::NonAscii => {
                        self.check_non_ascii(src) == Flag::Raised && regex.0.is_match(src.0)
                    }
                    RegexByteGuard::NonPrintableOrNonAscii => {
                        let has_rare = match self.non_printable_state {
                            ByteGuardState::Present => Flag::Raised,
                            ByteGuardState::Absent => Flag::Lowered,
                            ByteGuardState::Unchecked => {
                                let hit = scan_non_printable_or_non_ascii(src);
                                self.non_printable_state = if hit == Flag::Raised {
                                    ByteGuardState::Present
                                } else {
                                    self.non_ascii_state = ByteGuardState::Absent;
                                    ByteGuardState::Absent
                                };
                                hit
                            }
                        };
                        has_rare == Flag::Raised && regex.0.is_match(src.0)
                    }
                    RegexByteGuard::OrBackslashOrNonAscii => {
                        self.check_backslash(src) == Flag::Raised
                            || self.check_non_ascii(src) == Flag::Raised
                            || regex.0.is_match(src.0)
                    }
                },
                Some(RegexScreenEntry::MinLineLen(min_len)) => {
                    has_line_at_least(src, *min_len) == Flag::Raised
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

    /// Run lazy literal pre-screening over `src` and return whether regex screening is needed next.
    pub(super) fn run_literal_screen(
        &mut self,
        program: &DirectProgram,
        src: SourceBytes<'_>,
    ) -> Flag {
        self.non_ascii_state = ByteGuardState::Unchecked;
        self.non_printable_state = ByteGuardState::Unchecked;
        self.backslash_state = ByteGuardState::Unchecked;
        let mut tables = LiteralTables {
            chunks: &[],
            lanes: &[],
        };
        if let LiteralScreen::Automaton {
            chunks,
            lanes,
            pattern_count,
        } = &program.body.literal_screen
        {
            let bit_words = pattern_count.0.div_ceil(WORD_BITS);
            let bit_retain = bit_words.max(SCREEN_SCRATCH_RETAIN_CAP);
            self.present_bits.clear();
            if self.present_bits.capacity() > bit_retain.saturating_mul(2) {
                self.present_bits.shrink_to(bit_retain);
            }
            self.present_bits.resize(bit_words, BitWord(0));
            self.checked_bits.clear();
            if self.checked_bits.capacity() > bit_retain.saturating_mul(2) {
                self.checked_bits.shrink_to(bit_retain);
            }
            self.checked_bits.resize(bit_words, BitWord(0));
            let chunk_retain = chunks.len().max(SCREEN_SCRATCH_RETAIN_CAP);
            self.lit_chunk_state.clear();
            if self.lit_chunk_state.capacity() > chunk_retain.saturating_mul(2) {
                self.lit_chunk_state.shrink_to(chunk_retain);
            }
            self.lit_chunk_state
                .resize(chunks.len(), LitChunkState::Unscanned);
            tables = LiteralTables { chunks, lanes };
        }
        let base = &program.body.base_admit;
        for entry in &base.flat_lit_clauses {
            let cid = ClauseId(usize::from(entry.cid));
            if self.bit_is_set(cid) == Flag::Lowered {
                continue;
            }
            let Ok(gstart) = usize::try_from(entry.group_start) else {
                continue;
            };
            let group_range = LitIdRange {
                start: LitIdIndex(gstart),
                end: LitIdIndex(gstart + usize::from(entry.group_len)),
            };
            if self.lit_groups_all_match(src, base, group_range, &tables) == Flag::Lowered {
                self.clear_admitted_bit(cid);
            }
        }
        if base.flat_regex_clauses.is_empty() {
            Flag::Lowered
        } else {
            Flag::Raised
        }
    }

    /// Evaluate file-wide regex pre-screens against `src`, clearing rejected clauses in `admitted_bits`.
    pub(super) fn run_regex_screen(&mut self, program: &DirectProgram, src: SourceBytes<'_>) {
        let RegexScreen::Patterns(entries) = &program.body.regex_screen else {
            return;
        };
        let regex_retain = entries.len().max(SCREEN_SCRATCH_RETAIN_CAP);
        self.regex_cache.clear();
        if self.regex_cache.capacity() > regex_retain.saturating_mul(2) {
            self.regex_cache.shrink_to(regex_retain);
        }
        self.regex_cache.resize(entries.len(), Verdict::Pending);
        let base = &program.body.base_admit;
        for entry in &base.flat_regex_clauses {
            let cid = ClauseId(usize::from(entry.cid));
            if self.bit_is_set(cid) == Flag::Lowered {
                continue;
            }
            let Ok(rstart) = usize::try_from(entry.id_start) else {
                continue;
            };
            let range = RegexIdRange {
                start: RegexIdIndex(rstart),
                end: RegexIdIndex(rstart + usize::from(entry.id_len)),
            };
            if self.regex_ids_all_match(src, base, range, entries) == Flag::Lowered {
                self.clear_admitted_bit(cid);
            }
        }
    }

    /// Merge all live emit clauses in one 64-bit word into file-level flags and `rule_has_emit`.
    #[inline]
    fn merge_emit_word(&mut self, base: &BaseAdmitState, word_idx: WordIndex, live: RawBitMask) {
        let descend_words = DescendWordCount(base.descend_words);
        let has_excludes = !base.exclude_deltas.is_empty();
        let base_cid = word_idx.0 << WORD_SHIFT;
        let mut rem = live.0;
        while rem != 0 {
            let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
                break;
            };
            rem &= rem - 1;
            let Some(act) = base.activations.get(base_cid | bit) else {
                continue;
            };
            if has_excludes && let Some(slot) = self.rule_has_emit.get_mut(usize::from(act.rule)) {
                *slot = Flag::Raised;
            }
            if let Some(pool_bits) = base.descend_pool.get(usize::from(act.descend_idx)) {
                self.or_file_descend(pool_bits, descend_words);
            }
            if (act.flags & SC_DESCEND_UNKNOWN) != 0 {
                self.descend_unknown = Flag::Raised;
            }
            if (act.flags & SC_HAS_TOKEN_ROOT) != 0 {
                self.has_token_roots = Flag::Raised;
            }
            if (act.flags & SC_NEEDS_TOKENS) != 0 {
                self.needs_tokens = Flag::Raised;
            }
            if (act.flags & SC_NEEDS_CFG) != 0 {
                self.needs_cfg = Flag::Raised;
            }
            if (act.flags & SC_NEEDS_ANCESTORS) != 0 {
                self.file_needs_ancestors = Flag::Raised;
            }
        }
    }

    /// Merge admitted emit and exclude clauses into file-level descent and parser-demand flags.
    pub(super) fn run_admit_merge(&mut self, program: &DirectProgram) -> Flag {
        let base = &program.body.base_admit;
        let has_excludes = !base.exclude_deltas.is_empty();
        if has_excludes {
            let rule_retain = base
                .always_rule_has_emit
                .len()
                .max(SCREEN_SCRATCH_RETAIN_CAP);
            self.rule_has_emit.clear();
            if self.rule_has_emit.capacity() > rule_retain.saturating_mul(2) {
                self.rule_has_emit.shrink_to(rule_retain);
            }
            self.rule_has_emit
                .extend_from_slice(&base.always_rule_has_emit);
            let ex_retain = self.admitted_bits.len().max(SCREEN_SCRATCH_RETAIN_CAP);
            self.exclude_admitted_bits.clear();
            if self.exclude_admitted_bits.capacity() > ex_retain.saturating_mul(2) {
                self.exclude_admitted_bits.shrink_to(ex_retain);
            }
            self.exclude_admitted_bits
                .resize(self.admitted_bits.len(), BitWord(0));
        }
        self.file_descend = base.always_file_descend;
        let af = base.always_flags;
        self.descend_unknown = if (af & SC_DESCEND_UNKNOWN) != 0 {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        self.has_token_roots = if (af & SC_HAS_TOKEN_ROOT) != 0 {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        self.needs_tokens = if (af & SC_NEEDS_TOKENS) != 0 {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        self.needs_cfg = if (af & SC_NEEDS_CFG) != 0 {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        self.file_needs_ancestors = if (af & SC_NEEDS_ANCESTORS) != 0 {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let mut any = Flag::Lowered;
        for word_idx in 0..self.admitted_bits.len() {
            let Some(&admit_word) = self.admitted_bits.get(word_idx) else {
                break;
            };
            let emit_mask = match base.emit_clause_bits.get(word_idx) {
                Some(&word) => word,
                None => 0_u64,
            };
            let live = admit_word.0 & emit_mask;
            if live != 0 {
                any = Flag::Raised;
                let always_mask = match base.always_emit_bits.get(word_idx) {
                    Some(&word) => word,
                    None => 0_u64,
                };
                let delta = live & !always_mask;
                if delta != 0 {
                    self.merge_emit_word(base, WordIndex(word_idx), RawBitMask(delta));
                }
            }
        }
        if has_excludes {
            for &cid in &base.exclude_deltas {
                if self.bit_is_set(cid) == Flag::Lowered {
                    continue;
                }
                if let Some(act) = base.activations.get(cid.0)
                    && self.rule_has_emit.get(usize::from(act.rule)) == Some(&Flag::Raised)
                {
                    if let Some(word) = self.exclude_admitted_bits.get_mut(cid.0 >> WORD_SHIFT) {
                        word.0 |= 1_u64 << (cid.0 & WORD_MASK);
                    }
                    if (act.flags & SC_NEEDS_TOKENS) != 0 {
                        self.needs_tokens = Flag::Raised;
                    }
                    if (act.flags & SC_NEEDS_CFG) != 0 {
                        self.needs_cfg = Flag::Raised;
                    }
                }
            }
            for (word, &emit_mask) in self.admitted_bits.iter_mut().zip(&base.emit_clause_bits) {
                word.0 &= emit_mask;
            }
        }
        any
    }

    /// Reset per-file screen flags when file guards reject every clause.
    pub(super) fn clear_screen_state(&mut self, program: &DirectProgram) {
        let words = program.body.base_admit.emit_clause_bits.len();
        let retain = words.max(SCREEN_SCRATCH_RETAIN_CAP);
        self.admitted_bits.clear();
        if self.admitted_bits.capacity() > retain.saturating_mul(2) {
            self.admitted_bits.shrink_to(retain);
        }
        self.admitted_bits.resize(words, BitWord(0));
        self.exclude_admitted_bits.clear();
        if self.exclude_admitted_bits.capacity() > SCREEN_SCRATCH_RETAIN_CAP.saturating_mul(2) {
            self.exclude_admitted_bits
                .shrink_to(SCREEN_SCRATCH_RETAIN_CAP);
        }
        self.file_descend = DESCEND_BITS_EMPTY;
        self.descend_unknown = Flag::Lowered;
        self.has_token_roots = Flag::Lowered;
        self.needs_tokens = Flag::Lowered;
        self.needs_cfg = Flag::Lowered;
        self.file_needs_ancestors = Flag::Lowered;
    }
}
