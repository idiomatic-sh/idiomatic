//! Iterative O(N) lexical delimiter nesting guard preventing recursive-descent stack overflow.

use super::super::super::types::SourceText;
use ryo_language::{ByteSpan, Offset};

/// Maximum delimiter nesting depth safe for `oxc_parser` on a 2 MiB thread stack in debug builds.
const MAX_DELIMITER_NESTING_DEPTH: usize = 600_usize;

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

/// Step result for one scanned byte inside [`check_delimiter_nesting`].
#[derive(Clone, Copy)]
enum DelimStep {
    /// Advance cursor by this byte delta and continue scanning.
    Advance(usize),
    /// Delimiter nesting exceeded safe stack depth at this source span.
    ExceededAt(ByteSpan),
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
    /// Process one byte in [`DelimScanMode::Code`].
    fn step_code(&mut self, bytes: &[u8], idx: usize, byte: u8) -> DelimStep {
        let next = bytes.get(idx.saturating_add(1_usize)).copied();
        if byte == b'/' && next == Some(b'/') {
            self.mode = DelimScanMode::LineComment;
            return DelimStep::Advance(2_usize);
        }
        if byte == b'/' && next == Some(b'*') {
            self.mode = DelimScanMode::BlockComment;
            return DelimStep::Advance(2_usize);
        }
        if byte == b'\'' {
            self.mode = DelimScanMode::SingleQuote;
        } else if byte == b'"' {
            self.mode = DelimScanMode::DoubleQuote;
        } else if byte == b'`' {
            self.mode = DelimScanMode::Template;
        } else if matches!(byte, b'(' | b'{' | b'[') {
            self.depth = self.depth.saturating_add(1_usize);
            if self.depth > MAX_DELIMITER_NESTING_DEPTH {
                let start = u32::try_from(idx).unwrap_or(u32::MAX);
                return DelimStep::ExceededAt(ByteSpan {
                    start: Offset::from(start),
                    end: Offset::from(start.saturating_add(1_u32)),
                });
            }
        } else if byte == b'}' {
            self.depth = self.depth.saturating_sub(1_usize);
            if self.template_braces.last().copied() == Some(self.depth)
                && self.template_braces.pop().is_some()
            {
                self.mode = DelimScanMode::Template;
            }
        } else if matches!(byte, b')' | b']') {
            self.depth = self.depth.saturating_sub(1_usize);
        } else {
            // Other code byte.
        }
        DelimStep::Advance(1_usize)
    }

    /// Process one byte inside a comment, quoted string, or template body.
    fn step_non_code(&mut self, bytes: &[u8], idx: usize, byte: u8) -> DelimStep {
        match self.mode {
            DelimScanMode::Code => DelimStep::Advance(1_usize),
            DelimScanMode::LineComment => {
                if byte == b'\n' {
                    self.mode = DelimScanMode::Code;
                }
                DelimStep::Advance(1_usize)
            }
            DelimScanMode::BlockComment => {
                if byte == b'*' && bytes.get(idx.saturating_add(1_usize)) == Some(&b'/') {
                    self.mode = DelimScanMode::Code;
                    return DelimStep::Advance(2_usize);
                }
                DelimStep::Advance(1_usize)
            }
            DelimScanMode::SingleQuote | DelimScanMode::DoubleQuote => {
                if byte == b'\\' {
                    return DelimStep::Advance(2_usize);
                }
                let close = if self.mode == DelimScanMode::SingleQuote {
                    b'\''
                } else {
                    b'"'
                };
                if byte == close {
                    self.mode = DelimScanMode::Code;
                }
                DelimStep::Advance(1_usize)
            }
            DelimScanMode::Template => {
                if byte == b'\\' {
                    return DelimStep::Advance(2_usize);
                }
                if byte == b'`' {
                    self.mode = DelimScanMode::Code;
                } else if byte == b'$' && bytes.get(idx.saturating_add(1_usize)) == Some(&b'{') {
                    self.template_braces.push(self.depth);
                    self.depth = self.depth.saturating_add(1_usize);
                    if self.depth > MAX_DELIMITER_NESTING_DEPTH {
                        let start = u32::try_from(idx).unwrap_or(u32::MAX);
                        return DelimStep::ExceededAt(ByteSpan {
                            start: Offset::from(start),
                            end: Offset::from(start.saturating_add(2_u32)),
                        });
                    }
                    self.mode = DelimScanMode::Code;
                    return DelimStep::Advance(2_usize);
                } else {
                    // Other template body byte.
                }
                DelimStep::Advance(1_usize)
            }
        }
    }
}

/// Check lexical delimiter nesting depth in `O(N)` before calling recursive-descent `oxc_parser`.
pub(in super::super::super) fn check_delimiter_nesting(source: SourceText<'_>) -> NestingCheck {
    let bytes = source.0.as_bytes();
    let mut idx = 0_usize;
    let mut scanner = DelimScanner {
        depth: 0_usize,
        mode: DelimScanMode::Code,
        template_braces: Vec::new(),
    };
    while let Some(&byte) = bytes.get(idx) {
        let step = if scanner.mode == DelimScanMode::Code {
            scanner.step_code(bytes, idx, byte)
        } else {
            scanner.step_non_code(bytes, idx, byte)
        };
        match step {
            DelimStep::Advance(delta) => idx = idx.saturating_add(delta),
            DelimStep::ExceededAt(span) => return NestingCheck::ExceededAt(span),
        }
    }
    NestingCheck::Safe
}
