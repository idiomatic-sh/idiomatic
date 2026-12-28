//! Iterative O(N) lexical delimiter nesting guard preventing recursive-descent stack overflow.

use super::super::super::types::SourceText;
use ryo_language::{ByteSpan, Offset};

/// Maximum delimiter nesting depth safe for `oxc_parser` on a 2 MiB thread stack in debug builds.
const MAX_DELIMITER_NESTING_DEPTH: usize = 600_usize;

/// Byte class for ordinary JavaScript/TypeScript code bytes skipped in bulk.
const CLASS_OTHER: u8 = 0_u8;
/// Byte class for opening delimiters `(`, `[`, `{`.
const CLASS_OPEN: u8 = 1_u8;
/// Byte class for non-brace closing delimiters `)`, `]`.
const CLASS_CLOSE: u8 = 2_u8;
/// Byte class for closing brace `}` (may resume an active template literal).
const CLASS_RBRACE: u8 = 3_u8;
/// Byte class for `/` (potential `//` or `/*` comment introducer).
const CLASS_SLASH: u8 = 4_u8;
/// Byte class for single quote `'`.
const CLASS_SQUOTE: u8 = 5_u8;
/// Byte class for double quote `"`.
const CLASS_DQUOTE: u8 = 6_u8;
/// Byte class for template backtick `` ` ``.
const CLASS_TICK: u8 = 7_u8;

/// 256-byte lexical class lookup table for fast skipping inside [`DelimScanMode::Code`].
///
/// Marks only `"` (`0x22`), `'` (`0x27`), `(` (`0x28`), `)` (`0x29`), `/` (`0x2F`),
/// `[` (`0x5B`), `]` (`0x5D`), `` ` `` (`0x60`), `{` (`0x7B`), and `}` (`0x7D`).
const CODE_CLASS: [u8; 256] = [
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    CLASS_DQUOTE,
    0,
    0,
    0,
    0,
    CLASS_SQUOTE,
    CLASS_OPEN,
    CLASS_CLOSE,
    0,
    0,
    0,
    0,
    0,
    CLASS_SLASH,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    CLASS_OPEN,
    0,
    CLASS_CLOSE,
    0,
    0,
    CLASS_TICK,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    CLASS_OPEN,
    0,
    CLASS_RBRACE,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
];

/// Outcome of checking lexical delimiter nesting depth before invoking recursive-descent `oxc_parser`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super::super) enum NestingCheck {
    /// Nesting depth stays within safe stack bounds.
    Safe,
    /// Delimiter nesting exceeded safe stack depth at this source byte span.
    ExceededAt(ByteSpan),
}

/// Lexical scanner state for [`check_delimiter_nesting`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum DelimScanMode {
    /// Normal JavaScript/TypeScript code.
    Code,
    /// Single-line `//` comment.
    LineComment,
    /// Multi-line `/* ... */` comment.
    BlockComment,
    /// Single-quoted string literal `'...'`.
    SingleQuote,
    /// Double-quoted string literal `"..."`.
    DoubleQuote,
    /// Template literal body `` `...` ``.
    Template,
}

/// Closed outcome of locating the next special byte in [`DelimScanMode::Code`].
enum CodeScanHit {
    /// Reached end of input without encountering any delimiter, quote, or slash.
    End,
    /// Found a special byte at relative offset `offset` with class `class`.
    Special {
        /// Byte offset relative to the start of the scanned slice.
        offset: usize,
        /// Non-zero lexical class from [`CODE_CLASS`].
        class: u8,
    },
}

/// Closed outcome of advancing one scanner mode transition.
enum ScanProgress {
    /// Continue scanning at the updated cursor position.
    Continue(usize),
    /// Reached end of input safely.
    Safe,
    /// Delimiter nesting exceeded safe stack depth at this span.
    ExceededAt(ByteSpan),
}

/// Look up the [`CODE_CLASS`] of a single source byte without panicking bounds checks.
#[inline]
fn code_class(byte: u8) -> u8 {
    CODE_CLASS
        .get(usize::from(byte))
        .copied()
        .unwrap_or(CLASS_OTHER)
}

