//! Case-insensitive ASCII word extraction from regex HIRs for whole-file screening.

use crate::direct_match::concepts::compiler_screening::types::{
    ByteVec, CiAsciiWords, CiScanFrame, CiWordScanner,
};
use crate::direct_match::concepts::compiler_shape::types::{ByteBox, CompilerByte, CompilerBytes};
use regex_syntax::hir::{Class, Hir, HirKind};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::Flag;

/// Retained scratch capacity cap for reusable CI-word scanning buffers.
const MAX_CI_SCRATCH_BYTES: usize = 256;
/// Retained stack capacity cap for reusable CI-word scanner frames.
const MAX_CI_STACK_FRAMES: usize = 64;

/// Strips outer capturing-group wrappers from `hir`.
pub(super) fn unwrap_cap(mut hir: &Hir) -> &Hir {
    while let HirKind::Capture(cap) = hir.kind() {
        hir = &cap.sub;
    }
    hir
}

/// Returns whether `byte` is permitted inside a selective CI ASCII screening word.
#[inline]
const fn is_ci_word_char(byte: CompilerByte) -> Flag {
    if byte.0.is_ascii_alphanumeric() || matches!(byte.0, b'_' | b'-' | b':') {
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
                CompilerByte(if byte.is_ascii_uppercase() {
                    *byte + 32
                } else {
                    *byte
                })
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
                let low = if byte.is_ascii_uppercase() {
                    byte + 32
                } else {
                    byte
                };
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
                let Ok(byte) = u8::try_from(u32::from(range.start())) else {
                    return CompilerByte(0);
                };
                if !byte.is_ascii_alphabetic() {
                    return CompilerByte(0);
                }
                let low = if byte.is_ascii_uppercase() {
                    byte + 32
                } else {
                    byte
                };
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

/// Appends lowercased `bytes` into `scanner.cur` if all bytes are ASCII graphic.
fn append_ascii_graphic<'a>(
    mut scanner: CiWordScanner<'a>,
    bytes: CompilerBytes<'_>,
) -> CiWordScanner<'a> {
    for &byte in bytes.0 {
        if !byte.is_ascii_graphic() {
            scanner.last_extended = Flag::Lowered;
            return scanner;
        }
    }
    for &byte in bytes.0 {
        let low = if byte.is_ascii_uppercase() {
            byte + 32
        } else {
            byte
        };
        if low.is_ascii_alphabetic() {
            scanner.cur_has_alpha = Flag::Raised;
        }
        if !low.is_ascii_alphanumeric() && !matches!(low, b'_' | b'-' | b':') {
            scanner.cur_all_word_chars = Flag::Lowered;
        }
        scanner.cur.0.push(low);
    }
    scanner.last_extended = Flag::Raised;
    scanner
}

