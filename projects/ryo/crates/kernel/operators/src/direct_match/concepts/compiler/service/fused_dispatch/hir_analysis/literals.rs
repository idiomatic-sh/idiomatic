//! Iterative lowercase ASCII literal extraction for fused `RegexSet` Aho-Corasick prefilters.

use super::super::patterns::UnicodeFoldFlags;
use regex_syntax::hir::{Class, ClassBytes, ClassUnicode, Hir, HirKind};
use ryo_language::Flag;
use std::collections::BTreeSet;
use std::mem;

/// Bitmask of ASCII uppercase letters `b'A'..=b'Z'` (bytes `65..=90`) within a 128-bit mask.
const UPPER_ASCII_MASK: u128 = ((1_u128 << 26) - 1) << 65_u32;
/// Retained byte-capacity cap for reusable `WordBuf` scratch buffers.
const MAX_WORD_BUF_BYTES: usize = 16_384;
/// Retained word-count cap for reusable `WordBuf` scratch buffers.
const MAX_WORD_BUF_ENDS: usize = 512;

/// Flat contiguous byte-word buffer avoiding per-word `Vec` allocations during Cartesian joins.
pub(super) struct WordBuf {
    /// Concatenated byte payloads for all stored words.
    data: Vec<u8>,
    /// Exclusive end offset of each word in `data`.
    ends: Vec<usize>,
}

impl WordBuf {
    /// Creates an empty word buffer.
    const fn empty() -> Self {
        Self {
            data: Vec::new(),
            ends: Vec::new(),
        }
    }

    /// Clears all words while bounding retained scratch capacities.
    fn clear(&mut self) {
        self.data.clear();
        self.data.shrink_to(MAX_WORD_BUF_BYTES);
        self.ends.clear();
        self.ends.shrink_to(MAX_WORD_BUF_ENDS);
    }

    /// Returns the number of stored words.
    const fn len(&self) -> usize {
        self.ends.len()
    }

    /// Returns the `idx`-th stored word slice.
    fn word(&self, idx: usize) -> &[u8] {
        let start = idx
            .checked_sub(1)
            .and_then(|prev| self.ends.get(prev).copied())
            .unwrap_or(0);
        let end = self.ends.get(idx).copied().unwrap_or(start);
        self.data.get(start..end).unwrap_or(&[])
    }

    /// Appends a single word slice to the buffer.
    fn push_word(&mut self, word: &[u8]) {
        self.data.extend_from_slice(word);
        self.ends.push(self.data.len());
    }

    /// Returns the minimum byte length across all stored words, or `0` when empty.
    fn min_word_len(&self) -> usize {
        let mut best = usize::MAX;
        let mut start = 0_usize;
        for &end in &self.ends {
            let len = end.saturating_sub(start);
            if len < best {
                best = len;
            }
            start = end;
        }
        if best == usize::MAX { 0 } else { best }
    }

    /// Returns [`Flag::Raised`] if at least one word is present and every word is non-empty.
    fn all_non_empty(&self) -> Flag {
        if self.ends.is_empty() {
            return Flag::Lowered;
        }
        let mut start = 0_usize;
        for &end in &self.ends {
            if end <= start {
                return Flag::Lowered;
            }
            start = end;
        }
        Flag::Raised
    }

    /// Converts all stored words into owned boxed byte slices.
    pub(super) fn into_boxed_words(self) -> Vec<Box<[u8]>> {
        let mut out = Vec::with_capacity(self.ends.len());
        let mut start = 0_usize;
        for end in self.ends {
            let slice = self.data.get(start..end).unwrap_or(&[]);
            out.push(Box::<[u8]>::from(slice));
            start = end;
        }
        out
    }
}

/// Bounded set of required lowercase ASCII byte literals extracted from an HIR node.
pub(super) enum WordBufExtract {
    /// Extraction failed or exceeded the literal budget.
    None,
    /// Necessary lowercase ASCII (or exact UTF-8) literal alternatives.
    Words(WordBuf),
}

