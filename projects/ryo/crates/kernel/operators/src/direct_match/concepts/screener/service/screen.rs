//! Per-file guard, literal, regex, and admission merge screening stages for `ScreenerService`.

use super::bytes::{self, SourceAsciiClass};
use crate::direct_match::concepts::evaluator::interface::EvaluatorServicePort;
use crate::direct_match::concepts::screener::types::{
    ChunkScanState, ScreenWorkerScratch, Verdict,
};
use crate::direct_match::concepts::vm_ir::search::CompiledByteFinder;
use crate::direct_match::schema::internal::{
    ChunkSlot, FinderSlot, LiteralChunk, LiteralScreen, NonAsciiScreen, RegexScreen,
    RegexScreenEntry, SC_DESCEND_UNKNOWN, SC_HAS_TOKEN_ROOT, SC_NEEDS_ANCESTORS, SC_NEEDS_CFG,
    SC_NEEDS_TOKENS, ScreenId,
};
use crate::direct_match::schema::{
    BitWord, ClauseId, DescendBits, DirectProgram, FileContext, SourceBytes,
};
use ryo_language::Flag;

/// Lower admission flags for every member clause of one rejected file-guard group.
#[inline]
fn reject_guard_members(scratch: &mut ScreenWorkerScratch, members: &[ClauseId]) {
    for &cid in members {
        if let Some(slot) = scratch.admitted.get_mut(cid.0) {
            *slot = Flag::Lowered;
        }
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
            reject_guard_members(scratch, &group.members);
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

/// Scan one literal automaton chunk in a single O(N) forward pass and set matching pattern IDs in `present_bits`.
#[inline]
fn scan_literal_chunk(chunk: &LiteralChunk, src: SourceBytes<'_>, present_bits: &mut [BitWord]) {
    let mut seen = 0_u64;
    let all = chunk.local_all;
    for pat in chunk.ac.overlapping_patterns(src.0) {
        if pat < 64 {
            seen |= 1_u64 << pat;
            if seen == all {
                break;
            }
        }
    }
    while seen != 0 {
        let Ok(bit) = usize::try_from(seen.trailing_zeros()) else {
            break;
        };
        seen &= seen - 1;
        if let Some(&id) = chunk.ids.get(bit)
            && let Some(word) = present_bits.get_mut(id.0 >> 6_u32)
        {
            word.0 |= 1_u64 << (id.0 & 63);
        }
    }
}

/// Evaluate one literal disjunction group against `present_bits` and lazy byte finders.
#[inline]
fn lit_group_matches(
    group_ids: &[u32],
    finders_slice: &[(CompiledByteFinder, ScreenId)],
    finder_slot_slice: &[FinderSlot],
    src: SourceBytes<'_>,
    scratch: &mut ScreenWorkerScratch,
) -> Flag {
    if group_ids.iter().any(|&raw_id| {
        let Ok(id) = usize::try_from(raw_id) else {
            return false;
        };
        scratch
            .present_bits
            .get(id >> 6_u32)
            .is_some_and(|word| (word.0 & (1_u64 << (id & 63))) != 0)
    }) {
        return Flag::Raised;
    }
    if finders_slice.is_empty() {
        return Flag::Lowered;
    }
    for &raw_id in group_ids {
        let Ok(id) = usize::try_from(raw_id) else {
            continue;
        };
        let Some(&FinderSlot::At(slot)) = finder_slot_slice.get(id) else {
            continue;
        };
        let Ok(finder_idx) = usize::try_from(slot) else {
            continue;
        };
        let Some(&verdict) = scratch.finder_cache.get(finder_idx) else {
            continue;
        };
        match verdict {
            Verdict::Matched => return Flag::Raised,
            Verdict::Missed => {}
            Verdict::Pending => {
                let hit = finders_slice
                    .get(finder_idx)
                    .is_some_and(|(finder, _)| finder.is_match(src.0) == Flag::Raised);
                if let Some(cell) = scratch.finder_cache.get_mut(finder_idx) {
                    *cell = if hit {
                        Verdict::Matched
                    } else {
                        Verdict::Missed
                    };
                }
                if hit {
                    if let Some(word) = scratch.present_bits.get_mut(id >> 6_u32) {
                        word.0 |= 1_u64 << (id & 63);
                    }
                    return Flag::Raised;
                }
            }
        }
    }
    Flag::Lowered
}

/// Check whether every literal disjunction group for one clause is satisfied.
#[inline]
fn lit_groups_all_match(
    groups: &[(u32, u16)],
    flat_lit_ids: &[u32],
    finders_slice: &[(CompiledByteFinder, ScreenId)],
    finder_slot_slice: &[FinderSlot],
    src: SourceBytes<'_>,
    scratch: &mut ScreenWorkerScratch,
) -> Flag {
    for &(id_start, id_len) in groups {
        let Ok(start_idx) = usize::try_from(id_start) else {
            return Flag::Lowered;
        };
        let end_idx = start_idx + usize::from(id_len);
        let Some(group_ids) = flat_lit_ids.get(start_idx..end_idx) else {
            return Flag::Lowered;
        };
        if lit_group_matches(group_ids, finders_slice, finder_slot_slice, src, scratch)
            == Flag::Lowered
        {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Run literal pre-screening over `src` and return whether regex screening is needed next.
pub(super) fn run_literal_screen(
    scratch: &mut ScreenWorkerScratch,
    program: &DirectProgram,
    src: SourceBytes<'_>,
) -> Flag {
    let mut finders_slice: &[(CompiledByteFinder, ScreenId)] = &[];
    let mut finder_slot_slice: &[FinderSlot] = &[];
    if let LiteralScreen::Automaton {
        chunks,
        single_bytes,
        finders,
        finder_slot,
        non_ascii,
        pattern_count,
    } = &program.body.literal_screen
    {
        scratch.present_bits.clear();
        scratch
            .present_bits
            .resize(pattern_count.0.div_ceil(64), BitWord(0));
        scratch.finder_cache.clear();
        scratch.finder_cache.resize(finders.len(), Verdict::Pending);
        finders_slice = finders;
        finder_slot_slice = finder_slot;
        if let NonAsciiScreen::At(id) = *non_ascii
            && bytes::has_non_ascii_bytes(src) == Flag::Raised
            && let Some(word) = scratch.present_bits.get_mut(id.0 >> 6_u32)
        {
            word.0 |= 1_u64 << (id.0 & 63);
        }
        for &(byte, id) in single_bytes {
            if memchr::memchr(byte, src.0).is_some()
                && let Some(word) = scratch.present_bits.get_mut(id.0 >> 6_u32)
            {
                word.0 |= 1_u64 << (id.0 & 63);
            }
        }
        for chunk in chunks {
            scan_literal_chunk(chunk, src, &mut scratch.present_bits);
        }
    }
    let base = &program.body.base_admit;
    for entry in &base.flat_lit_clauses {
        let cidx = usize::from(entry.cid);
        if scratch.admitted.get(cidx) != Some(&Flag::Raised) {
            continue;
        }
        let Ok(gstart) = usize::try_from(entry.group_start) else {
            continue;
        };
        let gend = gstart + usize::from(entry.group_len);
        let Some(groups) = base.flat_lit_groups.get(gstart..gend) else {
            continue;
        };
        let lit_ok = lit_groups_all_match(
            groups,
            &base.flat_lit_ids,
            finders_slice,
            finder_slot_slice,
            src,
            scratch,
        );
        if lit_ok == Flag::Lowered
            && let Some(slot) = scratch.admitted.get_mut(cidx)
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

/// Lazily scan case-insensitive screen chunks to test whether any ID in `ids` appears in `src`.
fn ci_ids_match(
    ids: &[ScreenId],
    ci_chunks: &[LiteralChunk],
    ci_word_chunk: &[ChunkSlot],
    src: SourceBytes<'_>,
    chunk_scanned: &mut [ChunkScanState],
    bits: &mut [BitWord],
) -> Flag {
    for &wid in ids {
        if bits
            .get(wid.0 >> 6_u32)
            .is_some_and(|word| (word.0 & (1_u64 << (wid.0 & 63))) != 0)
        {
            return Flag::Raised;
        }
        if let Some(&ChunkSlot::At(cidx_u16)) = ci_word_chunk.get(wid.0) {
            let cidx = usize::from(cidx_u16);
            if chunk_scanned.get(cidx) == Some(&ChunkScanState::Unscanned) {
                if let Some(state) = chunk_scanned.get_mut(cidx) {
                    *state = ChunkScanState::Scanned;
                }
                if let Some(chunk) = ci_chunks.get(cidx) {
                    scan_literal_chunk(chunk, src, bits);
                }
                if bits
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

/// Lazy file-wide byte property cache shared across regex screen entries.
struct RegexScanCache {
    /// Cached result of `bytes::has_non_ascii_bytes`.
    non_ascii: Verdict,
    /// Cached result of `memchr(b'\\', src)`.
    backslash: Verdict,
}

impl RegexScanCache {
    /// Resolve and cache whether `src` contains non-ASCII bytes.
    #[inline]
    fn has_non_ascii(&mut self, src: SourceBytes<'_>) -> Flag {
        match self.non_ascii {
            Verdict::Matched => Flag::Raised,
            Verdict::Missed => Flag::Lowered,
            Verdict::Pending => {
                let flag = bytes::has_non_ascii_bytes(src);
                self.non_ascii = if flag == Flag::Raised {
                    Verdict::Matched
                } else {
                    Verdict::Missed
                };
                flag
            }
        }
    }

    /// Resolve and cache whether `src` contains a backslash byte.
    #[inline]
    fn has_backslash(&mut self, src: SourceBytes<'_>) -> Flag {
        match self.backslash {
            Verdict::Matched => Flag::Raised,
            Verdict::Missed => Flag::Lowered,
            Verdict::Pending => {
                if memchr::memchr(b'\\', src.0).is_some() {
                    self.backslash = Verdict::Matched;
                    Flag::Raised
                } else {
                    self.backslash = Verdict::Missed;
                    Flag::Lowered
                }
            }
        }
    }
}

/// Check whether every regex pre-screen entry referenced by `ids` matches `src`.
fn regex_ids_all_match(
    ids: &[u32],
    entries: &[RegexScreenEntry],
    ci_chunks: &[LiteralChunk],
    ci_word_chunk: &[ChunkSlot],
    src: SourceBytes<'_>,
    cache: &mut RegexScanCache,
    scratch: &mut ScreenWorkerScratch,
) -> Flag {
    for &raw_id in ids {
        let Ok(id) = usize::try_from(raw_id) else {
            return Flag::Lowered;
        };
        let Some(&cur) = scratch.regex_cache.get(id) else {
            return Flag::Lowered;
        };
        if cur != Verdict::Pending {
            if cur == Verdict::Missed {
                return Flag::Lowered;
            }
            continue;
        }
        let has_non_ascii = cache.has_non_ascii(src);
        let ascii_class = if has_non_ascii == Flag::Raised {
            SourceAsciiClass::HasNonAscii
        } else {
            SourceAsciiClass::AsciiOnly
        };
        let has_backslash = cache.has_backslash(src);
        let matched = match entries.get(id) {
            Some(RegexScreenEntry::CiAscii(ci_ids)) => {
                ci_ids_match(
                    ci_ids,
                    ci_chunks,
                    ci_word_chunk,
                    src,
                    &mut scratch.ci_chunk_scanned,
                    &mut scratch.ci_present_bits,
                ) == Flag::Raised
            }
            Some(RegexScreenEntry::CiAsciiEscape(ci_ids)) => {
                has_non_ascii == Flag::Raised
                    || has_backslash == Flag::Raised
                    || ci_ids_match(
                        ci_ids,
                        ci_chunks,
                        ci_word_chunk,
                        src,
                        &mut scratch.ci_chunk_scanned,
                        &mut scratch.ci_present_bits,
                    ) == Flag::Raised
            }
            Some(re_entry) => {
                bytes::regex_screen_matches(re_entry, src, ascii_class) == Flag::Raised
            }
            None => false,
        };
        if let Some(cell) = scratch.regex_cache.get_mut(id) {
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
    let mut cache = RegexScanCache {
        non_ascii: Verdict::Pending,
        backslash: Verdict::Pending,
    };
    let base = &program.body.base_admit;
    for entry in &base.flat_regex_clauses {
        let cidx = usize::from(entry.cid);
        if scratch.admitted.get(cidx) != Some(&Flag::Raised) {
            continue;
        }
        let Ok(rstart) = usize::try_from(entry.id_start) else {
            continue;
        };
        let rend = rstart + usize::from(entry.id_len);
        let Some(ids) = base.flat_regex_ids.get(rstart..rend) else {
            continue;
        };
        if regex_ids_all_match(
            ids,
            entries,
            ci_chunks,
            ci_word_chunk,
            src,
            &mut cache,
            scratch,
        ) == Flag::Lowered
            && let Some(slot) = scratch.admitted.get_mut(cidx)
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
    scratch
        .admitted_bits
        .extend(base.admitted_bits.iter().copied().map(BitWord));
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