/// Flushes `scanner.cur` into `scanner.best` when longer and alphabetic, then clears `scanner.cur`.
fn flush_ci_cur(mut scanner: CiWordScanner<'_>) -> CiWordScanner<'_> {
    if scanner.cur.0.len() > scanner.best.0.len() && scanner.cur_has_alpha == Flag::Raised {
        scanner.best.0.clear();
        scanner.best.0.shrink_to(MAX_CI_SCRATCH_BYTES);
        scanner.best.0.extend_from_slice(&scanner.cur.0);
        scanner.best_all_word_chars = scanner.cur_all_word_chars;
    }
    scanner.cur.0.clear();
    scanner.cur.0.shrink_to(MAX_CI_SCRATCH_BYTES);
    scanner.cur_has_alpha = Flag::Lowered;
    scanner.cur_all_word_chars = Flag::Raised;
    scanner
}

/// Returns whether `scanner.best` is a selective case-insensitive ASCII screening word in O(1).
const fn best_is_selective(scanner: &CiWordScanner<'_>) -> Flag {
    if scanner.best.0.len() >= 4 && matches!(scanner.best_all_word_chars, Flag::Raised) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Iteratively scans `root` for the longest required contiguous case-insensitive ASCII word.
fn scan_ci_words<'a>(mut scanner: CiWordScanner<'a>, root: &'a Hir) -> CiWordScanner<'a> {
    scanner.stack.clear();
    scanner.stack.shrink_to(MAX_CI_STACK_FRAMES);
    scanner.cur.0.clear();
    scanner.cur.0.shrink_to(MAX_CI_SCRATCH_BYTES);
    scanner.cur_has_alpha = Flag::Lowered;
    scanner.cur_all_word_chars = Flag::Raised;
    scanner.best.0.clear();
    scanner.best.0.shrink_to(MAX_CI_SCRATCH_BYTES);
    scanner.best_all_word_chars = Flag::Raised;
    scanner.stack.push(CiScanFrame::Node(root));
    while let Some(frame) = scanner.stack.pop() {
        match frame {
            CiScanFrame::Node(hir) => match hir.kind() {
                HirKind::Capture(cap) => scanner.stack.push(CiScanFrame::Node(&cap.sub)),
                HirKind::Repetition(rep) if rep.min >= 1 => {
                    scanner.stack.push(CiScanFrame::Node(&rep.sub));
                }
                HirKind::Concat(parts) if !parts.is_empty() => {
                    scanner.stack.push(CiScanFrame::Concat(parts));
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
                    scanner = flush_ci_cur(scanner);
                    continue;
                };
                if let HirKind::Literal(lit) = part.kind() {
                    scanner = append_ascii_graphic(scanner, CompilerBytes(&lit.0));
                } else {
                    let folded = ci_byte(part);
                    if folded.0 != 0 {
                        if folded.0.is_ascii_alphabetic() {
                            scanner.cur_has_alpha = Flag::Raised;
                        }
                        if is_ci_word_char(folded) == Flag::Lowered {
                            scanner.cur_all_word_chars = Flag::Lowered;
                        }
                        scanner.cur.0.push(folded.0);
                        scanner.last_extended = Flag::Raised;
                    } else {
                        scanner.last_extended = Flag::Lowered;
                    }
                }
                if scanner.last_extended == Flag::Raised {
                    if rest.is_empty() {
                        scanner = flush_ci_cur(scanner);
                    } else {
                        scanner.stack.push(CiScanFrame::Concat(rest));
                    }
                } else {
                    scanner = flush_ci_cur(scanner);
                    if !rest.is_empty() {
                        scanner.stack.push(CiScanFrame::Concat(rest));
                    }
                    scanner.stack.push(CiScanFrame::Node(part));
                }
            }
        }
    }
    scanner
}

/// Extracts required case-insensitive ASCII words from `hir` for whole-file screening.
pub(super) fn extract_ci_ascii_words(hir: &Hir) -> CiAsciiWords {
    let mut scanner = CiWordScanner {
        stack: Vec::with_capacity(16),
        cur: ByteVec(Vec::with_capacity(32)),
        cur_has_alpha: Flag::Lowered,
        cur_all_word_chars: Flag::Raised,
        best: ByteVec(Vec::with_capacity(32)),
        best_all_word_chars: Flag::Raised,
        last_extended: Flag::Lowered,
    };
    scanner = scan_ci_words(scanner, hir);
    if best_is_selective(&scanner) == Flag::Raised {
        return CiAsciiWords::Words(vec![ByteBox(scanner.best.0.into_boxed_slice())]);
    }
    let inner = unwrap_cap(hir);
    if let HirKind::Alternation(alts) = inner.kind()
        && !alts.is_empty()
        && alts.len() <= 256
    {
        let mut words = Vec::with_capacity(alts.len());
        let mut seen: FxHashSet<ByteBox> = FxHashSet::with_hasher(FxBuildHasher);
        for alt in alts {
            scanner = scan_ci_words(scanner, alt);
            if best_is_selective(&scanner) == Flag::Lowered {
                return CiAsciiWords::Absent;
            }
            let key = ByteBox(Box::<[u8]>::from(scanner.best.0.as_slice()));
            if !seen.contains(&key) {
                let entry = ByteBox(Box::<[u8]>::from(scanner.best.0.as_slice()));
                seen.extend([key]);
                words.push(entry);
            }
        }
        return CiAsciiWords::Words(words);
    }
    CiAsciiWords::Absent
}
