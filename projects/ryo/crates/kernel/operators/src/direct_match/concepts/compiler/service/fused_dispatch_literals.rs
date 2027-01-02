//! Single-pass iterative lowercase ASCII literal extraction for fused `RegexSet` Aho-Corasick prefilters.

#[cfg(test)]
use super::super::schema::RequiredLiteralsPeak;
use super::super::types::{
    AltAcc, BestExtract, ConcatProgress, ReqFrame, ReqState, SeenChainNext, SeenWordEntry, WordHash,
};
use crate::direct_match::concepts::compiler_screening::types::{
    ByteVec, FusedWordBuf, NodeExtract, UnicodeFoldFlags, WordRun,
};
use crate::direct_match::concepts::compiler_shape::types::CompilerBytes;
use regex_syntax::hir::{Class, ClassBytes, ClassUnicode, Hir, HirKind};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::{Count, Flag};
use std::mem;

/// Bitmask of ASCII uppercase letters `b'A'..=b'Z'` (bytes `65..=90`) within a 128-bit mask.
const UPPER_ASCII_MASK: u128 = ((1_u128 << 26) - 1) << 65_u32;
/// Retained entry-count cap for reusable word-end and deduplication buffers.
const MAX_WORD_BUF_ENDS: usize = 512;
/// Retained byte-capacity cap for reusable scratch buffers during a single pattern extraction.
const MAX_WORK_BUF_BYTES: usize = 4 * 1024 * 1024;
/// Retained byte-capacity cap for idle buffers kept in `ReqState::pool`.
const MAX_POOL_BUF_BYTES: usize = 64 * 1024;
/// Minimum slack byte threshold before compacting an oversized suspended or swapped word buffer.
const MIN_COMPACT_BUF_BYTES: usize = 4 * 1024;
/// Minimum slack offset-count threshold before compacting an oversized word-end vector.
const MIN_COMPACT_BUF_ENDS: usize = 128;
/// Maximum number of empty recycled word buffers kept in `ReqState::pool`.
const MAX_POOL_BUFS: usize = 8;

/// Shrinks `buf` when its capacity vastly exceeds its live contents so suspended frames stay compact.
fn compact_word_buf_if_oversized(mut buf: FusedWordBuf) -> FusedWordBuf {
    if buf.data.0.capacity() > MIN_COMPACT_BUF_BYTES
        && buf.data.0.capacity() > buf.data.0.len().saturating_mul(4)
    {
        buf.data.0.shrink_to_fit();
    }
    if buf.ends.capacity() > MIN_COMPACT_BUF_ENDS
        && buf.ends.capacity() > buf.ends.len().saturating_mul(4)
    {
        buf.ends.shrink_to_fit();
    }
    buf
}

/// Returns Unicode fold flags with both markers lowered.
pub(super) const fn lowered_folds() -> UnicodeFoldFlags {
    UnicodeFoldFlags {
        kelvin: Flag::Lowered,
        long_s: Flag::Lowered,
    }
}

/// Unions two `UnicodeFoldFlags` values.
pub(super) const fn merge_folds(lhs: UnicodeFoldFlags, rhs: UnicodeFoldFlags) -> UnicodeFoldFlags {
    let kelvin = if matches!(lhs.kelvin, Flag::Raised) || matches!(rhs.kelvin, Flag::Raised) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let long_s = if matches!(lhs.long_s, Flag::Raised) || matches!(rhs.long_s, Flag::Raised) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    UnicodeFoldFlags { kelvin, long_s }
}

/// Zero-allocation empty word buffer constant.
const EMPTY_WORD_BUF: FusedWordBuf = FusedWordBuf {
    data: ByteVec(Vec::new()),
    ends: Vec::new(),
};

/// Creates an empty word buffer without allocating.
pub(super) const fn empty_word_buf() -> FusedWordBuf {
    EMPTY_WORD_BUF
}

/// Creates an empty word run with lowered fold flags without allocating.
const fn empty_word_run() -> WordRun {
    WordRun {
        words: EMPTY_WORD_BUF,
        folds: lowered_folds(),
    }
}

/// Returns [`Flag::Raised`] if at least one word is present and every word is non-empty.
fn word_buf_all_non_empty(buf: &FusedWordBuf) -> Flag {
    if buf.ends.is_empty() {
        return Flag::Lowered;
    }
    let mut start = 0_usize;
    for &end in &buf.ends {
        if end.0 <= start {
            return Flag::Lowered;
        }
        start = end.0;
    }
    Flag::Raised
}