/// Computes the 128-bit bitmask covering ASCII bytes `start..=end` (`start <= end < 128`).
fn ascii_range_bits(start: u8, end: u8) -> u128 {
    let width = u32::from(end - start) + 1;
    if width >= 128 {
        u128::MAX
    } else {
        ((1_u128 << width) - 1) << u32::from(start)
    }
}

/// Folds ASCII uppercase bits (`A..=Z`) down onto lowercase bits (`a..=z`) in O(1).
const fn fold_ascii_mask_lower(mask: u128) -> u128 {
    let upper = mask & UPPER_ASCII_MASK;
    (mask & !UPPER_ASCII_MASK) | (upper << 32_u32)
}

/// Extracts a small ASCII-lowercase byte set from a regex byte class.
fn exact_ascii_ci_byte_class(cls: &ClassBytes) -> WordBufExtract {
    let mut raw_mask = 0_u128;
    for range in cls.iter() {
        if range.end() >= 128 || range.start() > range.end() {
            return WordBufExtract::None;
        }
        raw_mask |= ascii_range_bits(range.start(), range.end());
    }
    let lowered = fold_ascii_mask_lower(raw_mask);
    let count = lowered.count_ones();
    if count == 0 || count > 4 {
        return WordBufExtract::None;
    }
    let mut buf = WordBuf::empty();
    let mut bits = lowered;
    while bits != 0 {
        let Ok(byte) = u8::try_from(bits.trailing_zeros()) else {
            break;
        };
        bits &= bits - 1;
        buf.push_word(&[byte]);
    }
    WordBufExtract::Words(buf)
}

