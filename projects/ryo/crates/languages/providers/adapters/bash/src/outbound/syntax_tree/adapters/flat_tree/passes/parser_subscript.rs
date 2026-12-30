//! Single-loop quote-aware Bash array subscript delimiter scanner and expression classifier.

use super::super::schemas;
use super::super::types::{BashAsciiByte, BashBytes, ItemCount, NodeIdx, OptionalIdx, SourcePos};
use super::parser_core::{self, BashParser};
use ryo_language::Flag;

/// Grammatical category of a subscript inner slice `[start..end]`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SubscriptKind {
    /// Empty `[]` subscript.
    Empty,
    /// Array wildcard `@` or `*`.
    Wildcard,
    /// Valid Bash arithmetic expression (including standalone `$idx`, `"..."`, `'...'`, `i + 1`).
    Arith,
    /// General associative-array key word or concatenation (`foo.bar`, `a$b`, `"a"b`, `hello world`).
    KeyWord,
}

/// Quote state inside balanced substitution scanning.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NestedQuote {
    /// Outside quotes.
    None,
    /// Inside single quotes `'...'`.
    Single,
    /// Inside double quotes `"..."`.
    Double,
}

/// Active mode for single-loop `find_subscript_close`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CloseScanMode {
    /// Scanning top-level or nested `[...]` bracket body.
    Bracket,
    /// Inside single quotes `'...'`.
    Single,
    /// Inside double quotes `"..."`.
    Double,
    /// Inside ANSI-C `$'...'`.
    AnsiC,
    /// Inside `$(...)`, `${...}`, or `` `...` `` substitution.
    Balanced {
        /// Opening delimiter byte.
        open: BashAsciiByte,
        /// Closing delimiter byte.
        close: BashAsciiByte,
        /// Remaining nesting depth.
        depth: ItemCount,
        /// Active nested quote state.
        quote: NestedQuote,
    },
}

/// Active mode for single-loop `classify_subscript_expr`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ClassifyMode {
    /// Inspecting arithmetic tokens and operators.
    Normal,
    /// Scanning single-quoted `'...'` atom.
    Single,
    /// Scanning double-quoted `"..."` atom.
    Double,
    /// Scanning ANSI-C `$'...'` atom.
    AnsiC,
    /// Scanning numeric literal atom.
    Number,
    /// Scanning identifier atom.
    Ident,
    /// Scanning balanced `$(...)`, `${...}`, `$[...]`, `` `...` ``, or nested `[...]` atom.
    Balanced {
        /// Opening delimiter byte.
        open: BashAsciiByte,
        /// Closing delimiter byte.
        close: BashAsciiByte,
        /// Remaining nesting depth.
        depth: ItemCount,
        /// Active nested quote state.
        quote: NestedQuote,
        /// Whether this balanced construct is a nested `[...]` subscript (rejects `\n`).
        is_bracket: Flag,
    },
}

/// Single-loop classifier deciding whether a subscript slice is arithmetic or a key word.
struct SubscriptClassifier<'a> {
    /// Full source bytes.
    bytes: BashBytes<'a>,
    /// Current scan index.
    scan: SourcePos,
    /// Exclusive trimmed end index.
    hi: SourcePos,
    /// Whether the immediately preceding token was an atom.
    last_was_atom: Flag,
    /// Whether whitespace followed the preceding atom.
    saw_space: Flag,
    /// Active single-loop scanner state.
    mode: ClassifyMode,
}

