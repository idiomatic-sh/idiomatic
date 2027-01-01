//! Single-pass iterative lowercase ASCII literal extraction for fused `RegexSet` Aho-Corasick prefilters.

use crate::direct_match::concepts::compiler_screening::types::{
    AltAcc, BestExtract, ByteVec, ConcatProgress, FusedWordBuf, NodeExtract, ReqFrame, ReqState,
    UnicodeFoldFlags, WordRun,
};
use crate::direct_match::concepts::compiler_shape::types::CompilerBytes;
use regex_syntax::hir::{Class, ClassBytes, ClassUnicode, Hir, HirKind};
use ryo_language::{Count, Flag};
use std::collections::BTreeSet;
use std::mem;

/// Bitmask of ASCII uppercase letters `b'A'..=b'Z'` (bytes `65..=90`) within a 128-bit mask.
const UPPER_ASCII_MASK: u128 = ((1_u128 << 26) - 1) << 65_u32;
/// Retained byte-capacity cap for reusable `FusedWordBuf` scratch buffers.
const MAX_WORD_BUF_BYTES: usize = 16_384;
/// Retained word-count cap for reusable `FusedWordBuf` scratch buffers.
const MAX_WORD_BUF_ENDS: usize = 512;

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

/// Zero-allocation empty word run constant.
const EMPTY_WORD_RUN: WordRun = WordRun {
    words: EMPTY_WORD_BUF,
    folds: UnicodeFoldFlags {
        kelvin: Flag::Lowered,
        long_s: Flag::Lowered,
    },
};

/// Creates an empty word buffer without allocating.
pub(super) const fn empty_word_buf() -> FusedWordBuf {
    EMPTY_WORD_BUF
}

