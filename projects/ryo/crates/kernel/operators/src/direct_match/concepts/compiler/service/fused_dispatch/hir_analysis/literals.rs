//! Single-pass iterative lowercase ASCII literal extraction for fused `RegexSet` Aho-Corasick prefilters.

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

/// Outcome of extracting a small ASCII/UTF-8 word set from a `ClassUnicode`.
enum UnicodeClassFill {
    /// Class was empty, too large, or contained an unencodable scalar.
    None,
    /// Class words were written into `WordBuf` with these Unicode case-fold flags.
    Filled(UnicodeFoldFlags),
}

impl WordBuf {
    /// Creates an empty word buffer.
    const fn empty() -> Self {
        Self {
            data: Vec::new(),
            ends: Vec::new(),
        }
    }

    /// Returns the number of stored words.
    const fn len(&self) -> usize {
        self.ends.len()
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

    /// Constructs a single-word buffer containing the ASCII-lowercased bytes of `lit`.
    fn from_lower_literal(lit: &[u8]) -> Self {
        let mut data = Vec::with_capacity(lit.len());
        data.extend(lit.iter().map(u8::to_ascii_lowercase));
        let len = data.len();
        Self {
            data,
            ends: vec![len],
        }
    }

    /// Extracts a small (`1..=4`) ASCII-lowercase byte set from `cls` into `self`.
    fn fill_ascii_ci_byte_class(&mut self, cls: &ClassBytes) -> Flag {
        self.data.clear();
        self.data.shrink_to(MAX_WORD_BUF_BYTES);
        self.ends.clear();
        self.ends.shrink_to(MAX_WORD_BUF_ENDS);
        let mut raw_mask = 0_u128;
        for range in cls.iter() {
            let start = range.start();
            let end = range.end();
            if end >= 128 || start > end {
                return Flag::Lowered;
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
            return Flag::Lowered;
        }
        let mut bits = lowered;
        for _ in 0..count {
            let Ok(byte) = u8::try_from(bits.trailing_zeros()) else {
                break;
            };
            bits &= bits - 1;
            self.data.push(byte);
            self.ends.push(self.data.len());
        }
        Flag::Raised
    }

    /// Extracts a small (`1..=8`) ASCII-lowercase or exact UTF-8 set from `cls` into `self`.
    fn fill_ascii_ci_unicode_class(&mut self, cls: &ClassUnicode) -> UnicodeClassFill {
        self.data.clear();
        self.data.shrink_to(MAX_WORD_BUF_BYTES);
        self.ends.clear();
        self.ends.shrink_to(MAX_WORD_BUF_ENDS);
        let mut ascii_mask = 0_u128;
        let mut local_folds = UnicodeFoldFlags::lowered();
        let mut non_ascii_ranges = [(0_u32, 0_u32); 8];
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
                if span > 5 || non_ascii_words.saturating_add(span) > 8 || non_ascii_range_len >= 8
                {
                    return UnicodeClassFill::None;
                }
                if let Some(slot) = non_ascii_ranges.get_mut(non_ascii_range_len) {
                    *slot = (start, end);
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
            return UnicodeClassFill::None;
        }
        let mut bits = lowered;
        for _ in 0..ascii_count {
            let Ok(byte) = u8::try_from(bits.trailing_zeros()) else {
                break;
            };
            bits &= bits - 1;
            self.data.push(byte);
            self.ends.push(self.data.len());
        }
        let mut range_idx = 0_usize;
        let mut cur_code = if non_ascii_range_len > 0 {
            non_ascii_ranges[0].0
        } else {
            0
        };
        for _ in 0..non_ascii_words {
            if range_idx >= non_ascii_range_len {
                break;
            }
            let Some(ch) = char::from_u32(cur_code) else {
                return UnicodeClassFill::None;
            };
            let mut enc_buf = [0_u8; 4];
            let enc = ch.encode_utf8(&mut enc_buf);
            self.data.extend_from_slice(enc.as_bytes());
            self.ends.push(self.data.len());
            let Some(&(_, range_end)) = non_ascii_ranges.get(range_idx) else {
                break;
            };
            if cur_code < range_end {
                cur_code += 1;
            } else {
                range_idx += 1;
                if let Some(&(next_start, _)) = non_ascii_ranges.get(range_idx) {
                    cur_code = next_start;
                }
            }
        }
        UnicodeClassFill::Filled(local_folds)
    }

    /// Computes the Cartesian concatenation of `lhs` and `rhs` into `self` in a single flat loop.
    fn cartesian_join_from(&mut self, lhs: &Self, rhs: &Self) {
        self.data.clear();
        self.data.shrink_to(MAX_WORD_BUF_BYTES);
        self.ends.clear();
        self.ends.shrink_to(MAX_WORD_BUF_ENDS);
        let rhs_len = rhs.ends.len();
        let total = lhs.ends.len().saturating_mul(rhs_len);
        for idx in 0..total {
            let l_idx = idx / rhs_len;
            let r_idx = idx % rhs_len;
            let l_start = match l_idx.checked_sub(1) {
                Some(prev) => match lhs.ends.get(prev) {
                    Some(&end) => end,
                    None => 0,
                },
                None => 0,
            };
            let l_end = match lhs.ends.get(l_idx) {
                Some(&end) => end,
                None => l_start,
            };
            if let Some(prefix) = lhs.data.get(l_start..l_end) {
                self.data.extend_from_slice(prefix);
            }
            let r_start = match r_idx.checked_sub(1) {
                Some(prev) => match rhs.ends.get(prev) {
                    Some(&end) => end,
                    None => 0,
                },
                None => 0,
            };
            let r_end = match rhs.ends.get(r_idx) {
                Some(&end) => end,
                None => r_start,
            };
            if let Some(part) = rhs.data.get(r_start..r_end) {
                self.data.extend_from_slice(part);
            }
            self.ends.push(self.data.len());
        }
    }

    /// Unions and deduplicates `lhs` and `rhs` into `self`, returning `Flag::Lowered` if `len > limit`.
    fn union_from(&mut self, lhs: &Self, rhs: &Self, limit: usize) -> Flag {
        self.data.clear();
        self.data.shrink_to(MAX_WORD_BUF_BYTES);
        self.ends.clear();
        self.ends.shrink_to(MAX_WORD_BUF_ENDS);
        let mut seen: BTreeSet<&[u8]> = BTreeSet::new();
        let mut l_start = 0_usize;
        for &l_end in &lhs.ends {
            let word = match lhs.data.get(l_start..l_end) {
                Some(slice) => slice,
                None => &[],
            };
            l_start = l_end;
            if seen.insert(word) {
                self.data.extend_from_slice(word);
                self.ends.push(self.data.len());
                if self.ends.len() > limit {
                    return Flag::Lowered;
                }
            }
        }
        let mut r_start = 0_usize;
        for &r_end in &rhs.ends {
            let word = match rhs.data.get(r_start..r_end) {
                Some(slice) => slice,
                None => &[],
            };
            r_start = r_end;
            if seen.insert(word) {
                self.data.extend_from_slice(word);
                self.ends.push(self.data.len());
                if self.ends.len() > limit {
                    return Flag::Lowered;
                }
            }
        }
        Flag::Raised
    }

    /// Converts all stored words into owned boxed byte slices.
    pub(super) fn into_boxed_words(self) -> Vec<Box<[u8]>> {
        let mut out = Vec::with_capacity(self.ends.len());
        let mut start = 0_usize;
        for end in self.ends {
            let slice = match self.data.get(start..end) {
                Some(slice) => slice,
                None => &[],
            };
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

/// Cohesive bundle of extracted words together with their required Unicode fold flags.
struct WordRun {
    /// Extracted required word buffer.
    words: WordBuf,
    /// Unicode fold characters required alongside `words`.
    folds: UnicodeFoldFlags,
}

impl WordRun {
    /// Creates an empty word run with lowered fold flags.
    const fn empty() -> Self {
        Self {
            words: WordBuf::empty(),
            folds: UnicodeFoldFlags::lowered(),
        }
    }
}

/// Best candidate literal run accumulated while scanning a `Concat` sequence.
enum BestExtract {
    /// No non-empty candidate extracted so far.
    None,
    /// Longest-minimum-length candidate extracted so far.
    Found {
        /// Extracted required word run.
        run: WordRun,
        /// Minimum word byte length in `run.words`.
        min_len: usize,
    },
}

impl BestExtract {
    /// Adopts `cand` if its minimum word length strictly improves on `self`.
    fn consider(&mut self, mut cand: WordRun) -> WordRun {
        let mut cand_min = usize::MAX;
        let mut start = 0_usize;
        for &end in &cand.words.ends {
            let len = end.saturating_sub(start);
            if len < cand_min {
                cand_min = len;
            }
            start = end;
        }
        let cand_min = if cand_min == usize::MAX { 0 } else { cand_min };
        let prev_min = match self {
            Self::None => 0,
            Self::Found { min_len, .. } => *min_len,
        };
        if cand_min > prev_min {
            match self {
                Self::Found { run, min_len } => {
                    mem::swap(run, &mut cand);
                    *min_len = cand_min;
                    cand.words.data.clear();
                    cand.words.data.shrink_to(MAX_WORD_BUF_BYTES);
                    cand.words.ends.clear();
                    cand.words.ends.shrink_to(MAX_WORD_BUF_ENDS);
                    cand.folds = UnicodeFoldFlags::lowered();
                    return cand;
                }
                Self::None => {
                    *self = Self::Found {
                        run: cand,
                        min_len: cand_min,
                    };
                    return WordRun::empty();
                }
            }
        }
        cand.words.data.clear();
        cand.words.data.shrink_to(MAX_WORD_BUF_BYTES);
        cand.words.ends.clear();
        cand.words.ends.shrink_to(MAX_WORD_BUF_ENDS);
        cand.folds = UnicodeFoldFlags::lowered();
        cand
    }
}

/// Single-pass bottom-up node result distinguishing exact sets from non-exact required sets.
enum NodeExtract {
    /// Extraction failed or exceeded the literal budget.
    None,
    /// Node matches only these lowercase ASCII / exact UTF-8 words (safe to concatenate).
    Exact(WordRun),
    /// Node requires one of these substrings, but cannot be concatenated with neighbors.
    Required(WordRun),
}

/// Accumulated union state across completed alternation branches.
enum AltAcc {
    /// No branch has been merged yet.
    Empty,
    /// Union of completed branches and whether every branch so far was exact.
    Merged {
        /// Unioned required words and fold flags.
        run: WordRun,
        /// Raised only when every merged branch so far was `NodeExtract::Exact`.
        all_exact: Flag,
    },
}

/// Running exactness state across children of a concatenation sequence.
struct ConcatProgress<'a> {
    /// Concatenation child nodes.
    subs: &'a [Hir],
    /// Index of the current or next child to process.
    idx: usize,
    /// Best required literal run observed so far in this concatenation.
    best: BestExtract,
    /// Active contiguous exact-atom run.
    cur: WordRun,
    /// Raised only while every visited child was exact and no Cartesian overflow occurred.
    all_exact: Flag,
}

/// Explicit stack frame for single-pass iterative required-literal extraction over HIR trees.
enum ReqFrame<'a> {
    /// Begin extracting required literals from `hir`.
    Enter(&'a Hir),
    /// Downgrade an `Exact` child result into `Required` (used by `Repetition { min >= 1 }`).
    DowngradeExact,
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
    ConcatStep(ConcatProgress<'a>),
    /// Consume a concatenation child's bottom-up result and resume at `idx`.
    ConcatConsume(ConcatProgress<'a>),
}

/// Single-pass iterative required-literal extraction state.
struct ReqState<'a> {
    /// Maximum number of candidate words permitted per node.
    limit: usize,
    /// Explicit work stack of pending HIR extraction frames.
    stack: Vec<ReqFrame<'a>>,
    /// Value stack holding completed child results.
    results: Vec<NodeExtract>,
    /// Reusable scratch buffer for set union and Cartesian concatenation.
    scratch: WordBuf,
}

impl<'a> ReqState<'a> {
    /// Handles `ReqFrame::Enter` for one HIR node in O(1) tree visits.
    fn step_enter(&mut self, hir: &'a Hir) {
        match hir.kind() {
            HirKind::Capture(cap) => self.stack.push(ReqFrame::Enter(&cap.sub)),
            HirKind::Repetition(rep) if rep.min >= 1 => {
                self.stack.push(ReqFrame::DowngradeExact);
                self.stack.push(ReqFrame::Enter(&rep.sub));
            }
            HirKind::Alternation(subs) if !subs.is_empty() => {
                if let Some(first) = subs.first() {
                    self.stack.push(ReqFrame::AltMerge {
                        subs,
                        next_idx: 1,
                        acc: AltAcc::Empty,
                    });
                    self.stack.push(ReqFrame::Enter(first));
                } else {
                    self.results.push(NodeExtract::None);
                }
            }
            HirKind::Concat(subs) => {
                if subs.is_empty() {
                    self.results.push(NodeExtract::None);
                } else {
                    self.stack.push(ReqFrame::ConcatStep(ConcatProgress {
                        subs,
                        idx: 0,
                        best: BestExtract::None,
                        cur: WordRun::empty(),
                        all_exact: Flag::Raised,
                    }));
                }
            }
            HirKind::Literal(lit) if !lit.0.is_empty() => {
                self.results.push(NodeExtract::Exact(WordRun {
                    words: WordBuf::from_lower_literal(&lit.0),
                    folds: UnicodeFoldFlags::lowered(),
                }));
            }
            HirKind::Class(Class::Bytes(cls)) => {
                let mut words = WordBuf::empty();
                if words.fill_ascii_ci_byte_class(cls) == Flag::Raised {
                    self.results.push(NodeExtract::Exact(WordRun {
                        words,
                        folds: UnicodeFoldFlags::lowered(),
                    }));
                } else {
                    self.results.push(NodeExtract::None);
                }
            }
            HirKind::Class(Class::Unicode(cls)) => {
                let mut words = WordBuf::empty();
                if let UnicodeClassFill::Filled(folds) = words.fill_ascii_ci_unicode_class(cls) {
                    self.results
                        .push(NodeExtract::Exact(WordRun { words, folds }));
                } else {
                    self.results.push(NodeExtract::None);
                }
            }
            HirKind::Empty
            | HirKind::Literal(_)
            | HirKind::Look(_)
            | HirKind::Repetition(_)
            | HirKind::Alternation(_) => self.results.push(NodeExtract::None),
        }
    }

    /// Handles `ReqFrame::AltMerge` by unioning the popped branch result into `acc`.
    fn step_alt_merge(&mut self, subs: &'a [Hir], next_idx: usize, acc: AltAcc) {
        let (part, part_exact) = match self.results.pop() {
            Some(NodeExtract::Exact(run)) => (run, Flag::Raised),
            Some(NodeExtract::Required(run)) => (run, Flag::Lowered),
            Some(NodeExtract::None) | None => {
                self.results.push(NodeExtract::None);
                return;
            }
        };
        let (run, all_exact) = match acc {
            AltAcc::Empty => {
                if part.words.len() > self.limit {
                    self.results.push(NodeExtract::None);
                    return;
                }
                (part, part_exact)
            }
            AltAcc::Merged {
                mut run,
                mut all_exact,
            } => {
                if self.scratch.union_from(&run.words, &part.words, self.limit) == Flag::Lowered {
                    self.results.push(NodeExtract::None);
                    return;
                }
                mem::swap(&mut run.words, &mut self.scratch);
                run.folds.merge(part.folds);
                if part_exact == Flag::Lowered {
                    all_exact = Flag::Lowered;
                }
                (run, all_exact)
            }
        };
        if let Some(next_sub) = subs.get(next_idx) {
            self.stack.push(ReqFrame::AltMerge {
                subs,
                next_idx: next_idx + 1,
                acc: AltAcc::Merged { run, all_exact },
            });
            self.stack.push(ReqFrame::Enter(next_sub));
        } else if all_exact == Flag::Raised && run.words.all_non_empty() == Flag::Raised {
            self.results.push(NodeExtract::Exact(run));
        } else {
            self.results.push(NodeExtract::Required(run));
        }
    }

    /// Handles `ReqFrame::ConcatStep` for element `progress.idx` of a concatenation sequence.
    fn step_concat(&mut self, mut progress: ConcatProgress<'a>) {
        let Some(sub) = progress.subs.get(progress.idx) else {
            if progress.all_exact == Flag::Raised
                && progress.cur.words.len() > 0
                && progress.cur.words.all_non_empty() == Flag::Raised
            {
                self.results.push(NodeExtract::Exact(progress.cur));
                return;
            }
            if progress.cur.words.len() > 0 {
                let taken = mem::replace(&mut progress.cur, WordRun::empty());
                progress.cur = progress.best.consider(taken);
            }
            drop(progress.cur);
            match progress.best {
                BestExtract::Found { run, .. } => self.results.push(NodeExtract::Required(run)),
                BestExtract::None => self.results.push(NodeExtract::None),
            }
            return;
        };
        if matches!(sub.kind(), HirKind::Empty | HirKind::Look(_)) {
            progress.idx += 1;
            progress.all_exact = Flag::Lowered;
            self.stack.push(ReqFrame::ConcatStep(progress));
            return;
        }
        progress.idx += 1;
        self.stack.push(ReqFrame::ConcatConsume(progress));
        self.stack.push(ReqFrame::Enter(sub));
    }

    /// Handles `ReqFrame::ConcatConsume` after a concatenation child finishes.
    fn step_concat_consume(&mut self, mut progress: ConcatProgress<'a>) {
        match self.results.pop() {
            Some(NodeExtract::Exact(parts)) => {
                if progress.cur.words.len() == 0 {
                    progress.cur = parts;
                } else if progress.cur.words.len().saturating_mul(parts.words.len()) <= self.limit {
                    self.scratch
                        .cartesian_join_from(&progress.cur.words, &parts.words);
                    mem::swap(&mut progress.cur.words, &mut self.scratch);
                    progress.cur.folds.merge(parts.folds);
                } else {
                    progress.all_exact = Flag::Lowered;
                    let taken = mem::replace(&mut progress.cur, WordRun::empty());
                    let discarded = progress.best.consider(taken);
                    drop(discarded);
                    progress.cur = parts;
                }
            }
            Some(NodeExtract::Required(sub_run)) => {
                progress.all_exact = Flag::Lowered;
                if progress.cur.words.len() > 0 {
                    let taken = mem::replace(&mut progress.cur, WordRun::empty());
                    progress.cur = progress.best.consider(taken);
                }
                let discarded = progress.best.consider(sub_run);
                drop(discarded);
            }
            Some(NodeExtract::None) | None => {
                progress.all_exact = Flag::Lowered;
                if progress.cur.words.len() > 0 {
                    let taken = mem::replace(&mut progress.cur, WordRun::empty());
                    progress.cur = progress.best.consider(taken);
                }
            }
        }
        self.stack.push(ReqFrame::ConcatStep(progress));
    }
}

/// Extract a sound necessary set of lowercase ASCII substrings required by `hir`.
pub(super) fn extract_required_ascii_ci_literals(
    root: &Hir,
    limit: usize,
    folds: &mut UnicodeFoldFlags,
) -> WordBufExtract {
    let mut stack = Vec::with_capacity(16);
    stack.push(ReqFrame::Enter(root));
    let mut state = ReqState {
        limit,
        stack,
        results: Vec::with_capacity(16),
        scratch: WordBuf::empty(),
    };
    while let Some(frame) = state.stack.pop() {
        match frame {
            ReqFrame::Enter(hir) => state.step_enter(hir),
            ReqFrame::DowngradeExact => match state.results.pop() {
                Some(NodeExtract::Exact(run)) => state.results.push(NodeExtract::Required(run)),
                Some(other) => state.results.push(other),
                None => {}
            },
            ReqFrame::AltMerge {
                subs,
                next_idx,
                acc,
            } => state.step_alt_merge(subs, next_idx, acc),
            ReqFrame::ConcatStep(progress) => state.step_concat(progress),
            ReqFrame::ConcatConsume(progress) => state.step_concat_consume(progress),
        }
    }
    match state.results.pop() {
        Some(NodeExtract::Exact(run) | NodeExtract::Required(run)) => {
            folds.merge(run.folds);
            WordBufExtract::Words(run.words)
        }
        Some(NodeExtract::None) | None => WordBufExtract::None,
    }
}