impl SubscriptClassifier<'_> {
    /// Read byte at `pos` or `0` past `self.bytes.0.len()`.
    #[inline]
    pub(super) fn byte_at(&self, pos: SourcePos) -> BashAsciiByte {
        match self.bytes.0.get(pos.0) {
            Some(&byte) => BashAsciiByte(byte),
            None => BashAsciiByte(0_u8),
        }
    }

    /// Process one byte in `ClassifyMode::Normal`, returning `Flag::Raised` if classified as `KeyWord`.
    fn step_normal(&mut self, byte: BashAsciiByte) -> Flag {
        match byte.0 {
            b' ' | b'\t' | b'\r' | b'\n' => {
                if self.last_was_atom == Flag::Raised {
                    self.saw_space = Flag::Raised;
                }
                self.scan.0 = self.scan.0.saturating_add(1_usize);
            }
            b'+' | b'-' | b'*' | b'/' | b'%' | b'<' | b'>' | b'=' | b'!' | b'~' | b'&' | b'|'
            | b'^' | b'?' | b':' | b',' => {
                self.last_was_atom = Flag::Lowered;
                self.saw_space = Flag::Lowered;
                self.scan.0 = self.scan.0.saturating_add(1_usize);
            }
            b'(' => {
                if self.last_was_atom == Flag::Raised {
                    return Flag::Raised;
                }
                self.last_was_atom = Flag::Lowered;
                self.saw_space = Flag::Lowered;
                self.scan.0 = self.scan.0.saturating_add(1_usize);
            }
            b')' => {
                self.last_was_atom = Flag::Raised;
                self.saw_space = Flag::Lowered;
                self.scan.0 = self.scan.0.saturating_add(1_usize);
            }
            b'[' => {
                if self.last_was_atom == Flag::Lowered || self.saw_space == Flag::Raised {
                    return Flag::Raised;
                }
                self.scan.0 = self.scan.0.saturating_add(1_usize);
                self.mode = ClassifyMode::Balanced {
                    open: BashAsciiByte(b'['),
                    close: BashAsciiByte(b']'),
                    depth: ItemCount(1_u32),
                    quote: NestedQuote::None,
                    is_bracket: Flag::Raised,
                };
            }
            _ => {
                if self.last_was_atom == Flag::Raised {
                    return Flag::Raised;
                }
                return self.start_atom(byte);
            }
        }
        Flag::Lowered
    }

    /// Enter atom-scanning mode for `byte`, returning `Flag::Raised` if non-arithmetic.
    fn start_atom(&mut self, byte: BashAsciiByte) -> Flag {
        match byte.0 {
            b'\'' => {
                self.scan.0 = self.scan.0.saturating_add(1_usize);
                self.mode = ClassifyMode::Single;
            }
            b'"' => {
                self.scan.0 = self.scan.0.saturating_add(1_usize);
                self.mode = ClassifyMode::Double;
            }
            b'`' => {
                self.scan.0 = self.scan.0.saturating_add(1_usize);
                self.mode = ClassifyMode::Balanced {
                    open: BashAsciiByte(b'`'),
                    close: BashAsciiByte(b'`'),
                    depth: ItemCount(1_u32),
                    quote: NestedQuote::None,
                    is_bracket: Flag::Lowered,
                };
            }
            b'$' => {
                let next = self.byte_at(SourcePos(self.scan.0.saturating_add(1_usize)));
                match next.0 {
                    b'\'' => {
                        self.scan.0 = self.scan.0.saturating_add(2_usize);
                        self.mode = ClassifyMode::AnsiC;
                    }
                    b'"' => {
                        self.scan.0 = self.scan.0.saturating_add(2_usize);
                        self.mode = ClassifyMode::Double;
                    }
                    b'(' | b'{' | b'[' => {
                        let close = match next.0 {
                            b'(' => b')',
                            b'{' => b'}',
                            _ => b']',
                        };
                        self.scan.0 = self.scan.0.saturating_add(2_usize);
                        self.mode = ClassifyMode::Balanced {
                            open: next,
                            close: BashAsciiByte(close),
                            depth: ItemCount(1_u32),
                            quote: NestedQuote::None,
                            is_bracket: Flag::Lowered,
                        };
                    }
                    b'`' => {
                        self.scan.0 = self.scan.0.saturating_add(2_usize);
                        self.mode = ClassifyMode::Balanced {
                            open: BashAsciiByte(b'`'),
                            close: BashAsciiByte(b'`'),
                            depth: ItemCount(1_u32),
                            quote: NestedQuote::None,
                            is_bracket: Flag::Lowered,
                        };
                    }
                    _ if parser_core::is_ident_start(next) == Flag::Raised => {
                        self.scan.0 = self.scan.0.saturating_add(2_usize);
                        self.mode = ClassifyMode::Ident;
                    }
                    _ if parser_core::is_special_var(next) == Flag::Raised => {
                        self.scan.0 = self.scan.0.saturating_add(2_usize);
                        self.last_was_atom = Flag::Raised;
                        self.saw_space = Flag::Lowered;
                    }
                    _ => return Flag::Raised,
                }
            }
            _ if byte.0.is_ascii_digit() => {
                self.scan.0 = self.scan.0.saturating_add(1_usize);
                self.mode = ClassifyMode::Number;
            }
            _ if parser_core::is_ident_start(byte) == Flag::Raised => {
                self.scan.0 = self.scan.0.saturating_add(1_usize);
                self.mode = ClassifyMode::Ident;
            }
            _ => return Flag::Raised,
        }
        Flag::Lowered
    }

    /// Run single-loop classification across `self.scan..self.hi`.
    pub(super) fn classify(&mut self) -> SubscriptKind {
        while self.scan < self.hi {
            let byte = self.byte_at(self.scan);
            match self.mode {
                ClassifyMode::Normal => {
                    if self.step_normal(byte) == Flag::Raised {
                        return SubscriptKind::KeyWord;
                    }
                }
                ClassifyMode::Single => {
                    self.scan.0 = self.scan.0.saturating_add(1_usize);
                    if byte.0 == b'\'' {
                        self.mode = ClassifyMode::Normal;
                        self.last_was_atom = Flag::Raised;
                        self.saw_space = Flag::Lowered;
                    }
                }
                ClassifyMode::Double => {
                    if byte.0 == b'\\' {
                        self.scan.0 = self.scan.0.saturating_add(2_usize);
                    } else {
                        self.scan.0 = self.scan.0.saturating_add(1_usize);
                        if byte.0 == b'"' {
                            self.mode = ClassifyMode::Normal;
                            self.last_was_atom = Flag::Raised;
                            self.saw_space = Flag::Lowered;
                        }
                    }
                }
                ClassifyMode::AnsiC => {
                    if byte.0 == b'\\' {
                        self.scan.0 = self.scan.0.saturating_add(2_usize);
                    } else {
                        self.scan.0 = self.scan.0.saturating_add(1_usize);
                        if byte.0 == b'\'' {
                            self.mode = ClassifyMode::Normal;
                            self.last_was_atom = Flag::Raised;
                            self.saw_space = Flag::Lowered;
                        }
                    }
                }
                ClassifyMode::Number => {
                    if byte.0.is_ascii_alphanumeric() || matches!(byte.0, b'#' | b'_' | b'@') {
                        self.scan.0 = self.scan.0.saturating_add(1_usize);
                    } else {
                        self.mode = ClassifyMode::Normal;
                        self.last_was_atom = Flag::Raised;
                        self.saw_space = Flag::Lowered;
                    }
                }
                ClassifyMode::Ident => {
                    if parser_core::is_ident_cont(byte) == Flag::Raised {
                        self.scan.0 = self.scan.0.saturating_add(1_usize);
                    } else {
                        self.mode = ClassifyMode::Normal;
                        self.last_was_atom = Flag::Raised;
                        self.saw_space = Flag::Lowered;
                    }
                }
                ClassifyMode::Balanced {
                    open,
                    close,
                    mut depth,
                    mut quote,
                    is_bracket,
                } => {
                    match quote {
                        NestedQuote::Single => {
                            self.scan.0 = self.scan.0.saturating_add(1_usize);
                            if byte.0 == b'\'' {
                                quote = NestedQuote::None;
                            }
                        }
                        NestedQuote::Double => {
                            if byte.0 == b'\\' {
                                self.scan.0 = self.scan.0.saturating_add(2_usize);
                            } else {
                                self.scan.0 = self.scan.0.saturating_add(1_usize);
                                if byte.0 == b'"' {
                                    quote = NestedQuote::None;
                                }
                            }
                        }
                        NestedQuote::None => {
                            if byte.0 == b'\\' {
                                self.scan.0 = self.scan.0.saturating_add(2_usize);
                            } else if is_bracket == Flag::Raised && byte.0 == b'\n' {
                                return SubscriptKind::KeyWord;
                            } else if byte.0 == b'\'' {
                                self.scan.0 = self.scan.0.saturating_add(1_usize);
                                quote = NestedQuote::Single;
                            } else if byte.0 == b'"' {
                                self.scan.0 = self.scan.0.saturating_add(1_usize);
                                quote = NestedQuote::Double;
                            } else if byte == close {
                                depth.0 = depth.0.saturating_sub(1_u32);
                                self.scan.0 = self.scan.0.saturating_add(1_usize);
                            } else if byte == open && open != close {
                                depth.0 = depth.0.saturating_add(1_u32);
                                self.scan.0 = self.scan.0.saturating_add(1_usize);
                            } else {
                                self.scan.0 = self.scan.0.saturating_add(1_usize);
                            }
                        }
                    }
                    if depth.0 == 0_u32 {
                        self.mode = ClassifyMode::Normal;
                        self.last_was_atom = Flag::Raised;
                        self.saw_space = Flag::Lowered;
                    } else {
                        self.mode = ClassifyMode::Balanced {
                            open,
                            close,
                            depth,
                            quote,
                            is_bracket,
                        };
                    }
                }
            }
        }
        if matches!(
            self.mode,
            ClassifyMode::Normal | ClassifyMode::Number | ClassifyMode::Ident
        ) && self.scan == self.hi
        {
            SubscriptKind::Arith
        } else {
            SubscriptKind::KeyWord
        }
    }
}