/// Creates an empty word run with lowered fold flags without allocating.
const fn empty_word_run() -> WordRun {
    EMPTY_WORD_RUN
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

/// Constructs a single-word buffer containing the ASCII-lowercased bytes of `lit`.
fn word_buf_from_lower_literal(lit: CompilerBytes<'_>) -> FusedWordBuf {
    let data: Vec<u8> = lit
        .0
        .iter()
        .map(|&byte| {
            if byte.is_ascii_uppercase() {
                byte + 32
            } else {
                byte
            }
        })
        .collect();
    let len = data.len();
    FusedWordBuf {
        data: ByteVec(data),
        ends: vec![Count(len)],
    }
}

/// Extracts a small (`1..=4`) ASCII-lowercase byte set from `cls`.
fn extract_ascii_ci_byte_class(cls: &ClassBytes) -> NodeExtract {
    let mut raw_mask = 0_u128;
    for range in cls.iter() {
        let start = range.start();
        let end = range.end();
        if end >= 128 || start > end {
            return NodeExtract::None;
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
        return NodeExtract::None;
    }
    let mut data_buf = [0_u8; 4];
    let mut ends_buf = [Count(0); 4];
    let mut len = 0_usize;
    for byte in 0_u8..128_u8 {
        if (lowered & (1_u128 << u32::from(byte))) != 0 {
            if let Some(slot) = data_buf.get_mut(len) {
                *slot = byte;
            }
            len += 1;
            if let Some(slot) = ends_buf.get_mut(len - 1) {
                *slot = Count(len);
            }
        }
    }
    NodeExtract::Exact(WordRun {
        words: FusedWordBuf {
            data: ByteVec(Vec::from(&data_buf[..len])),
            ends: Vec::from(&ends_buf[..len]),
        },
        folds: lowered_folds(),
    })
}

/// Extracts a small (`1..=8`) ASCII-lowercase or exact UTF-8 set from `cls`.
fn extract_ascii_ci_unicode_class(cls: &ClassUnicode) -> NodeExtract {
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
                return NodeExtract::None;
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
        return NodeExtract::None;
    }
    let mut data_buf = [0_u8; 32];
    let mut data_len = 0_usize;
    let mut ends_buf = [Count(0); 8];
    let mut ends_len = 0_usize;
    for byte in 0_u8..128_u8 {
        if (lowered & (1_u128 << u32::from(byte))) != 0 {
            if let Some(slot) = data_buf.get_mut(data_len) {
                *slot = byte;
            }
            data_len += 1;
            if let Some(slot) = ends_buf.get_mut(ends_len) {
                *slot = Count(data_len);
            }
            ends_len += 1;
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
            return NodeExtract::None;
        };
        let mut enc_buf = [0_u8; 4];
        let enc = ch.encode_utf8(&mut enc_buf).as_bytes();
        let next_len = data_len + enc.len();
        if let Some(dst) = data_buf.get_mut(data_len..next_len) {
            dst.copy_from_slice(enc);
        }
        data_len = next_len;
        if let Some(slot) = ends_buf.get_mut(ends_len) {
            *slot = Count(data_len);
        }
        ends_len += 1;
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
    NodeExtract::Exact(WordRun {
        words: FusedWordBuf {
            data: ByteVec(Vec::from(&data_buf[..data_len])),
            ends: Vec::from(&ends_buf[..ends_len]),
        },
        folds: local_folds,
    })
}

/// Computes the Cartesian concatenation of `lhs` and `rhs` into `out` in a single flat loop.
fn cartesian_join_from(
    mut out: FusedWordBuf,
    lhs: &FusedWordBuf,
    rhs: &FusedWordBuf,
) -> FusedWordBuf {
    out.data.0.clear();
    out.data.0.shrink_to(MAX_WORD_BUF_BYTES);
    out.ends.clear();
    out.ends.shrink_to(MAX_WORD_BUF_ENDS);
    let rhs_len = rhs.ends.len();
    let total = lhs.ends.len().saturating_mul(rhs_len);
    for idx in 0..total {
        let l_idx = idx / rhs_len;
        let r_idx = idx % rhs_len;
        let l_start = match l_idx.checked_sub(1) {
            Some(prev) => match lhs.ends.get(prev) {
                Some(&end) => end.0,
                None => 0,
            },
            None => 0,
        };
        let l_end = match lhs.ends.get(l_idx) {
            Some(&end) => end.0,
            None => l_start,
        };
        if let Some(prefix) = lhs.data.0.get(l_start..l_end) {
            out.data.0.extend_from_slice(prefix);
        }
        let r_start = match r_idx.checked_sub(1) {
            Some(prev) => match rhs.ends.get(prev) {
                Some(&end) => end.0,
                None => 0,
            },
            None => 0,
        };
        let r_end = match rhs.ends.get(r_idx) {
            Some(&end) => end.0,
            None => r_start,
        };
        if let Some(part) = rhs.data.0.get(r_start..r_end) {
            out.data.0.extend_from_slice(part);
        }
        out.ends.push(Count(out.data.0.len()));
    }
    out
}

/// Unions and deduplicates `lhs` and `rhs` into `out`; empties `out.ends` if `len > limit`.
fn union_from(
    mut out: FusedWordBuf,
    lhs: &FusedWordBuf,
    rhs: &FusedWordBuf,
    limit: Count,
) -> FusedWordBuf {
    out.data.0.clear();
    out.data.0.shrink_to(MAX_WORD_BUF_BYTES);
    out.ends.clear();
    out.ends.shrink_to(MAX_WORD_BUF_ENDS);
    let mut seen: BTreeSet<CompilerBytes<'_>> = BTreeSet::new();
    let mut l_start = 0_usize;
    for &l_end in &lhs.ends {
        let word = match lhs.data.0.get(l_start..l_end.0) {
            Some(slice) => slice,
            None => &[],
        };
        l_start = l_end.0;
        if seen.insert(CompilerBytes(word)) {
            out.data.0.extend_from_slice(word);
            out.ends.push(Count(out.data.0.len()));
            if out.ends.len() > limit.0 {
                out.ends.clear();
                return out;
            }
        }
    }
    let mut r_start = 0_usize;
    for &r_end in &rhs.ends {
        let word = match rhs.data.0.get(r_start..r_end.0) {
            Some(slice) => slice,
            None => &[],
        };
        r_start = r_end.0;
        if seen.insert(CompilerBytes(word)) {
            out.data.0.extend_from_slice(word);
            out.ends.push(Count(out.data.0.len()));
            if out.ends.len() > limit.0 {
                out.ends.clear();
                return out;
            }
        }
    }
    out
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
            state.results.push(NodeExtract::Exact(WordRun {
                words: word_buf_from_lower_literal(CompilerBytes(&lit.0)),
                folds: lowered_folds(),
            }));
        }
        HirKind::Class(Class::Bytes(cls)) => {
            state.results.push(extract_ascii_ci_byte_class(cls));
        }
        HirKind::Class(Class::Unicode(cls)) => {
            state.results.push(extract_ascii_ci_unicode_class(cls));
        }
        HirKind::Empty
        | HirKind::Literal(_)
        | HirKind::Look(_)
        | HirKind::Repetition(_)
        | HirKind::Alternation(_) => state.results.push(NodeExtract::None),
    }
    state
}