/// Appends the ASCII-lowercased bytes of `lit` into a recycled buffer and pushes `NodeExtract::Exact`.
fn push_lower_literal<'a>(mut state: ReqState<'a>, lit: CompilerBytes<'_>) -> ReqState<'a> {
    let mut buf = state.pool.pop().unwrap_or(EMPTY_WORD_BUF);
    buf.data.0.clear();
    buf.ends.clear();
    buf.data.0.extend(lit.0.iter().map(|&byte| {
        if byte.is_ascii_uppercase() {
            byte + 32
        } else {
            byte
        }
    }));
    buf.ends.push(Count(buf.data.0.len()));
    state.results.push(NodeExtract::Exact(WordRun {
        words: buf,
        folds: lowered_folds(),
    }));
    state
}

/// Extracts a small (`1..=4`) ASCII-lowercase byte set from `cls` into a recycled buffer.
fn push_ascii_ci_byte_class<'a>(mut state: ReqState<'a>, cls: &ClassBytes) -> ReqState<'a> {
    let mut raw_mask = 0_u128;
    for range in cls.iter() {
        let start = range.start();
        let end = range.end();
        if end >= 128 || start > end {
            state.results.push(NodeExtract::None);
            return state;
        }
        let width = u32::from(end - start) + 1;
        let bits = if width >= 128 {
            u128::MAX
        } else {
            ((1_u128 << width) - 1) << u32::from(start)
        };
        raw_mask |= bits;
    }
    let upper = raw_mask & UPPER_ASCII_MASK;
    let lowered = (raw_mask & !UPPER_ASCII_MASK) | (upper << 32_u32);
    let count = lowered.count_ones();
    if count == 0 || count > 4 {
        state.results.push(NodeExtract::None);
        return state;
    }
    let mut buf = state.pool.pop().unwrap_or(EMPTY_WORD_BUF);
    buf.data.0.clear();
    buf.ends.clear();
    for byte in 0_u8..128_u8 {
        if (lowered & (1_u128 << u32::from(byte))) != 0 {
            buf.data.0.push(byte);
            buf.ends.push(Count(buf.data.0.len()));
        }
    }
    state.results.push(NodeExtract::Exact(WordRun {
        words: buf,
        folds: lowered_folds(),
    }));
    state
}

