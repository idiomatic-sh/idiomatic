//! Iterative O(N) lexical delimiter nesting guard preventing recursive-descent stack overflow.

use super::super::types::SourceText;
use ryo_language::{ByteSpan, Offset};

/// Maximum delimiter nesting depth safe for `oxc_parser` on a 2 MiB thread stack in debug builds.
pub(super) const MAX_DELIMITER_NESTING_DEPTH: usize = 600_usize;

/// One lexical byte class stored in [`CODE_CLASS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct ByteClass(pub u8);

/// One raw source byte classified by [`code_class`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct SourceByte(pub u8);

/// Current delimiter nesting depth counter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
struct DelimDepth(usize);

/// Cursor byte offset inside the scanned source slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
struct ScanPos(usize);

/// Byte class for ordinary JavaScript/TypeScript code bytes skipped in bulk.
pub(super) const CLASS_OTHER: ByteClass = ByteClass(0_u8);
/// Byte class for opening delimiters `(`, `[`, `{`.
pub(super) const CLASS_OPEN: ByteClass = ByteClass(1_u8);
/// Byte class for non-brace closing delimiters `)`, `]`.
pub(super) const CLASS_CLOSE: ByteClass = ByteClass(2_u8);
/// Byte class for closing brace `}` (may resume an active template literal).
pub(super) const CLASS_RBRACE: ByteClass = ByteClass(3_u8);
/// Byte class for `/` (potential `//` or `/*` comment introducer).
pub(super) const CLASS_SLASH: ByteClass = ByteClass(4_u8);
/// Byte class for single quote `'`.
pub(super) const CLASS_SQUOTE: ByteClass = ByteClass(5_u8);
/// Byte class for double quote `"`.
pub(super) const CLASS_DQUOTE: ByteClass = ByteClass(6_u8);
/// Byte class for template backtick `` ` ``.
pub(super) const CLASS_TICK: ByteClass = ByteClass(7_u8);

/// 256-byte lexical class lookup table for fast skipping inside [`DelimScanMode::Code`].
///
/// Marks only `"` (`0x22`), `'` (`0x27`), `(` (`0x28`), `)` (`0x29`), `/` (`0x2F`),
/// `[` (`0x5B`), `]` (`0x5D`), `` ` `` (`0x60`), `{` (`0x7B`), and `}` (`0x7D`).
const CODE_CLASS: [u8; 256] = {
    let mut table = [CLASS_OTHER.0; 256];
    table[0x22_usize] = CLASS_DQUOTE.0;
    table[0x27_usize] = CLASS_SQUOTE.0;
    table[0x28_usize] = CLASS_OPEN.0;
    table[0x29_usize] = CLASS_CLOSE.0;
    table[0x2F_usize] = CLASS_SLASH.0;
    table[0x5B_usize] = CLASS_OPEN.0;
    table[0x5D_usize] = CLASS_CLOSE.0;
    table[0x60_usize] = CLASS_TICK.0;
    table[0x7B_usize] = CLASS_OPEN.0;
    table[0x7D_usize] = CLASS_RBRACE.0;
    table
};

/// Outcome of checking lexical delimiter nesting depth before invoking recursive-descent `oxc_parser`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum NestingCheck {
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

/// Closed outcome of advancing one scanner step.
enum StepOutcome {
    /// Continue scanning at the updated cursor position.
    Next(ScanPos),
    /// Delimiter nesting exceeded safe stack depth at this span.
    ExceededAt(ByteSpan),
}

/// Look up the [`CODE_CLASS`] of a single source byte without panicking bounds checks.
#[inline]
pub(super) fn code_class(byte: SourceByte) -> ByteClass {
    ByteClass(CODE_CLASS[usize::from(byte.0)])
}

/// Convert a byte offset and token width into a saturating `ByteSpan` without lossy `.unwrap_or`.
#[inline]
fn exceeded_span(pos: ScanPos, width: ScanPos) -> ByteSpan {
    let start = match u32::try_from(pos.0) {
        Ok(val) => val,
        Err(_) => u32::MAX,
    };
    let span_w = match u32::try_from(width.0) {
        Ok(val) => val,
        Err(_) => 1_u32,
    };
    ByteSpan {
        start: Offset::from(start),
        end: Offset::from(start.saturating_add(span_w)),
    }
}

/// Mutable state for [`check_delimiter_nesting`].
struct DelimScanner {
    /// Current nesting depth of open delimiters.
    depth: DelimDepth,
    /// Active lexical scanner mode.
    mode: DelimScanMode,
    /// Saved depths at active template interpolation `${` sites.
    template_braces: Vec<DelimDepth>,
}