/// Handles `ReqFrame::AltMerge` by unioning the popped branch result into `acc`.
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
            let scratch = mem::replace(&mut state.scratch, empty_word_buf());
            state.scratch = union_from(scratch, &run.words, &part.words, state.limit);
            if state.scratch.ends.is_empty() {
                state.results.push(NodeExtract::None);
                return state;
            }
            mem::swap(&mut run.words, &mut state.scratch);
            run.folds = merge_folds(run.folds, part.folds);
            if part_exact == Flag::Lowered {
                all_exact = Flag::Lowered;
            }
            (run, all_exact)
        }
    };
    if let Some(next_sub) = subs.get(next_idx.0) {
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

/// Handles `ReqFrame::ConcatConsume` after a concatenation child finishes.
fn step_concat_consume<'a>(
    mut state: ReqState<'a>,
    mut progress: ConcatProgress<'a>,
) -> ReqState<'a> {
    match state.results.pop() {
        Some(NodeExtract::Exact(parts)) => {
            if progress.cur.words.ends.is_empty() {
                progress.cur = parts;
            } else if progress
                .cur
                .words
                .ends
                .len()
                .saturating_mul(parts.words.ends.len())
                <= state.limit.0
            {
                let scratch = mem::replace(&mut state.scratch, empty_word_buf());
                state.scratch = cartesian_join_from(scratch, &progress.cur.words, &parts.words);
                mem::swap(&mut progress.cur.words, &mut state.scratch);
                progress.cur.folds = merge_folds(progress.cur.folds, parts.folds);
            } else {
                progress.all_exact = Flag::Lowered;
                progress.best = consider_best_run(progress.best, progress.cur);
                progress.cur = parts;
            }
        }
        Some(NodeExtract::Required(sub_run)) => {
            progress.all_exact = Flag::Lowered;
            if !progress.cur.words.ends.is_empty() {
                let taken = mem::replace(&mut progress.cur, empty_word_run());
                progress.best = consider_best_run(progress.best, taken);
            }
            progress.best = consider_best_run(progress.best, sub_run);
        }
        Some(NodeExtract::None) | None => {
            progress.all_exact = Flag::Lowered;
            if !progress.cur.words.ends.is_empty() {
                let taken = mem::replace(&mut progress.cur, empty_word_run());
                progress.best = consider_best_run(progress.best, taken);
            }
        }
    }
    state.stack.push(ReqFrame::ConcatStep(progress));
    state
}

/// Extract a sound necessary set of lowercase ASCII substrings required by `root`.
pub(super) fn extract_required_ascii_ci_literals(root: &Hir, limit: Count) -> NodeExtract {
    let mut stack = Vec::with_capacity(16);
    stack.push(ReqFrame::Enter(root));
    let mut state = ReqState {
        limit,
        stack,
        results: Vec::with_capacity(16),
        scratch: empty_word_buf(),
    };
    while let Some(frame) = state.stack.pop() {
        match frame {
            ReqFrame::Enter(hir) => state = step_enter(state, hir),
            ReqFrame::DowngradeExact => match state.results.pop() {
                Some(NodeExtract::Exact(run)) => state.results.push(NodeExtract::Required(run)),
                Some(other) => state.results.push(other),
                None => {}
            },
            ReqFrame::AltMerge {
                subs,
                next_idx,
                acc,
            } => state = step_alt_merge(state, subs, next_idx, acc),
            ReqFrame::ConcatStep(progress) => state = step_concat(state, progress),
            ReqFrame::ConcatConsume(progress) => state = step_concat_consume(state, progress),
        }
    }
    match state.results.pop() {
        Some(result) => result,
        None => NodeExtract::None,
    }
}