/// Extracts a small (`1..=8`) ASCII-lowercase or exact UTF-8 set from `cls` into a recycled buffer.
fn push_ascii_ci_unicode_class<'a>(mut state: ReqState<'a>, cls: &ClassUnicode) -> ReqState<'a> {
    let mut ascii_mask = 0_u128;
    let mut local_folds = lowered_folds();
    let mut non_ascii_starts = [0_u32; 8];
    let mut non_ascii_ends = [0_u32; 8];
    let mut non_ascii_range_len = 0_usize;
    let mut non_ascii_words = 0_u32;
    for range in cls.iter() {
        let start = u32::from(range.start());
        let end = u32::from(range.end());
        if start == 0x212a && end == 0x212a {
            local_folds.kelvin = Flag::Raised;
            ascii_mask |= 1_u128 << u32::from(b'k');
            continue;
        }
        if start == 0x017f && end == 0x017f {
            local_folds.long_s = Flag::Raised;
            ascii_mask |= 1_u128 << u32::from(b's');
            continue;
        }
        if end >= 128 {
            let span = end.saturating_sub(start).saturating_add(1);
            if span > 5 || non_ascii_words.saturating_add(span) > 8 || non_ascii_range_len >= 8 {
                state.results.push(NodeExtract::None);
                return state;
            }
            if let Some(slot) = non_ascii_starts.get_mut(non_ascii_range_len) {
                *slot = start;
            }
            if let Some(slot) = non_ascii_ends.get_mut(non_ascii_range_len) {
                *slot = end;
            }
            non_ascii_range_len += 1;
            non_ascii_words += span;
            continue;
        }
        if let (Ok(start_b), Ok(end_b)) = (u8::try_from(start), u8::try_from(end))
            && start_b <= end_b
        {
            let width = u32::from(end_b - start_b) + 1;
            let bits = if width >= 128 {
                u128::MAX
            } else {
                ((1_u128 << width) - 1) << u32::from(start_b)
            };
            ascii_mask |= bits;
        }
    }
    let upper = ascii_mask & UPPER_ASCII_MASK;
    let lowered = (ascii_mask & !UPPER_ASCII_MASK) | (upper << 32_u32);
    let ascii_count = lowered.count_ones();
    let total = ascii_count.saturating_add(non_ascii_words);
    if total == 0 || total > 8 {
        state.results.push(NodeExtract::None);
        return state;
    }
    let mut buf = state.pool.pop().unwrap_or(EMPTY_WORD_BUF);
    buf.data.0.clear();
    buf.ends.clear();
    for byte in 0_u8..128_u8 {
        if (lowered & (1_u128 << u32::from(byte))) != 0 {
            buf.data.0.push(byte);
            buf.ends.push(Count(buf.data.0.len()));
        }
    }
    let mut range_idx = 0_usize;
    let mut cur_code = if non_ascii_range_len > 0 {
        non_ascii_starts[0]
    } else {
        0
    };
    for step in 0..non_ascii_words {
        if step >= 8 || range_idx >= non_ascii_range_len {
            break;
        }
        let Some(ch) = char::from_u32(cur_code) else {
            buf.data.0.clear();
            buf.ends.clear();
            if state.pool.len() < MAX_POOL_BUFS {
                state.pool.push(buf);
            }
            state.results.push(NodeExtract::None);
            return state;
        };
        let mut enc_buf = [0_u8; 4];
        let enc = ch.encode_utf8(&mut enc_buf).as_bytes();
        buf.data.0.extend_from_slice(enc);
        buf.ends.push(Count(buf.data.0.len()));
        let Some(&range_end) = non_ascii_ends.get(range_idx) else {
            break;
        };
        if cur_code < range_end {
            cur_code += 1;
        } else {
            range_idx += 1;
            if let Some(&next_start) = non_ascii_starts.get(range_idx) {
                cur_code = next_start;
            }
        }
    }
    state.results.push(NodeExtract::Exact(WordRun {
        words: buf,
        folds: local_folds,
    }));
    state
}

/// Computes the Cartesian concatenation of `lhs` and `rhs` into `state.work_buf`.
fn cartesian_join_into_work<'a>(
    mut state: ReqState<'a>,
    lhs: &FusedWordBuf,
    rhs: &FusedWordBuf,
) -> ReqState<'a> {
    let rhs_len = rhs.ends.len();
    let total = lhs.ends.len().saturating_mul(rhs_len);
    let expected_bytes = lhs
        .data
        .0
        .len()
        .saturating_mul(rhs_len)
        .saturating_add(rhs.data.0.len().saturating_mul(lhs.ends.len()));
    state.work_buf.data.0.clear();
    let target_bytes = expected_bytes.min(MAX_WORK_BUF_BYTES);
    if state.work_buf.data.0.capacity() > MAX_WORK_BUF_BYTES
        || (state.work_buf.data.0.capacity() > MIN_COMPACT_BUF_BYTES
            && state.work_buf.data.0.capacity() > target_bytes.saturating_mul(4))
    {
        state
            .work_buf
            .data
            .0
            .shrink_to(target_bytes.max(MIN_COMPACT_BUF_BYTES));
    }
    state.work_buf.ends.clear();
    let target_ends = total.min(MAX_WORD_BUF_ENDS);
    if state.work_buf.ends.capacity() > MAX_WORD_BUF_ENDS
        || (state.work_buf.ends.capacity() > MIN_COMPACT_BUF_ENDS
            && state.work_buf.ends.capacity() > target_ends.saturating_mul(4))
    {
        state
            .work_buf
            .ends
            .shrink_to(target_ends.max(MIN_COMPACT_BUF_ENDS));
    }
    for idx in 0..total {
        let l_idx = idx / rhs_len;
        let r_idx = idx % rhs_len;
        let l_start = if let Some(prev) = l_idx.checked_sub(1)
            && let Some(&end) = lhs.ends.get(prev)
        {
            end.0
        } else {
            0
        };
        let l_end = if let Some(&end) = lhs.ends.get(l_idx) {
            end.0
        } else {
            l_start
        };
        if let Some(prefix) = lhs.data.0.get(l_start..l_end) {
            state.work_buf.data.0.extend_from_slice(prefix);
        }
        let r_start = if let Some(prev) = r_idx.checked_sub(1)
            && let Some(&end) = rhs.ends.get(prev)
        {
            end.0
        } else {
            0
        };
        let r_end = if let Some(&end) = rhs.ends.get(r_idx) {
            end.0
        } else {
            r_start
        };
        if let Some(part) = rhs.data.0.get(r_start..r_end) {
            state.work_buf.data.0.extend_from_slice(part);
        }
        state.work_buf.ends.push(Count(state.work_buf.data.0.len()));
    }
    state
}