impl DelimScanner {
    /// Advance one code-mode step, skipping 4 ordinary bytes at a time when possible.
    #[inline]
    fn step_code(&mut self, source: SourceText<'_>, idx: ScanPos) -> StepOutcome {
        let bytes = source.0.as_bytes();
        if let Some(&[b0, b1, b2, b3]) = bytes.get(idx.0..idx.0.saturating_add(4_usize)) {
            let c0 = CODE_CLASS[usize::from(b0)];
            let c1 = CODE_CLASS[usize::from(b1)];
            let c2 = CODE_CLASS[usize::from(b2)];
            let c3 = CODE_CLASS[usize::from(b3)];
            if (c0 | c1 | c2 | c3) == CLASS_OTHER.0 {
                return StepOutcome::Next(ScanPos(idx.0 + 4_usize));
            }
        }
        let Some(&byte) = bytes.get(idx.0) else {
            return StepOutcome::Next(ScanPos(bytes.len()));
        };
        let cls = code_class(SourceByte(byte));
        if cls == CLASS_OTHER {
            return StepOutcome::Next(ScanPos(idx.0 + 1_usize));
        }
        if cls == CLASS_OPEN {
            self.depth = DelimDepth(self.depth.0.saturating_add(1_usize));
            if self.depth.0 > MAX_DELIMITER_NESTING_DEPTH {
                return StepOutcome::ExceededAt(exceeded_span(idx, ScanPos(1_usize)));
            }
            return StepOutcome::Next(ScanPos(idx.0 + 1_usize));
        }
        if cls == CLASS_CLOSE {
            self.depth = DelimDepth(self.depth.0.saturating_sub(1_usize));
            return StepOutcome::Next(ScanPos(idx.0 + 1_usize));
        }
        if cls == CLASS_RBRACE {
            self.depth = DelimDepth(self.depth.0.saturating_sub(1_usize));
            if self.template_braces.last().copied() == Some(self.depth)
                && self.template_braces.pop().is_some()
            {
                self.mode = DelimScanMode::Template;
            }
            return StepOutcome::Next(ScanPos(idx.0 + 1_usize));
        }
        if cls == CLASS_SLASH {
            return match bytes.get(idx.0 + 1_usize).copied() {
                Some(b'/') => {
                    self.mode = DelimScanMode::LineComment;
                    StepOutcome::Next(ScanPos(idx.0 + 2_usize))
                }
                Some(b'*') => {
                    self.mode = DelimScanMode::BlockComment;
                    StepOutcome::Next(ScanPos(idx.0 + 2_usize))
                }
                Some(_) | None => StepOutcome::Next(ScanPos(idx.0 + 1_usize)),
            };
        }
        if cls == CLASS_SQUOTE {
            self.mode = DelimScanMode::SingleQuote;
        } else if cls == CLASS_DQUOTE {
            self.mode = DelimScanMode::DoubleQuote;
        } else if cls == CLASS_TICK {
            self.mode = DelimScanMode::Template;
        } else {
            // Covered all non-zero byte classes.
        }
        StepOutcome::Next(ScanPos(idx.0 + 1_usize))
    }

    /// Advance one non-code step inside a comment, quoted string, or template literal.
    #[inline]
    fn step_non_code(&mut self, source: SourceText<'_>, idx: ScanPos) -> StepOutcome {
        let bytes = source.0.as_bytes();
        let Some(&byte) = bytes.get(idx.0) else {
            return StepOutcome::Next(ScanPos(bytes.len()));
        };
        match self.mode {
            DelimScanMode::LineComment => {
                if byte == b'\n' {
                    self.mode = DelimScanMode::Code;
                }
                StepOutcome::Next(ScanPos(idx.0 + 1_usize))
            }
            DelimScanMode::BlockComment => {
                if byte == b'*' && bytes.get(idx.0 + 1_usize) == Some(&b'/') {
                    self.mode = DelimScanMode::Code;
                    StepOutcome::Next(ScanPos(idx.0 + 2_usize))
                } else {
                    StepOutcome::Next(ScanPos(idx.0 + 1_usize))
                }
            }
            DelimScanMode::SingleQuote | DelimScanMode::DoubleQuote => {
                let quote = if self.mode == DelimScanMode::SingleQuote {
                    b'\''
                } else {
                    b'"'
                };
                if byte == b'\\' {
                    StepOutcome::Next(ScanPos(idx.0.saturating_add(2_usize)))
                } else {
                    if byte == quote {
                        self.mode = DelimScanMode::Code;
                    }
                    StepOutcome::Next(ScanPos(idx.0 + 1_usize))
                }
            }
            DelimScanMode::Template => {
                if byte == b'\\' {
                    StepOutcome::Next(ScanPos(idx.0.saturating_add(2_usize)))
                } else if byte == b'`' {
                    self.mode = DelimScanMode::Code;
                    StepOutcome::Next(ScanPos(idx.0 + 1_usize))
                } else if byte == b'$' && bytes.get(idx.0 + 1_usize) == Some(&b'{') {
                    self.template_braces.push(self.depth);
                    self.depth = DelimDepth(self.depth.0.saturating_add(1_usize));
                    if self.depth.0 > MAX_DELIMITER_NESTING_DEPTH {
                        return StepOutcome::ExceededAt(exceeded_span(idx, ScanPos(2_usize)));
                    }
                    self.mode = DelimScanMode::Code;
                    StepOutcome::Next(ScanPos(idx.0 + 2_usize))
                } else {
                    StepOutcome::Next(ScanPos(idx.0 + 1_usize))
                }
            }
            DelimScanMode::Code => StepOutcome::Next(ScanPos(idx.0 + 1_usize)),
        }
    }

    /// Execute the single-loop iterative lexical delimiter nesting scan over `source`.
    fn run(&mut self, source: SourceText<'_>) -> NestingCheck {
        let len = source.0.len();
        let mut idx = ScanPos(0_usize);
        while idx.0 < len {
            let outcome = if self.mode == DelimScanMode::Code {
                self.step_code(source, idx)
            } else {
                self.step_non_code(source, idx)
            };
            match outcome {
                StepOutcome::Next(next) => idx = next,
                StepOutcome::ExceededAt(span) => return NestingCheck::ExceededAt(span),
            }
        }
        NestingCheck::Safe
    }
}

/// Check lexical delimiter nesting depth in `O(N)` before calling recursive-descent `oxc_parser`.
pub(in super::super) fn check_delimiter_nesting(source: SourceText<'_>) -> NestingCheck {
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
        depth: DelimDepth(0_usize),
        mode: DelimScanMode::Code,
        template_braces: Vec::new(),
    };
    scanner.run(source)
}
