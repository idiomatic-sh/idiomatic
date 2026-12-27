//! Per-file guard, literal, regex, and admission merge screening stages for `ScreenerService`.

use super::bytes::{self, SourceAsciiClass};
use crate::direct_match::concepts::evaluator::interface::EvaluatorServicePort;
use crate::direct_match::concepts::screener::types::{
    ChunkScanState, ScreenWorkerScratch, Verdict,
};
use crate::direct_match::concepts::vm_ir::search::{CompiledByteFinder, MultiNeedleMatch};
use crate::direct_match::schema::internal::{
    ChunkSlot, CiLiteralChunk, LiteralChunk, LiteralLane, LiteralScreen, NonAsciiScreen,
    RegexScreen, RegexScreenEntry, SC_DESCEND_UNKNOWN, SC_HAS_TOKEN_ROOT, SC_NEEDS_ANCESTORS,
    SC_NEEDS_CFG, SC_NEEDS_TOKENS, ScreenId,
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

/// Mark every global `ScreenId` corresponding to a set bit in `seen` into `present_bits`.
#[inline]
fn record_chunk_seen_bits(mut seen: u64, ids: &[ScreenId], present_bits: &mut [BitWord]) {
    while seen != 0 {
        let Ok(bit) = usize::try_from(seen.trailing_zeros()) else {
            break;
        };
        seen &= seen - 1;
        if let Some(&id) = ids.get(bit)
            && let Some(word) = present_bits.get_mut(id.0 >> 6_u32)
        {
            word.0 |= 1_u64 << (id.0 & 63);
        }
    }
}

/// Scan one case-sensitive literal chunk using mandatory SIMD Teddy `find_first` + bounded O(N) overlapping tail scan.
#[inline]
fn scan_literal_chunk(chunk: &LiteralChunk, src: SourceBytes<'_>, present_bits: &mut [BitWord]) {
    let MultiNeedleMatch::Found { pattern, resume_at } = chunk.ac.find_first(src.0) else {
        return;
    };
    let mut seen = 0_u64;
    let all = chunk.local_all;
    if pattern < 64 {
        seen |= 1_u64 << pattern;
    }
    if seen != all
        && let Some(tail) = src.0.get(resume_at..)
    {
        for pat in chunk.ac.overlapping_patterns(tail) {
            if pat < 64 {
                seen |= 1_u64 << pat;
                if seen == all {
                    break;
                }
            }
        }
    }
    record_chunk_seen_bits(seen, &chunk.ids, present_bits);
}

/// Scan one ASCII case-insensitive chunk using `find_first` + bounded O(N) overlapping tail scan.
#[inline]
fn scan_ci_chunk(chunk: &CiLiteralChunk, src: SourceBytes<'_>, present_bits: &mut [BitWord]) {
    let MultiNeedleMatch::Found { pattern, resume_at } =
        chunk.ac.find_first(src.0, chunk.max_pat_len)
    else {
        return;
    };
    let mut seen = 0_u64;
    let all = chunk.local_all;
    if pattern < 64 {
        seen |= 1_u64 << pattern;
    }
    if seen != all
        && let Some(tail) = src.0.get(resume_at..)
    {
        for pat in chunk.ac.overlapping_patterns(tail) {
            if pat < 64 {
                seen |= 1_u64 << pat;
                if seen == all {
                    break;
                }
            }
        }
    }
    record_chunk_seen_bits(seen, &chunk.ids, present_bits);
}

/// Resolve and cache whether `src` contains non-ASCII bytes on `scratch`.
#[inline]
fn cached_has_non_ascii(scratch: &mut ScreenWorkerScratch, src: SourceBytes<'_>) -> Flag {
    match scratch.non_ascii_verdict {
        Verdict::Matched => Flag::Raised,
        Verdict::Missed => Flag::Lowered,
        Verdict::Pending => {
            let flag = bytes::has_non_ascii_bytes(src);
            scratch.non_ascii_verdict = if flag == Flag::Raised {
                Verdict::Matched
            } else {
                Verdict::Missed
            };
            flag
        }
    }
}

/// Resolve and cache whether `src` contains a backslash byte on `scratch`.
#[inline]
fn cached_has_backslash(scratch: &mut ScreenWorkerScratch, src: SourceBytes<'_>) -> Flag {
    match scratch.backslash_verdict {
        Verdict::Matched => Flag::Raised,
        Verdict::Missed => Flag::Lowered,
        Verdict::Pending => {
            if memchr::memchr(b'\\', src.0).is_some() {
                scratch.backslash_verdict = Verdict::Matched;
                Flag::Raised
            } else {
                scratch.backslash_verdict = Verdict::Missed;
                Flag::Lowered
            }
        }
    }
}

/// Borrowed slices of `LiteralScreen::Automaton` for lazy per-group evaluation.
struct LiteralTables<'a> {
    /// Multi-needle SIMD chunks scanned lazily at most once per file.
    chunks: &'a [LiteralChunk],
    /// Single-needle `memmem` finders scanned lazily at most once per file.
    finders: &'a [(CompiledByteFinder, ScreenId)],
    /// Dense per-`ScreenId` execution lane dispatch table.
    lanes: &'a [LiteralLane],
    /// Optional non-ASCII screen bit identifier.
    non_ascii: NonAsciiScreen,
}