impl BashParser<'_, '_> {
    /// Find the matching unquoted closing `]` for an opening `[` at `lbracket_pos` in a single flat loop.
    pub(super) fn find_subscript_close(&self, lbracket_pos: SourcePos) -> OptionalIdx {
        let mut scan = lbracket_pos.0.saturating_add(1_usize);
        let mut bracket_depth = 1_usize;
        let mut mode = CloseScanMode::Bracket;
        while scan < self.bytes.0.len() {
            let byte = self.byte_at(SourcePos(scan));
            match mode {
                CloseScanMode::Single => {
                    scan = scan.saturating_add(1_usize);
                    if byte.0 == b'\'' {
                        mode = CloseScanMode::Bracket;
                    }
                }
                CloseScanMode::Double => {
                    if byte.0 == b'\\' {
                        scan = scan.saturating_add(2_usize);
                    } else {
                        scan = scan.saturating_add(1_usize);
                        if byte.0 == b'"' {
                            mode = CloseScanMode::Bracket;
                        }
                    }
                }
                CloseScanMode::AnsiC => {
                    if byte.0 == b'\\' {
                        scan = scan.saturating_add(2_usize);
                    } else {
                        scan = scan.saturating_add(1_usize);
                        if byte.0 == b'\'' {
                            mode = CloseScanMode::Bracket;
                        }
                    }
                }
                CloseScanMode::Balanced {
                    open,
                    close,
                    mut depth,
                    mut quote,
                } => {
                    match quote {
                        NestedQuote::Single => {
                            scan = scan.saturating_add(1_usize);
                            if byte.0 == b'\'' {
                                quote = NestedQuote::None;
                            }
                        }
                        NestedQuote::Double => {
                            if byte.0 == b'\\' {
                                scan = scan.saturating_add(2_usize);
                            } else {
                                scan = scan.saturating_add(1_usize);
                                if byte.0 == b'"' {
                                    quote = NestedQuote::None;
                                }
                            }
                        }
                        NestedQuote::None => {
                            if byte.0 == b'\\' {
                                scan = scan.saturating_add(2_usize);
                            } else if byte.0 == b'\'' {
                                scan = scan.saturating_add(1_usize);
                                quote = NestedQuote::Single;
                            } else if byte.0 == b'"' {
                                scan = scan.saturating_add(1_usize);
                                quote = NestedQuote::Double;
                            } else if byte == close {
                                depth.0 = depth.0.saturating_sub(1_u32);
                                scan = scan.saturating_add(1_usize);
                            } else if byte == open && open != close {
                                depth.0 = depth.0.saturating_add(1_u32);
                                scan = scan.saturating_add(1_usize);
                            } else {
                                scan = scan.saturating_add(1_usize);
                            }
                        }
                    }
                    mode = if depth.0 == 0_u32 {
                        CloseScanMode::Bracket
                    } else {
                        CloseScanMode::Balanced {
                            open,
                            close,
                            depth,
                            quote,
                        }
                    };
                }
                CloseScanMode::Bracket => match byte.0 {
                    b'\\' => scan = scan.saturating_add(2_usize),
                    b'\'' => {
                        scan = scan.saturating_add(1_usize);
                        mode = CloseScanMode::Single;
                    }
                    b'"' => {
                        scan = scan.saturating_add(1_usize);
                        mode = CloseScanMode::Double;
                    }
                    b'$' if self.bytes.0.get(scan.saturating_add(1_usize)) == Some(&b'\'') => {
                        scan = scan.saturating_add(2_usize);
                        mode = CloseScanMode::AnsiC;
                    }
                    b'$' if self.bytes.0.get(scan.saturating_add(1_usize)) == Some(&b'(') => {
                        scan = scan.saturating_add(2_usize);
                        mode = CloseScanMode::Balanced {
                            open: BashAsciiByte(b'('),
                            close: BashAsciiByte(b')'),
                            depth: ItemCount(1_u32),
                            quote: NestedQuote::None,
                        };
                    }
                    b'$' if self.bytes.0.get(scan.saturating_add(1_usize)) == Some(&b'{') => {
                        scan = scan.saturating_add(2_usize);
                        mode = CloseScanMode::Balanced {
                            open: BashAsciiByte(b'{'),
                            close: BashAsciiByte(b'}'),
                            depth: ItemCount(1_u32),
                            quote: NestedQuote::None,
                        };
                    }
                    b'`' => {
                        scan = scan.saturating_add(1_usize);
                        mode = CloseScanMode::Balanced {
                            open: BashAsciiByte(b'`'),
                            close: BashAsciiByte(b'`'),
                            depth: ItemCount(1_u32),
                            quote: NestedQuote::None,
                        };
                    }
                    b'[' => {
                        bracket_depth = bracket_depth.saturating_add(1_usize);
                        scan = scan.saturating_add(1_usize);
                    }
                    b']' => {
                        bracket_depth = bracket_depth.saturating_sub(1_usize);
                        if bracket_depth == 0_usize {
                            return OptionalIdx::At(NodeIdx(schemas::to_byte_pos(scan).0));
                        }
                        scan = scan.saturating_add(1_usize);
                    }
                    b'\n' => return OptionalIdx::Absent,
                    _ => scan = scan.saturating_add(1_usize),
                },
            }
        }
        OptionalIdx::Absent
    }

    /// Deterministically classify `self.bytes[start..end]` as empty, wildcard, arithmetic, or key word.
    pub(super) fn classify_subscript_expr(
        &self,
        start: SourcePos,
        end: SourcePos,
    ) -> SubscriptKind {
        let mut lo = start.0;
        while lo < end.0 && matches!(self.bytes.0.get(lo), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            lo = lo.saturating_add(1_usize);
        }
        let mut hi = end.0;
        while hi > lo
            && matches!(
                self.bytes.0.get(hi.saturating_sub(1_usize)),
                Some(b' ' | b'\t' | b'\r' | b'\n')
            )
        {
            hi = hi.saturating_sub(1_usize);
        }
        if lo >= hi {
            return SubscriptKind::Empty;
        }
        if hi.saturating_sub(lo) == 1_usize && matches!(self.bytes.0.get(lo), Some(b'@' | b'*')) {
            return SubscriptKind::Wildcard;
        }
        SubscriptClassifier {
            bytes: self.bytes,
            scan: SourcePos(lo),
            hi: SourcePos(hi),
            last_was_atom: Flag::Lowered,
            saw_space: Flag::Lowered,
            mode: ClassifyMode::Normal,
        }
        .classify()
    }
}