/// Inserts word `idx` of `src` into `state.work_buf` if unseen, setting `merge_overflow` past `limit`.
fn insert_unique_work_word<'a>(
    mut state: ReqState<'a>,
    src: &FusedWordBuf,
    idx: Count,
) -> ReqState<'a> {
    let w_start = if let Some(prev) = idx.0.checked_sub(1)
        && let Some(&end) = src.ends.get(prev)
    {
        end.0
    } else {
        0
    };
    let w_end = if let Some(&end) = src.ends.get(idx.0) {
        end.0
    } else {
        w_start
    };
    let Some(needle) = src.data.0.get(w_start..w_end) else {
        return state;
    };
    let mut raw_hash = 0xcbf2_9ce4_8422_2325_u64;
    for &byte in needle {
        raw_hash ^= u64::from(byte);
        raw_hash = raw_hash.wrapping_mul(0x0100_0000_01b3_u64);
    }
    let hash = WordHash(raw_hash);
    let mut already_seen = Flag::Lowered;
    if let Some(&head) = state.seen_heads.get(&hash) {
        let mut cur = SeenChainNext::Entry(head);
        for _ in 0..state.seen_entries.len() {
            let SeenChainNext::Entry(entry_idx) = cur else {
                break;
            };
            let Some(&entry) = state.seen_entries.get(entry_idx.0) else {
                break;
            };
            if let Some(existing) = state.work_buf.data.0.get(entry.start.0..entry.end.0)
                && existing == needle
            {
                already_seen = Flag::Raised;
                break;
            }
            cur = entry.next;
        }
    }
    if already_seen == Flag::Raised {
        return state;
    }
    if state.work_buf.ends.len() >= state.limit.0 {
        state.merge_overflow = Flag::Raised;
        return state;
    }
    let out_start = Count(state.work_buf.data.0.len());
    state.work_buf.data.0.extend_from_slice(needle);
    let out_end = Count(state.work_buf.data.0.len());
    let entry_idx = Count(state.seen_entries.len());
    let prev_head = match state.seen_heads.insert(hash, entry_idx) {
        Some(prev) => SeenChainNext::Entry(prev),
        None => SeenChainNext::End,
    };
    state.seen_entries.push(SeenWordEntry {
        start: out_start,
        end: out_end,
        next: prev_head,
    });
    state.work_buf.ends.push(out_end);
    state
}

/// Adopts `cand` into `best` if its minimum word length strictly improves on `best`.
fn consider_best_run(best: BestExtract, cand: WordRun) -> BestExtract {
    let mut cand_min = usize::MAX;
    let mut start = 0_usize;
    for &end in &cand.words.ends {
        let len = end.0.saturating_sub(start);
        if len < cand_min {
            cand_min = len;
        }
        start = end.0;
    }
    let cand_min = if cand_min == usize::MAX { 0 } else { cand_min };
    let prev_min = match &best {
        BestExtract::None => 0,
        BestExtract::Found { min_len, .. } => min_len.0,
    };
    if cand_min > prev_min {
        BestExtract::Found {
            run: cand,
            min_len: Count(cand_min),
        }
    } else {
        best
    }
}