/// Test whether bit `id` is already set in `present_bits`.
#[inline]
fn present_bit_set(present_bits: &[BitWord], id: usize) -> Flag {
    if present_bits
        .get(id >> 6_u32)
        .is_some_and(|word| (word.0 & (1_u64 << (id & 63))) != 0)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Set bit `id` in `present_bits`.
#[inline]
fn set_present_bit(present_bits: &mut [BitWord], id: usize) {
    if let Some(word) = present_bits.get_mut(id >> 6_u32) {
        word.0 |= 1_u64 << (id & 63);
    }
}

/// Evaluate fast single-byte and non-ASCII lanes for `group_ids` before touching multi-needle chunks.
#[inline]
fn lit_group_fast_lanes(
    group_ids: &[u32],
    tables: &LiteralTables<'_>,
    src: SourceBytes<'_>,
    scratch: &mut ScreenWorkerScratch,
) -> Flag {
    for &raw_id in group_ids {
        let Ok(id) = usize::try_from(raw_id) else {
            continue;
        };
        match tables.lanes.get(id).copied() {
            Some(LiteralLane::SingleByte { byte, slot }) => {
                let sidx = usize::from(slot);
                let Some(&verdict) = scratch.single_byte_cache.get(sidx) else {
                    continue;
                };
                match verdict {
                    Verdict::Matched => return Flag::Raised,
                    Verdict::Missed => {}
                    Verdict::Pending => {
                        let hit = if byte == b'\\' {
                            cached_has_backslash(scratch, src) == Flag::Raised
                        } else {
                            memchr::memchr(byte, src.0).is_some()
                        };
                        if let Some(cell) = scratch.single_byte_cache.get_mut(sidx) {
                            *cell = if hit {
                                Verdict::Matched
                            } else {
                                Verdict::Missed
                            };
                        }
                        if hit {
                            set_present_bit(&mut scratch.present_bits, id);
                            return Flag::Raised;
                        }
                    }
                }
            }
            Some(LiteralLane::NonAscii) => {
                if let NonAsciiScreen::At(na_id) = tables.non_ascii
                    && cached_has_non_ascii(scratch, src) == Flag::Raised
                {
                    set_present_bit(&mut scratch.present_bits, na_id.0);
                    return Flag::Raised;
                }
            }
            Some(LiteralLane::Chunk(_) | LiteralLane::Finder(_)) | None => {}
        }
    }
    Flag::Lowered
}

/// Evaluate one literal disjunction group against `present_bits`, lazy single bytes, lazy chunks, and lazy finders.
#[inline]
fn lit_group_matches(
    group_ids: &[u32],
    tables: &LiteralTables<'_>,
    src: SourceBytes<'_>,
    scratch: &mut ScreenWorkerScratch,
) -> Flag {
    if group_ids.iter().any(|&raw_id| {
        usize::try_from(raw_id)
            .is_ok_and(|id| present_bit_set(&scratch.present_bits, id) == Flag::Raised)
    }) {
        return Flag::Raised;
    }
    if lit_group_fast_lanes(group_ids, tables, src, scratch) == Flag::Raised {
        return Flag::Raised;
    }
    for &raw_id in group_ids {
        let Ok(id) = usize::try_from(raw_id) else {
            continue;
        };
        match tables.lanes.get(id).copied() {
            Some(LiteralLane::Chunk(cidx_u16)) => {
                let cidx = usize::from(cidx_u16);
                if scratch.lit_chunk_scanned.get(cidx) == Some(&ChunkScanState::Unscanned) {
                    if let Some(state) = scratch.lit_chunk_scanned.get_mut(cidx) {
                        *state = ChunkScanState::Scanned;
                    }
                    if let Some(chunk) = tables.chunks.get(cidx) {
                        scan_literal_chunk(chunk, src, &mut scratch.present_bits);
                    }
                }
                if present_bit_set(&scratch.present_bits, id) == Flag::Raised {
                    return Flag::Raised;
                }
            }
            Some(LiteralLane::Finder(slot)) => {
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
                        let hit = tables
                            .finders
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
                            set_present_bit(&mut scratch.present_bits, id);
                            return Flag::Raised;
                        }
                    }
                }
            }
            Some(LiteralLane::SingleByte { .. } | LiteralLane::NonAscii) | None => {}
        }
    }
    Flag::Lowered
}