/// Inserts a small non-ASCII Unicode code-point range (`end - start <= 4`) into `words`.
fn push_small_unicode_range(start: u32, end: u32, words: &mut BTreeSet<Box<[u8]>>) -> Flag {
    for code in start..=end {
        let Some(ch) = char::from_u32(code) else {
            return Flag::Lowered;
        };
        let mut enc_buf = [0_u8; 4];
        let enc = ch.encode_utf8(&mut enc_buf);
        words.extend([Box::<[u8]>::from(enc.as_bytes())]);
        if words.len() > 8 {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Extracts a small ASCII-lowercase or exact UTF-8 set from a regex Unicode class.
fn exact_ascii_ci_unicode_class(
    cls: &ClassUnicode,
    folds: &mut UnicodeFoldFlags,
) -> WordBufExtract {
    let mut words: BTreeSet<Box<[u8]>> = BTreeSet::new();
    let mut ascii_mask = 0_u128;
    let mut local_folds = UnicodeFoldFlags::lowered();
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
            if end.saturating_sub(start) > 4
                || push_small_unicode_range(start, end, &mut words) == Flag::Lowered
            {
                return WordBufExtract::None;
            }
            continue;
        }
        if let (Ok(start_b), Ok(end_b)) = (u8::try_from(start), u8::try_from(end))
            && start_b <= end_b
        {
            ascii_mask |= ascii_range_bits(start_b, end_b);
        }
    }
    let lowered = fold_ascii_mask_lower(ascii_mask);
    if lowered.count_ones() > 8 {
        return WordBufExtract::None;
    }
    let mut bits = lowered;
    while bits != 0 {
        let Ok(byte) = u8::try_from(bits.trailing_zeros()) else {
            break;
        };
        bits &= bits - 1;
        words.extend([Box::from([byte])]);
        if words.len() > 8 {
            return WordBufExtract::None;
        }
    }
    if words.is_empty() {
        WordBufExtract::None
    } else {
        folds.merge(local_folds);
        let mut buf = WordBuf::empty();
        for word in words {
            buf.push_word(word.as_ref());
        }
        WordBufExtract::Words(buf)
    }
}

/// Constructs a single-word `WordBuf` containing the ASCII-lowercased bytes of `lit`.
fn word_buf_from_lower_literal(lit: &[u8]) -> WordBuf {
    let mut buf = WordBuf::empty();
    buf.data.extend(lit.iter().map(u8::to_ascii_lowercase));
    buf.ends.push(buf.data.len());
    buf
}

/// Computes the Cartesian concatenation of `lhs` and `rhs` into `out` in a single flat loop.
fn cartesian_join_bufs(lhs: &WordBuf, rhs: &WordBuf, out: &mut WordBuf) {
    out.clear();
    let rhs_len = rhs.len();
    let total = lhs.len().saturating_mul(rhs_len);
    for idx in 0..total {
        let prefix = lhs.word(idx / rhs_len);
        let part = rhs.word(idx % rhs_len);
        out.data.extend_from_slice(prefix);
        out.data.extend_from_slice(part);
        out.ends.push(out.data.len());
    }
}

/// Unions and deduplicates `lhs` and `rhs` into `out`, returning `Flag::Lowered` if `len > limit`.
fn union_word_bufs(lhs: &WordBuf, rhs: &WordBuf, out: &mut WordBuf, limit: usize) -> Flag {
    out.clear();
    let mut seen: BTreeSet<&[u8]> = BTreeSet::new();
    for idx in 0..lhs.len() {
        let word = lhs.word(idx);
        if seen.insert(word) {
            out.push_word(word);
            if out.len() > limit {
                return Flag::Lowered;
            }
        }
    }
    for idx in 0..rhs.len() {
        let word = rhs.word(idx);
        if seen.insert(word) {
            out.push_word(word);
            if out.len() > limit {
                return Flag::Lowered;
            }
        }
    }
    Flag::Raised
}

/// Iterative post-order step for `exact_ascii_ci_atom`.
enum ExactStep<'a> {
    /// Evaluate `hir` and push its exact `WordBuf` onto the value stack.
    Eval(&'a Hir),
    /// Pop two `WordBuf` values and push their Cartesian concatenation.
    ConcatJoin,
    /// Pop two `WordBuf` values and push their deduplicated union.
    AltUnion,
}

/// Extract an exact bounded ASCII-lowercase set for a single HIR node (empty/unbounded -> `None`).
fn exact_ascii_ci_atom(root: &Hir, limit: usize, folds: &mut UnicodeFoldFlags) -> WordBufExtract {
    let mut stack = vec![ExactStep::Eval(root)];
    let mut vals: Vec<WordBuf> = Vec::new();
    let mut scratch = WordBuf::empty();
    let mut local_folds = UnicodeFoldFlags::lowered();
    while let Some(step) = stack.pop() {
        match step {
            ExactStep::Eval(hir) => match hir.kind() {
                HirKind::Literal(lit) if !lit.0.is_empty() => {
                    vals.push(word_buf_from_lower_literal(&lit.0));
                }
                HirKind::Class(Class::Bytes(cls)) => {
                    let WordBufExtract::Words(buf) = exact_ascii_ci_byte_class(cls) else {
                        return WordBufExtract::None;
                    };
                    vals.push(buf);
                }
                HirKind::Class(Class::Unicode(cls)) => {
                    let WordBufExtract::Words(buf) =
                        exact_ascii_ci_unicode_class(cls, &mut local_folds)
                    else {
                        return WordBufExtract::None;
                    };
                    vals.push(buf);
                }
                HirKind::Capture(cap) => stack.push(ExactStep::Eval(&cap.sub)),
                HirKind::Concat(subs) => {
                    let Some((first, rest)) = subs.split_first() else {
                        return WordBufExtract::None;
                    };
                    stack.extend(
                        rest.iter()
                            .rev()
                            .flat_map(|sub| [ExactStep::ConcatJoin, ExactStep::Eval(sub)]),
                    );
                    stack.push(ExactStep::Eval(first));
                }
                HirKind::Alternation(subs) => {
                    let Some((first, rest)) = subs.split_first() else {
                        return WordBufExtract::None;
                    };
                    stack.extend(
                        rest.iter()
                            .rev()
                            .flat_map(|sub| [ExactStep::AltUnion, ExactStep::Eval(sub)]),
                    );
                    stack.push(ExactStep::Eval(first));
                }
                HirKind::Empty
                | HirKind::Literal(_)
                | HirKind::Look(_)
                | HirKind::Repetition(_) => {
                    return WordBufExtract::None;
                }
            },
            ExactStep::ConcatJoin => {
                let Some(rhs) = vals.pop() else {
                    return WordBufExtract::None;
                };
                let Some(mut lhs) = vals.pop() else {
                    return WordBufExtract::None;
                };
                if lhs.len().saturating_mul(rhs.len()) > limit {
                    return WordBufExtract::None;
                }
                cartesian_join_bufs(&lhs, &rhs, &mut scratch);
                mem::swap(&mut lhs, &mut scratch);
                vals.push(lhs);
            }
            ExactStep::AltUnion => {
                let Some(rhs) = vals.pop() else {
                    return WordBufExtract::None;
                };
                let Some(mut lhs) = vals.pop() else {
                    return WordBufExtract::None;
                };
                if union_word_bufs(&lhs, &rhs, &mut scratch, limit) == Flag::Lowered {
                    return WordBufExtract::None;
                }
                mem::swap(&mut lhs, &mut scratch);
                vals.push(lhs);
            }
        }
    }
    let Some(result) = vals.pop() else {
        return WordBufExtract::None;
    };
    if result.all_non_empty() == Flag::Raised {
        folds.merge(local_folds);
        WordBufExtract::Words(result)
    } else {
        WordBufExtract::None
    }
}

/// Best candidate literal run accumulated while scanning a `Concat` sequence.
enum BestExtract {
    /// No non-empty candidate extracted so far.
    None,
    /// Longest-minimum-length candidate extracted so far.
    Found {
        /// Extracted required word buffer.
        words: WordBuf,
        /// Minimum word byte length in `words`.
        min_len: usize,
        /// Unicode fold characters required alongside `words`.
        folds: UnicodeFoldFlags,
    },
}

impl BestExtract {
    /// Returns the minimum word length of the current best candidate (`0` if absent).
    const fn min_len(&self) -> usize {
        match self {
            Self::None => 0,
            Self::Found { min_len, .. } => *min_len,
        }
    }

    /// Adopts `words` if its minimum word length strictly improves on `self`.
    fn consider(&mut self, mut words: WordBuf, folds: UnicodeFoldFlags) -> WordBuf {
        let cand_min = words.min_word_len();
        if cand_min > self.min_len() {
            match self {
                Self::Found {
                    words: old_words,
                    min_len,
                    folds: old_folds,
                } => {
                    mem::swap(old_words, &mut words);
                    *min_len = cand_min;
                    *old_folds = folds;
                    words.clear();
                    return words;
                }
                Self::None => {
                    *self = Self::Found {
                        words,
                        min_len: cand_min,
                        folds,
                    };
                    return WordBuf::empty();
                }
            }
        }
        words.clear();
        words
    }

    /// Flushes an active exact-atom concatenation run into `self` and clears it.
    fn flush_run(&mut self, run: &mut WordBuf, run_folds: &mut UnicodeFoldFlags) {
        if run.len() > 0 {
            let taken = mem::replace(run, WordBuf::empty());
            *run = self.consider(taken, *run_folds);
            *run_folds = UnicodeFoldFlags::lowered();
        }
    }
}

/// Result pushed onto the value stack by `extract_required_ascii_ci_literals`.
enum ReqResult {
    /// Extraction failed or exceeded the literal budget.
    None,
    /// Extracted necessary word set with its required Unicode fold flags.
    Words {
        /// Extracted required word buffer.
        words: WordBuf,
        /// Unicode fold characters required alongside `words`.
        folds: UnicodeFoldFlags,
    },
}

/// Accumulated union state across completed alternation branches.
enum AltAcc {
    /// No branch has been merged yet.
    Empty,
    /// Union of completed branches and their required Unicode fold flags.
    Merged {
        /// Unioned required words.
        words: WordBuf,
        /// Required Unicode fold flags.
        folds: UnicodeFoldFlags,
    },
}

/// Explicit stack frame for iterative required-literal extraction over HIR trees.
enum ReqFrame<'a> {
    /// Begin extracting required literals from `hir`.
    Enter(&'a Hir),
    /// Merge the latest alternation child result and advance to `next_idx`.
    AltMerge {
        /// Alternation branches being unioned.
        subs: &'a [Hir],
        /// Index of the next branch to visit.
        next_idx: usize,
        /// Accumulated union of previous branches.
        acc: AltAcc,
    },
    /// Process element `idx` of a concatenation sequence.
    ConcatStep {
        /// Concatenation child nodes.
        subs: &'a [Hir],
        /// Index of the current child to process.
        idx: usize,
        /// Best required literal run observed so far in this concatenation.
        best: BestExtract,
        /// Active contiguous exact-atom run.
        cur: WordBuf,
        /// Unicode fold flags for `cur`.
        cur_folds: UnicodeFoldFlags,
    },
    /// Consume a non-exact concat child's result and resume at `next_idx`.
    ConcatResume {
        /// Concatenation child nodes.
        subs: &'a [Hir],
        /// Index of the next child after the non-exact subexpression.
        next_idx: usize,
        /// Best required literal run observed so far in this concatenation.
        best: BestExtract,
        /// Reusable cleared run buffer.
        cur: WordBuf,
        /// Unicode fold flags for `cur`.
        cur_folds: UnicodeFoldFlags,
    },
}

/// Iterative required-literal extraction state holding explicit stack, value results, and scratch buffer.
struct ReqState<'a> {
    /// Maximum number of candidate words permitted per node.
    limit: usize,
    /// Explicit work stack of pending HIR extraction frames.
    stack: Vec<ReqFrame<'a>>,
    /// Value stack holding completed child results.
    results: Vec<ReqResult>,
    /// Reusable scratch buffer for set union and Cartesian concatenation.
    scratch: WordBuf,
}