/// Handles `ReqFrame::Enter` for one HIR node in O(1) tree visits.
fn step_enter<'a>(mut state: ReqState<'a>, hir: &'a Hir) -> ReqState<'a> {
    match hir.kind() {
        HirKind::Capture(cap) => state.stack.push(ReqFrame::Enter(&cap.sub)),
        HirKind::Repetition(rep) if rep.min >= 1 => {
            state.stack.push(ReqFrame::DowngradeExact);
            state.stack.push(ReqFrame::Enter(&rep.sub));
        }
        HirKind::Alternation(subs) if !subs.is_empty() => {
            if let Some(first) = subs.first() {
                state.stack.push(ReqFrame::AltMerge {
                    subs,
                    next_idx: Count(1),
                    acc: AltAcc::Empty,
                });
                state.stack.push(ReqFrame::Enter(first));
            } else {
                state.results.push(NodeExtract::None);
            }
        }
        HirKind::Concat(subs) => {
            if subs.is_empty() {
                state.results.push(NodeExtract::None);
            } else {
                state.stack.push(ReqFrame::ConcatStep(ConcatProgress {
                    subs,
                    idx: Count(0),
                    best: BestExtract::None,
                    cur: empty_word_run(),
                    all_exact: Flag::Raised,
                }));
            }
        }
        HirKind::Literal(lit) if !lit.0.is_empty() => {
            state = push_lower_literal(state, CompilerBytes(&lit.0));
        }
        HirKind::Class(Class::Bytes(cls)) => {
            state = push_ascii_ci_byte_class(state, cls);
        }
        HirKind::Class(Class::Unicode(cls)) => {
            state = push_ascii_ci_unicode_class(state, cls);
        }
        HirKind::Empty
        | HirKind::Literal(_)
        | HirKind::Look(_)
        | HirKind::Repetition(_)
        | HirKind::Alternation(_) => state.results.push(NodeExtract::None),
    }
    state
}

/// Handles `ReqFrame::AltMerge` by unioning the popped branch result into `acc` and recycling dead buffers.
fn step_alt_merge<'a>(
    mut state: ReqState<'a>,
    subs: &'a [Hir],
    next_idx: Count,
    acc: AltAcc,
) -> ReqState<'a> {
    let (part, part_exact) = match state.results.pop() {
        Some(NodeExtract::Exact(run)) => (run, Flag::Raised),
        Some(NodeExtract::Required(run)) => (run, Flag::Lowered),
        Some(NodeExtract::None) | None => {
            state.results.push(NodeExtract::None);
            return state;
        }
    };
    let (run, all_exact) = match acc {
        AltAcc::Empty => {
            if part.words.ends.len() > state.limit.0 {
                state.results.push(NodeExtract::None);
                return state;
            }
            (part, part_exact)
        }
        AltAcc::Merged {
            mut run,
            mut all_exact,
        } => {
            state.work_buf.data.0.clear();
            if state.work_buf.data.0.capacity() > MAX_WORK_BUF_BYTES {
                state.work_buf.data.0.shrink_to(MAX_WORK_BUF_BYTES);
            }
            state.work_buf.ends.clear();
            if state.work_buf.ends.capacity() > MAX_WORD_BUF_ENDS {
                state.work_buf.ends.shrink_to(MAX_WORD_BUF_ENDS);
            }
            state.seen_heads.clear();
            if state.seen_heads.capacity() > MAX_WORD_BUF_ENDS {
                state.seen_heads.shrink_to(MAX_WORD_BUF_ENDS);
            }
            state.seen_entries.clear();
            if state.seen_entries.capacity() > MAX_WORD_BUF_ENDS {
                state.seen_entries.shrink_to(MAX_WORD_BUF_ENDS);
            }
            state.merge_overflow = Flag::Lowered;
            for idx in 0..run.words.ends.len() {
                state = insert_unique_work_word(state, &run.words, Count(idx));
                if state.merge_overflow == Flag::Raised {
                    break;
                }
            }
            if state.merge_overflow == Flag::Lowered {
                for idx in 0..part.words.ends.len() {
                    state = insert_unique_work_word(state, &part.words, Count(idx));
                    if state.merge_overflow == Flag::Raised {
                        break;
                    }
                }
            }
            let mut dead_part = part.words;
            dead_part.data.0.clear();
            dead_part.ends.clear();
            if state.pool.len() < MAX_POOL_BUFS
                && dead_part.data.0.capacity() <= MAX_POOL_BUF_BYTES
                && dead_part.ends.capacity() <= MAX_WORD_BUF_ENDS
            {
                state.pool.push(dead_part);
            }
            if state.merge_overflow == Flag::Raised || state.work_buf.ends.is_empty() {
                state.results.push(NodeExtract::None);
                return state;
            }
            mem::swap(&mut run.words, &mut state.work_buf);
            run.words = compact_word_buf_if_oversized(run.words);
            run.folds = merge_folds(run.folds, part.folds);
            if part_exact == Flag::Lowered {
                all_exact = Flag::Lowered;
            }
            (run, all_exact)
        }
    };
    if let Some(next_sub) = subs.get(next_idx.0) {
        let mut run = run;
        run.words = compact_word_buf_if_oversized(run.words);
        state.stack.push(ReqFrame::AltMerge {
            subs,
            next_idx: Count(next_idx.0 + 1),
            acc: AltAcc::Merged { run, all_exact },
        });
        state.stack.push(ReqFrame::Enter(next_sub));
    } else if all_exact == Flag::Raised && word_buf_all_non_empty(&run.words) == Flag::Raised {
        state.results.push(NodeExtract::Exact(run));
    } else {
        state.results.push(NodeExtract::Required(run));
    }
    state
}