/// Check whether every literal disjunction group for one clause is satisfied.
#[inline]
fn lit_groups_all_match(
    groups: &[(u32, u16)],
    flat_lit_ids: &[u32],
    tables: &LiteralTables<'_>,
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
        if lit_group_matches(group_ids, tables, src, scratch) == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Run lazy literal pre-screening over `src` and return whether regex screening is needed next.
pub(super) fn run_literal_screen(
    scratch: &mut ScreenWorkerScratch,
    program: &DirectProgram,
    src: SourceBytes<'_>,
) -> Flag {
    scratch.non_ascii_verdict = Verdict::Pending;
    scratch.backslash_verdict = Verdict::Pending;
    let mut tables = LiteralTables {
        chunks: &[],
        finders: &[],
        lanes: &[],
        non_ascii: NonAsciiScreen::Absent,
    };
    if let LiteralScreen::Automaton {
        chunks,
        single_bytes,
        finders,
        lanes,
        non_ascii,
        pattern_count,
    } = &program.body.literal_screen
    {
        scratch.present_bits.clear();
        scratch
            .present_bits
            .resize(pattern_count.0.div_ceil(64), BitWord(0));
        scratch.lit_chunk_scanned.clear();
        scratch
            .lit_chunk_scanned
            .resize(chunks.len(), ChunkScanState::Unscanned);
        scratch.single_byte_cache.clear();
        scratch
            .single_byte_cache
            .resize(single_bytes.len(), Verdict::Pending);
        scratch.finder_cache.clear();
        scratch.finder_cache.resize(finders.len(), Verdict::Pending);
        tables = LiteralTables {
            chunks,
            finders,
            lanes,
            non_ascii: *non_ascii,
        };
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
        let lit_ok = lit_groups_all_match(groups, &base.flat_lit_ids, &tables, src, scratch);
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
    ci_chunks: &[CiLiteralChunk],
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
                    scan_ci_chunk(chunk, src, bits);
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

/// Borrowed tables of `RegexScreen::Patterns` for lazy per-clause evaluation.
struct RegexTables<'a> {
    /// Per-`ScreenId` regex screen entries.
    entries: &'a [RegexScreenEntry],
    /// Lazy case-insensitive multi-needle chunks.
    ci_chunks: &'a [CiLiteralChunk],
    /// Map from CI word ordinal to owning chunk index.
    ci_word_chunk: &'a [ChunkSlot],
}

/// Resolve `SourceAsciiClass` lazily using `scratch`'s shared per-file non-ASCII verdict.
#[inline]
fn lazy_ascii_class(scratch: &mut ScreenWorkerScratch, src: SourceBytes<'_>) -> SourceAsciiClass {
    if cached_has_non_ascii(scratch, src) == Flag::Raised {
        SourceAsciiClass::HasNonAscii
    } else {
        SourceAsciiClass::AsciiOnly
    }
}

/// Check whether every regex pre-screen entry referenced by `ids` matches `src`.
fn regex_ids_all_match(
    ids: &[u32],
    tables: &RegexTables<'_>,
    src: SourceBytes<'_>,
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
        let matched = match tables.entries.get(id) {
            Some(RegexScreenEntry::CiAscii(ci_ids)) => {
                ci_ids_match(
                    ci_ids,
                    tables.ci_chunks,
                    tables.ci_word_chunk,
                    src,
                    &mut scratch.ci_chunk_scanned,
                    &mut scratch.ci_present_bits,
                ) == Flag::Raised
            }
            Some(RegexScreenEntry::CiAsciiEscape(ci_ids)) => {
                cached_has_backslash(scratch, src) == Flag::Raised
                    || cached_has_non_ascii(scratch, src) == Flag::Raised
                    || ci_ids_match(
                        ci_ids,
                        tables.ci_chunks,
                        tables.ci_word_chunk,
                        src,
                        &mut scratch.ci_chunk_scanned,
                        &mut scratch.ci_present_bits,
                    ) == Flag::Raised
            }
            Some(re_entry @ RegexScreenEntry::CharClass { unicode_ranges, .. }) => {
                let ascii_class = if unicode_ranges.is_empty() {
                    SourceAsciiClass::AsciiOnly
                } else {
                    lazy_ascii_class(scratch, src)
                };
                bytes::regex_screen_matches(re_entry, src, ascii_class) == Flag::Raised
            }
            Some(
                re_entry @ RegexScreenEntry::NonPrintable {
                    needs_non_ascii, ..
                },
            ) => {
                let ascii_class = if *needs_non_ascii == Flag::Raised {
                    lazy_ascii_class(scratch, src)
                } else {
                    SourceAsciiClass::AsciiOnly
                };
                bytes::regex_screen_matches(re_entry, src, ascii_class) == Flag::Raised
            }
            Some(re_entry) => {
                bytes::regex_screen_matches(re_entry, src, SourceAsciiClass::AsciiOnly)
                    == Flag::Raised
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
    let tables = RegexTables {
        entries,
        ci_chunks,
        ci_word_chunk,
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
        if regex_ids_all_match(ids, &tables, src, scratch) == Flag::Lowered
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