impl<'a> ReqState<'a> {
    /// Handles `ReqFrame::Enter` for one HIR node.
    fn step_enter(&mut self, hir: &'a Hir) {
        match hir.kind() {
            HirKind::Capture(cap) => self.stack.push(ReqFrame::Enter(&cap.sub)),
            HirKind::Repetition(rep) if rep.min >= 1 => self.stack.push(ReqFrame::Enter(&rep.sub)),
            HirKind::Alternation(subs) if !subs.is_empty() => {
                if let Some(first) = subs.first() {
                    self.stack.push(ReqFrame::AltMerge {
                        subs,
                        next_idx: 1,
                        acc: AltAcc::Empty,
                    });
                    self.stack.push(ReqFrame::Enter(first));
                } else {
                    self.results.push(ReqResult::None);
                }
            }
            HirKind::Concat(subs) => {
                self.stack.push(ReqFrame::ConcatStep {
                    subs,
                    idx: 0,
                    best: BestExtract::None,
                    cur: WordBuf::empty(),
                    cur_folds: UnicodeFoldFlags::lowered(),
                });
            }
            HirKind::Empty
            | HirKind::Literal(_)
            | HirKind::Class(_)
            | HirKind::Look(_)
            | HirKind::Repetition(_)
            | HirKind::Alternation(_) => {
                let mut atom_folds = UnicodeFoldFlags::lowered();
                match exact_ascii_ci_atom(hir, self.limit, &mut atom_folds) {
                    WordBufExtract::Words(words) => self.results.push(ReqResult::Words {
                        words,
                        folds: atom_folds,
                    }),
                    WordBufExtract::None => self.results.push(ReqResult::None),
                }
            }
        }
    }