/// Handles `ReqFrame::ConcatStep` for element `progress.idx` of a concatenation sequence.
fn step_concat<'a>(mut state: ReqState<'a>, mut progress: ConcatProgress<'a>) -> ReqState<'a> {
    let Some(sub) = progress.subs.get(progress.idx.0) else {
        if progress.all_exact == Flag::Raised
            && !progress.cur.words.ends.is_empty()
            && word_buf_all_non_empty(&progress.cur.words) == Flag::Raised
        {
            state.results.push(NodeExtract::Exact(progress.cur));
            return state;
        }
        if !progress.cur.words.ends.is_empty() {
            progress.best = consider_best_run(progress.best, progress.cur);
        }
        match progress.best {
            BestExtract::Found { run, .. } => state.results.push(NodeExtract::Required(run)),
            BestExtract::None => state.results.push(NodeExtract::None),
        }
        return state;
    };
    if matches!(sub.kind(), HirKind::Empty | HirKind::Look(_)) {
        progress.idx.0 += 1;
        progress.all_exact = Flag::Lowered;
        state.stack.push(ReqFrame::ConcatStep(progress));
        return state;
    }
    progress.idx.0 += 1;
    state.stack.push(ReqFrame::ConcatConsume(progress));
    state.stack.push(ReqFrame::Enter(sub));
    state
}

/// Handles `ReqFrame::ConcatConsume` after a concatenation child finishes, recycling consumed buffers.
fn step_concat_consume<'a>(
    mut state: ReqState<'a>,
    mut progress: ConcatProgress<'a>,
) -> ReqState<'a> {
    match state.results.pop() {
        Some(NodeExtract::Exact(mut parts)) => {
            let cur_len = progress.cur.words.ends.len();
            if cur_len == 0 {
                parts.words = compact_word_buf_if_oversized(parts.words);
                progress.cur = parts;
            } else if cur_len.saturating_mul(parts.words.ends.len()) <= state.limit.0 {
                state = cartesian_join_into_work(state, &progress.cur.words, &parts.words);
                mem::swap(&mut progress.cur.words, &mut state.work_buf);
                progress.cur.words = compact_word_buf_if_oversized(progress.cur.words);
                let mut dead_parts = parts.words;
                dead_parts.data.0.clear();
                dead_parts.ends.clear();
                if state.pool.len() < MAX_POOL_BUFS
                    && dead_parts.data.0.capacity() <= MAX_POOL_BUF_BYTES
                    && dead_parts.ends.capacity() <= MAX_WORD_BUF_ENDS
                {
                    state.pool.push(dead_parts);
                }
                progress.cur.folds = merge_folds(progress.cur.folds, parts.folds);
            } else {
                progress.all_exact = Flag::Lowered;
                progress.best = consider_best_run(progress.best, progress.cur);
                parts.words = compact_word_buf_if_oversized(parts.words);
                progress.cur = parts;
            }
        }
        other => {
            progress.all_exact = Flag::Lowered;
            if !progress.cur.words.ends.is_empty() {
                let taken = mem::replace(&mut progress.cur, empty_word_run());
                progress.best = consider_best_run(progress.best, taken);
            }
            if let Some(NodeExtract::Required(mut sub_run)) = other {
                sub_run.words = compact_word_buf_if_oversized(sub_run.words);
                progress.best = consider_best_run(progress.best, sub_run);
            }
        }
    }
    state.stack.push(ReqFrame::ConcatStep(progress));
    state
}

