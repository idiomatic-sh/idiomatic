//! Case-insensitive ASCII word extraction from regex HIRs for whole-file screening.

use super::super::super::types::{ByteBox, CiAsciiWords, CompilerByte};
use super::unwrap_cap;
use regex_syntax::hir::{Class, Hir, HirKind};
use rustc_hash::FxHashSet;
use ryo_language::Flag;

/// Retained scratch capacity cap for reusable CI-word scanning buffers.
const MAX_CI_SCRATCH_BYTES: usize = 256;
/// Retained stack capacity cap for reusable CI-word scanner frames.
const MAX_CI_STACK_FRAMES: usize = 64;

/// Returns whether `byte` is permitted inside a selective CI ASCII screening word.
#[inline]
const fn is_ci_word_char(byte: u8) -> Flag {
    if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b':') {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Returns the single ASCII lowercase byte matched case-insensitively by `hir`, or zero.
fn ci_byte(hir: &Hir) -> CompilerByte {
    match hir.kind() {
        HirKind::Literal(lit) => {
            if let [byte] = lit.0.as_ref()
                && byte.is_ascii_graphic()
            {
                CompilerByte(byte.to_ascii_lowercase())
            } else {
                CompilerByte(0)
            }
        }
        HirKind::Class(Class::Bytes(cb)) => {
            let mut found = 0_u8;
            for range in cb.ranges() {
                if range.start() != range.end() {
                    return CompilerByte(0);
                }
                let byte = range.start();
                if !byte.is_ascii_alphabetic() {
                    return CompilerByte(0);
                }
                let low = byte.to_ascii_lowercase();
                if found == 0 {
                    found = low;
                } else if found != low {
                    return CompilerByte(0);
                } else {
                    // Matches the previously observed folded letter.
                }
            }
            CompilerByte(found)
        }
        HirKind::Class(Class::Unicode(cu)) => {
            let mut found = 0_u8;
            for range in cu.ranges() {
                if range.end() > '\x7f' || range.start() != range.end() {
                    return CompilerByte(0);
                }
                let byte = u8::try_from(u32::from(range.start())).unwrap_or(0);
                if !byte.is_ascii_alphabetic() {
                    return CompilerByte(0);
                }
                let low = byte.to_ascii_lowercase();
                if found == 0 {
                    found = low;
                } else if found != low {
                    return CompilerByte(0);
                } else {
                    // Matches the previously observed folded letter.
                }
            }
            CompilerByte(found)
        }
        HirKind::Empty
        | HirKind::Look(_)
        | HirKind::Repetition(_)
        | HirKind::Capture(_)
        | HirKind::Concat(_)
        | HirKind::Alternation(_) => CompilerByte(0),
    }
}

/// Worklist frame for iterative CI-word scanning.
enum CiScanFrame<'a> {
    /// Inspect an HIR node independently (with an empty current-word buffer).
    Node(&'a Hir),
    /// Continue scanning consecutive parts of a `Concat` into the shared current-word buffer.
    Concat(&'a [Hir]),
}

/// Reusable iterative scanner finding the longest required contiguous CI ASCII word in an HIR.
struct CiWordScanner<'a> {
    /// Reusable DFS worklist stack.
    stack: Vec<CiScanFrame<'a>>,
    /// Active contiguous lowercased ASCII byte run.
    cur: Vec<u8>,
    /// Raised once at least one ASCII alphabetic byte has been appended to `cur`.
    cur_has_alpha: Flag,
    /// Raised while every byte in `cur` satisfies `is_ci_word_char`.
    cur_all_word_chars: Flag,
    /// Longest alphabetic lowercased ASCII byte run found so far.
    best: Vec<u8>,
    /// Raised if every byte in `best` satisfies `is_ci_word_char`.
    best_all_word_chars: Flag,
}

impl<'a> CiWordScanner<'a> {
    /// Creates a reusable CI-word scanner with preallocated scratch buffers.
    fn with_capacity() -> Self {
        Self {
            stack: Vec::with_capacity(16),
            cur: Vec::with_capacity(32),
            cur_has_alpha: Flag::Lowered,
            cur_all_word_chars: Flag::Raised,
            best: Vec::with_capacity(32),
            best_all_word_chars: Flag::Raised,
        }
    }

    /// Appends lowercased `bytes` into `self.cur` if all bytes are ASCII graphic.
    fn try_append_ascii_graphic(&mut self, bytes: &[u8]) -> Flag {
        for &byte in bytes {
            if !byte.is_ascii_graphic() {
                return Flag::Lowered;
            }
        }
        for &byte in bytes {
            let low = byte.to_ascii_lowercase();
            if low.is_ascii_alphabetic() {
                self.cur_has_alpha = Flag::Raised;
            }
            if is_ci_word_char(low) == Flag::Lowered {
                self.cur_all_word_chars = Flag::Lowered;
            }
            self.cur.push(low);
        }
        Flag::Raised
    }

    /// Flushes `self.cur` into `self.best` when longer and alphabetic, then clears `self.cur`.
    fn flush_cur(&mut self) {
        if self.cur.len() > self.best.len() && self.cur_has_alpha == Flag::Raised {
            self.best.clear();
            self.best.shrink_to(MAX_CI_SCRATCH_BYTES);
            self.best.extend_from_slice(&self.cur);
            self.best_all_word_chars = self.cur_all_word_chars;
        }
        self.cur.clear();
        self.cur.shrink_to(MAX_CI_SCRATCH_BYTES);
        self.cur_has_alpha = Flag::Lowered;
        self.cur_all_word_chars = Flag::Raised;
    }

    /// Returns whether `self.best` is a selective case-insensitive ASCII screening word in O(1).
    const fn best_is_selective(&self) -> Flag {
        if self.best.len() >= 4 && matches!(self.best_all_word_chars, Flag::Raised) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Iteratively scans `root` for the longest required contiguous case-insensitive ASCII word.
    fn scan(&mut self, root: &'a Hir) {
        self.stack.clear();
        self.stack.shrink_to(MAX_CI_STACK_FRAMES);
        self.cur.clear();
        self.cur.shrink_to(MAX_CI_SCRATCH_BYTES);
        self.cur_has_alpha = Flag::Lowered;
        self.cur_all_word_chars = Flag::Raised;
        self.best.clear();
        self.best.shrink_to(MAX_CI_SCRATCH_BYTES);
        self.best_all_word_chars = Flag::Raised;
        self.stack.push(CiScanFrame::Node(root));
        while let Some(frame) = self.stack.pop() {
            match frame {
                CiScanFrame::Node(hir) => match hir.kind() {
                    HirKind::Capture(cap) => self.stack.push(CiScanFrame::Node(&cap.sub)),
                    HirKind::Repetition(rep) if rep.min >= 1 => {
                        self.stack.push(CiScanFrame::Node(&rep.sub));
                    }
                    HirKind::Concat(parts) if !parts.is_empty() => {
                        self.stack.push(CiScanFrame::Concat(parts));
                    }
                    HirKind::Empty
                    | HirKind::Literal(_)
                    | HirKind::Class(_)
                    | HirKind::Look(_)
                    | HirKind::Repetition(_)
                    | HirKind::Concat(_)
                    | HirKind::Alternation(_) => {}
                },
                CiScanFrame::Concat(parts) => {
                    let Some((part, rest)) = parts.split_first() else {
                        self.flush_cur();
                        continue;
                    };
                    let extended = if let HirKind::Literal(lit) = part.kind() {
                        self.try_append_ascii_graphic(&lit.0)
                    } else {
                        let folded = ci_byte(part);
                        if folded.0 != 0 {
                            if folded.0.is_ascii_alphabetic() {
                                self.cur_has_alpha = Flag::Raised;
                            }
                            if is_ci_word_char(folded.0) == Flag::Lowered {
                                self.cur_all_word_chars = Flag::Lowered;
                            }
                            self.cur.push(folded.0);
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        }
                    };
                    if extended == Flag::Raised {
                        if rest.is_empty() {
                            self.flush_cur();
                        } else {
                            self.stack.push(CiScanFrame::Concat(rest));
                        }
                    } else {
                        self.flush_cur();
                        if !rest.is_empty() {
                            self.stack.push(CiScanFrame::Concat(rest));
                        }
                        self.stack.push(CiScanFrame::Node(part));
                    }
                }
            }
        }
    }
}

/// Extracts required case-insensitive ASCII words from `hir` for whole-file screening.
pub(super) fn extract_ci_ascii_words(hir: &Hir) -> CiAsciiWords {
    let mut scanner = CiWordScanner::with_capacity();
    scanner.scan(hir);
    if scanner.best_is_selective() == Flag::Raised {
        return CiAsciiWords::Words(vec![ByteBox(scanner.best.into_boxed_slice())]);
    }
    let inner = unwrap_cap(hir);
    if let HirKind::Alternation(alts) = inner.kind()
        && !alts.is_empty()
        && alts.len() <= 256
    {
        let mut words = Vec::with_capacity(alts.len());
        let mut seen: FxHashSet<Box<[u8]>> = FxHashSet::default();
        for alt in alts {
            scanner.scan(alt);
            if scanner.best_is_selective() == Flag::Lowered {
                return CiAsciiWords::Absent;
            }
            if !seen.contains(scanner.best.as_slice()) {
                seen.extend([Box::<[u8]>::from(scanner.best.as_slice())]);
                words.push(ByteBox(Box::<[u8]>::from(scanner.best.as_slice())));
            }
        }
        return CiAsciiWords::Words(words);
    }
    CiAsciiWords::Absent
}