    /// Handles `ReqFrame::AltMerge` by unioning the popped branch result into `acc`.
    fn step_alt_merge(&mut self, subs: &'a [Hir], next_idx: usize, acc: AltAcc) {
        let Some(ReqResult::Words {
            words: part_words,
            folds: part_folds,
        }) = self.results.pop()
        else {
            self.results.push(ReqResult::None);
            return;
        };
        let (words, folds) = match acc {
            AltAcc::Empty => {
                if part_words.len() > self.limit {
                    self.results.push(ReqResult::None);
                    return;
                }
                (part_words, part_folds)
            }
            AltAcc::Merged {
                mut words,
                mut folds,
            } => {
                if union_word_bufs(&words, &part_words, &mut self.scratch, self.limit)
                    == Flag::Lowered
                {
                    self.results.push(ReqResult::None);
                    return;
                }
                mem::swap(&mut words, &mut self.scratch);
                folds.merge(part_folds);
                (words, folds)
            }
        };
        if let Some(next_sub) = subs.get(next_idx) {
            self.stack.push(ReqFrame::AltMerge {
                subs,
                next_idx: next_idx + 1,
                acc: AltAcc::Merged { words, folds },
            });
            self.stack.push(ReqFrame::Enter(next_sub));
        } else {
            self.results.push(ReqResult::Words { words, folds });
        }
    }