/// Computes total byte capacity across all live and pooled word buffers in `state` (test instrumentation).
#[cfg(test)]
fn live_word_buf_bytes(state: &ReqState<'_>) -> Count {
    let mut total = state.work_buf.data.0.capacity();
    for buf in &state.pool {
        total = total.saturating_add(buf.data.0.capacity());
    }
    for res in &state.results {
        if let NodeExtract::Exact(run) | NodeExtract::Required(run) = res {
            total = total.saturating_add(run.words.data.0.capacity());
        }
    }
    for frame in &state.stack {
        if let ReqFrame::AltMerge {
            acc: AltAcc::Merged { run, .. },
            ..
        } = frame
        {
            total = total.saturating_add(run.words.data.0.capacity());
        } else if let ReqFrame::ConcatStep(prog) | ReqFrame::ConcatConsume(prog) = frame {
            total = total.saturating_add(prog.cur.words.data.0.capacity());
            if let BestExtract::Found { run, .. } = &prog.best {
                total = total.saturating_add(run.words.data.0.capacity());
            }
        }
    }
    Count(total)
}

/// Initializes an iterative literal-extraction state rooted at `root`.
fn init_req_state(root: &Hir, limit: Count) -> ReqState<'_> {
    ReqState {
        limit,
        stack: vec![ReqFrame::Enter(root)],
        results: Vec::with_capacity(16),
        pool: Vec::with_capacity(MAX_POOL_BUFS),
        work_buf: empty_word_buf(),
        merge_overflow: Flag::Lowered,
        seen_heads: FxHashMap::with_hasher(FxBuildHasher),
        seen_entries: Vec::new(),
        #[cfg(test)]
        peak_buf_bytes: Count(0),
    }
}

/// Shrinks any retained literal word buffer to fit its exact final byte and offset lengths.
fn compact_extract(mut extract: NodeExtract) -> NodeExtract {
    if let NodeExtract::Exact(run) | NodeExtract::Required(run) = &mut extract {
        run.words.data.0.shrink_to_fit();
        run.words.ends.shrink_to_fit();
    }
    extract
}

/// Downgrades the top `NodeExtract::Exact` result on `state.results` to `NodeExtract::Required`.
fn step_downgrade_exact(mut state: ReqState<'_>) -> ReqState<'_> {
    if let Some(res) = state.results.pop() {
        state.results.push(match res {
            NodeExtract::Exact(run) | NodeExtract::Required(run) => NodeExtract::Required(run),
            NodeExtract::None => NodeExtract::None,
        });
    }
    state
}

/// Extract a sound necessary set of lowercase ASCII substrings required by `root`.
pub(super) fn extract_required_ascii_ci_literals(root: &Hir, limit: Count) -> NodeExtract {
    let mut state = init_req_state(root, limit);
    while let Some(frame) = state.stack.pop() {
        state = match frame {
            ReqFrame::Enter(hir) => step_enter(state, hir),
            ReqFrame::DowngradeExact => step_downgrade_exact(state),
            ReqFrame::AltMerge {
                subs,
                next_idx,
                acc,
            } => step_alt_merge(state, subs, next_idx, acc),
            ReqFrame::ConcatStep(progress) => step_concat(state, progress),
            ReqFrame::ConcatConsume(progress) => step_concat_consume(state, progress),
        };
    }
    state
        .results
        .pop()
        .map_or(NodeExtract::None, compact_extract)
}

/// Test-only entrypoint returning both the extracted literals and peak word-buffer bytes observed.
#[cfg(test)]
pub(super) fn extract_required_ascii_ci_literals_with_peak_for_test(
    root: &Hir,
    limit: Count,
) -> RequiredLiteralsPeak {
    let mut state = init_req_state(root, limit);
    while let Some(frame) = state.stack.pop() {
        state = match frame {
            ReqFrame::Enter(hir) => step_enter(state, hir),
            ReqFrame::DowngradeExact => step_downgrade_exact(state),
            ReqFrame::AltMerge {
                subs,
                next_idx,
                acc,
            } => step_alt_merge(state, subs, next_idx, acc),
            ReqFrame::ConcatStep(progress) => step_concat(state, progress),
            ReqFrame::ConcatConsume(progress) => step_concat_consume(state, progress),
        };
        let cur_bytes = live_word_buf_bytes(&state);
        if cur_bytes.0 > state.peak_buf_bytes.0 {
            state.peak_buf_bytes = cur_bytes;
        }
    }
    let peak_buf_bytes = state.peak_buf_bytes;
    let extract = state
        .results
        .pop()
        .map_or(NodeExtract::None, compact_extract);
    RequiredLiteralsPeak {
        extract,
        peak_buf_bytes,
    }
}