/// Locate the next special code byte in `rest`, skipping ordinary code bytes 4 at a time.
#[inline]
fn find_next_code_special(rest: &[u8]) -> CodeScanHit {
    let (chunks, tail) = rest.as_chunks::<4>();
    let mut rel = 0_usize;
    for &[byte0, byte1, byte2, byte3] in chunks {
        let cls0 = code_class(byte0);
        let cls1 = code_class(byte1);
        let cls2 = code_class(byte2);
        let cls3 = code_class(byte3);
        if (cls0 | cls1 | cls2 | cls3) == CLASS_OTHER {
            rel += 4_usize;
            continue;
        }
        if cls0 != CLASS_OTHER {
            return CodeScanHit::Special {
                offset: rel,
                class: cls0,
            };
        }
        if cls1 != CLASS_OTHER {
            return CodeScanHit::Special {
                offset: rel + 1_usize,
                class: cls1,
            };
        }
        if cls2 != CLASS_OTHER {
            return CodeScanHit::Special {
                offset: rel + 2_usize,
                class: cls2,
            };
        }
        return CodeScanHit::Special {
            offset: rel + 3_usize,
            class: cls3,
        };
    }
    for &byte in tail {
        let cls = code_class(byte);
        if cls != CLASS_OTHER {
            return CodeScanHit::Special {
                offset: rel,
                class: cls,
            };
        }
        rel += 1_usize;
    }
    CodeScanHit::End
}

/// Mutable state for [`check_delimiter_nesting`].
struct DelimScanner {
    /// Current nesting depth of open delimiters.
    depth: usize,
    /// Active lexical scanner mode.
    mode: DelimScanMode,
    /// Saved depths at active template interpolation `${` sites.
    template_braces: Vec<usize>,
}

impl DelimScanner {
    /// Advance tightly across [`DelimScanMode::Code`] until EOF, nesting overflow, or mode change.
    fn scan_code(&mut self, bytes: &[u8], mut idx: usize) -> ScanProgress {
        loop {
            let Some(rest) = bytes.get(idx..) else {
                return ScanProgress::Safe;
            };
            let CodeScanHit::Special { offset, class } = find_next_code_special(rest) else {
                return ScanProgress::Safe;
            };
            let hit = idx + offset;
            match class {
                CLASS_OPEN => {
                    self.depth = self.depth.saturating_add(1_usize);
                    if self.depth > MAX_DELIMITER_NESTING_DEPTH {
                        let start = u32::try_from(hit).unwrap_or(u32::MAX);
                        return ScanProgress::ExceededAt(ByteSpan {
                            start: Offset::from(start),
                            end: Offset::from(start.saturating_add(1_u32)),
                        });
                    }
                    idx = hit + 1_usize;
                }
                CLASS_CLOSE => {
                    self.depth = self.depth.saturating_sub(1_usize);
                    idx = hit + 1_usize;
                }
                CLASS_RBRACE => {
                    self.depth = self.depth.saturating_sub(1_usize);
                    if self.template_braces.last().copied() == Some(self.depth)
                        && self.template_braces.pop().is_some()
                    {
                        self.mode = DelimScanMode::Template;
                        return ScanProgress::Continue(hit + 1_usize);
                    }
                    idx = hit + 1_usize;
                }
                CLASS_SLASH => match bytes.get(hit + 1_usize).copied() {
                    Some(b'/') => {
                        self.mode = DelimScanMode::LineComment;
                        return ScanProgress::Continue(hit + 2_usize);
                    }
                    Some(b'*') => {
                        self.mode = DelimScanMode::BlockComment;
                        return ScanProgress::Continue(hit + 2_usize);
                    }
                    Some(_) | None => idx = hit + 1_usize,
                },
                CLASS_SQUOTE => {
                    self.mode = DelimScanMode::SingleQuote;
                    return ScanProgress::Continue(hit + 1_usize);
                }
                CLASS_DQUOTE => {
                    self.mode = DelimScanMode::DoubleQuote;
                    return ScanProgress::Continue(hit + 1_usize);
                }
                CLASS_TICK => {
                    self.mode = DelimScanMode::Template;
                    return ScanProgress::Continue(hit + 1_usize);
                }
                _ => idx = hit + 1_usize,
            }
        }
    }

    /// Advance across a quoted string literal using a tight slice scan for the close quote or `\`.
    fn scan_quoted(&mut self, bytes: &[u8], mut idx: usize, quote: u8) -> ScanProgress {
        loop {
            let Some(rest) = bytes.get(idx..) else {
                return ScanProgress::Safe;
            };
            let Some(rel) = rest.iter().position(|&byte| byte == quote || byte == b'\\') else {
                return ScanProgress::Safe;
            };
            let hit = idx + rel;
            if bytes.get(hit) == Some(&b'\\') {
                idx = hit.saturating_add(2_usize);
            } else {
                self.mode = DelimScanMode::Code;
                return ScanProgress::Continue(hit + 1_usize);
            }
        }
    }