    /// Handles `ReqFrame::ConcatStep` for element `idx` of a concatenation sequence.
    fn step_concat(
        &mut self,
        subs: &'a [Hir],
        idx: usize,
        mut best: BestExtract,
        mut cur: WordBuf,
        mut cur_folds: UnicodeFoldFlags,
    ) {
        let Some(sub) = subs.get(idx) else {
            best.flush_run(&mut cur, &mut cur_folds);
            match best {
                BestExtract::Found {
                    words,
                    folds: best_folds,
                    ..
                } => self.results.push(ReqResult::Words {
                    words,
                    folds: best_folds,
                }),
                BestExtract::None => self.results.push(ReqResult::None),
            }
            return;
        };
        if matches!(sub.kind(), HirKind::Empty | HirKind::Look(_)) {
            self.stack.push(ReqFrame::ConcatStep {
                subs,
                idx: idx + 1,
                best,
                cur,
                cur_folds,
            });
            return;
        }
        let mut atom_folds = UnicodeFoldFlags::lowered();
        if let WordBufExtract::Words(parts) = exact_ascii_ci_atom(sub, self.limit, &mut atom_folds)
        {
            if cur.len() == 0 {
                cur = parts;
                cur_folds = atom_folds;
            } else if cur.len().saturating_mul(parts.len()) <= self.limit {
                cartesian_join_bufs(&cur, &parts, &mut self.scratch);
                mem::swap(&mut cur, &mut self.scratch);
                cur_folds.merge(atom_folds);
            } else {
                best.flush_run(&mut cur, &mut cur_folds);
                cur = parts;
                cur_folds = atom_folds;
            }
            self.stack.push(ReqFrame::ConcatStep {
                subs,
                idx: idx + 1,
                best,
                cur,
                cur_folds,
            });
        } else {
            best.flush_run(&mut cur, &mut cur_folds);
            self.stack.push(ReqFrame::ConcatResume {
                subs,
                next_idx: idx + 1,
                best,
                cur,
                cur_folds,
            });
            self.stack.push(ReqFrame::Enter(sub));
        }
    }
}

/// Extract a sound necessary set of lowercase ASCII substrings required by `hir`.
pub(super) fn extract_required_ascii_ci_literals(
    root: &Hir,
    limit: usize,
    folds: &mut UnicodeFoldFlags,
) -> WordBufExtract {
    let mut state = ReqState {
        limit,
        stack: vec![ReqFrame::Enter(root)],
        results: Vec::new(),
        scratch: WordBuf::empty(),
    };
    while let Some(frame) = state.stack.pop() {
        match frame {
            ReqFrame::Enter(hir) => state.step_enter(hir),
            ReqFrame::AltMerge {
                subs,
                next_idx,
                acc,
            } => state.step_alt_merge(subs, next_idx, acc),
            ReqFrame::ConcatStep {
                subs,
                idx,
                best,
                cur,
                cur_folds,
            } => state.step_concat(subs, idx, best, cur, cur_folds),
            ReqFrame::ConcatResume {
                subs,
                next_idx,
                mut best,
                cur,
                cur_folds,
            } => {
                if let Some(ReqResult::Words {
                    words: sub_words,
                    folds: sub_folds,
                }) = state.results.pop()
                {
                    let discarded = best.consider(sub_words, sub_folds);
                    drop(discarded);
                }
                state.stack.push(ReqFrame::ConcatStep {
                    subs,
                    idx: next_idx,
                    best,
                    cur,
                    cur_folds,
                });
            }
        }
    }
    match state.results.pop() {
        Some(ReqResult::Words {
            words,
            folds: best_folds,
        }) => {
            folds.merge(best_folds);
            WordBufExtract::Words(words)
        }
        Some(ReqResult::None) | None => WordBufExtract::None,
    }
}