    /// Advance across a template literal body using a tight slice scan for `` ` ``, `\`, or `${`.
    fn scan_template(&mut self, bytes: &[u8], mut idx: usize) -> ScanProgress {
        loop {
            let Some(rest) = bytes.get(idx..) else {
                return ScanProgress::Safe;
            };
            let Some(rel) = rest
                .iter()
                .position(|&byte| byte == b'`' || byte == b'\\' || byte == b'$')
            else {
                return ScanProgress::Safe;
            };
            let hit = idx + rel;
            let hit_byte = bytes.get(hit).copied();
            if hit_byte == Some(b'\\') {
                idx = hit.saturating_add(2_usize);
            } else if hit_byte == Some(b'`') {
                self.mode = DelimScanMode::Code;
                return ScanProgress::Continue(hit + 1_usize);
            } else if hit_byte == Some(b'$') && bytes.get(hit + 1_usize) == Some(&b'{') {
                self.template_braces.push(self.depth);
                self.depth = self.depth.saturating_add(1_usize);
                if self.depth > MAX_DELIMITER_NESTING_DEPTH {
                    let start = u32::try_from(hit).unwrap_or(u32::MAX);
                    return ScanProgress::ExceededAt(ByteSpan {
                        start: Offset::from(start),
                        end: Offset::from(start.saturating_add(2_u32)),
                    });
                }
                self.mode = DelimScanMode::Code;
                return ScanProgress::Continue(hit + 2_usize);
            } else {
                idx = hit + 1_usize;
            }
        }
    }

    /// Advance across a block comment `/* ... */` by jumping directly between `*` bytes.
    fn scan_block_comment(&mut self, bytes: &[u8], mut idx: usize) -> ScanProgress {
        loop {
            let Some(rest) = bytes.get(idx..) else {
                return ScanProgress::Safe;
            };
            let Some(rel) = rest.iter().position(|&byte| byte == b'*') else {
                return ScanProgress::Safe;
            };
            let hit = idx + rel;
            if bytes.get(hit + 1_usize) == Some(&b'/') {
                self.mode = DelimScanMode::Code;
                return ScanProgress::Continue(hit + 2_usize);
            }
            idx = hit + 1_usize;
        }
    }

    /// Execute the iterative lexical delimiter nesting scan over `bytes`.
    fn run(&mut self, bytes: &[u8]) -> NestingCheck {
        let mut idx = 0_usize;
        loop {
            let progress = match self.mode {
                DelimScanMode::Code => self.scan_code(bytes, idx),
                DelimScanMode::LineComment => {
                    let Some(rest) = bytes.get(idx..) else {
                        return NestingCheck::Safe;
                    };
                    let Some(rel) = rest.iter().position(|&byte| byte == b'\n') else {
                        return NestingCheck::Safe;
                    };
                    self.mode = DelimScanMode::Code;
                    ScanProgress::Continue(idx + rel + 1_usize)
                }
                DelimScanMode::BlockComment => self.scan_block_comment(bytes, idx),
                DelimScanMode::SingleQuote => self.scan_quoted(bytes, idx, b'\''),
                DelimScanMode::DoubleQuote => self.scan_quoted(bytes, idx, b'"'),
                DelimScanMode::Template => self.scan_template(bytes, idx),
            };
            match progress {
                ScanProgress::Continue(next) => idx = next,
                ScanProgress::Safe => return NestingCheck::Safe,
                ScanProgress::ExceededAt(span) => return NestingCheck::ExceededAt(span),
            }
        }
    }
}

/// Check lexical delimiter nesting depth in `O(N)` before calling recursive-descent `oxc_parser`.
pub(in super::super::super) fn check_delimiter_nesting(source: SourceText<'_>) -> NestingCheck {
    let bytes = source.0.as_bytes();
    if bytes.len() <= MAX_DELIMITER_NESTING_DEPTH {
        return NestingCheck::Safe;
    }
    let mut open_count = 0_usize;
    for &byte in bytes {
        open_count += usize::from(byte == b'(' || byte == b'{' || byte == b'[');
    }
    if open_count <= MAX_DELIMITER_NESTING_DEPTH {
        return NestingCheck::Safe;
    }
    let mut scanner = DelimScanner {
        depth: 0_usize,
        mode: DelimScanMode::Code,
        template_braces: Vec::new(),
    };
    scanner.run(bytes)
}

#[cfg(test)]
#[path = "nesting_test.rs"]
mod tests;
