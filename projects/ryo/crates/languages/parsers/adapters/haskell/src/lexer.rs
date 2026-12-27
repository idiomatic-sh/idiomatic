//! Strictly iterative O(1)-stack Haskell 2010 + GHC lexer.

use crate::arena::checked_u32;
use crate::constants::{HASKELL_BOM, TOK_LINE_START};
use crate::fields::{HaskellCommentKind, HaskellCommentSpan, HaskellParseSummary};
use crate::lex_tokens::{HaskellLexKind, HaskellLexToken};
use crate::lexer_lit::{HsTickScan, is_newline_byte, scan_number, scan_string, scan_tick_or_char};
use crate::lexer_quote::{HsBracketQuoteScan, HsExtState, try_scan_bracket_quote};
use crate::lexer_scan::HsLexCursor;
use crate::parser::HaskellParserStorage;
use crate::syntax::{HaskellFlag, HaskellWhitespacePresence};
use crate::tokens::{HaskellTokenKind, HaskellTokenMask};
use ryo_parser::{ParseError, ParserSource, SourceOffset};

/// Check whether an ASCII byte is a Haskell symbolic operator character (Haskell 2010 §2.2).
#[inline]
pub(crate) const fn is_ascii_symbol(byte: u8) -> HaskellFlag {
    if matches!(
        byte,
        b'!' | b'#'
            | b'$'
            | b'%'
            | b'&'
            | b'*'
            | b'+'
            | b'.'
            | b'/'
            | b'<'
            | b'='
            | b'>'
            | b'?'
            | b'@'
            | b'\\'
            | b'^'
            | b'|'
            | b'-'
            | b'~'
            | b':'
    ) {
        HaskellFlag::Yes
    } else {
        HaskellFlag::No
    }
}

/// Check whether a Unicode scalar is a Haskell symbolic operator character.
#[inline]
pub(crate) fn is_unicode_symbol(ch: char) -> HaskellFlag {
    if ch.is_ascii() {
        let mut buf = [0_u8; 4];
        let encoded = ch.encode_utf8(&mut buf);
        return match encoded.as_bytes().first() {
            Some(&byte) => is_ascii_symbol(byte),
            None => HaskellFlag::No,
        };
    }
    if matches!(
        ch,
        '∀' | '→'
            | '←'
            | '⇒'
            | '∷'
            | '★'
            | '∘'
            | 'λ'
            | '×'
            | '÷'
            | '≤'
            | '≥'
            | '≠'
            | '≡'
            | '∈'
            | '∉'
            | '∧'
            | '∨'
            | '¬'
            | '⊕'
            | '⊗'
            | '⊥'
            | '⊤'
            | '⊢'
            | '⊨'
            | '⟨'
            | '⟩'
            | '≪'
            | '≫'
            | '•'
            | '·'
    ) || (!ch.is_alphanumeric()
        && !ch.is_whitespace()
        && !ch.is_control()
        && !matches!(
            ch,
            '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';' | '`' | '\'' | '"' | '_'
        ))
    {
        HaskellFlag::Yes
    } else {
        HaskellFlag::No
    }
}

/// Check whether an ASCII byte can continue a Haskell identifier (`[A-Za-z0-9_']`).
#[inline]
pub(crate) const fn is_ascii_ident_cont(byte: u8) -> HaskellFlag {
    if byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'\'' {
        HaskellFlag::Yes
    } else {
        HaskellFlag::No
    }
}

/// Map a lowercase identifier spelling to a reserved Haskell keyword or `HaskellLexKind::VarId`.
pub(crate) fn classify_keyword(text: &str) -> HaskellLexKind {
    match text {
        "case" => HaskellLexKind::KwCase,
        "class" => HaskellLexKind::KwClass,
        "data" => HaskellLexKind::KwData,
        "default" => HaskellLexKind::KwDefault,
        "deriving" => HaskellLexKind::KwDeriving,
        "do" => HaskellLexKind::KwDo,
        "else" => HaskellLexKind::KwElse,
        "foreign" => HaskellLexKind::KwForeign,
        "if" => HaskellLexKind::KwIf,
        "import" => HaskellLexKind::KwImport,
        "in" => HaskellLexKind::KwIn,
        "infix" => HaskellLexKind::KwInfix,
        "infixl" => HaskellLexKind::KwInfixl,
        "infixr" => HaskellLexKind::KwInfixr,
        "instance" => HaskellLexKind::KwInstance,
        "let" => HaskellLexKind::KwLet,
        "mdo" => HaskellLexKind::KwMdo,
        "module" => HaskellLexKind::KwModule,
        "newtype" => HaskellLexKind::KwNewtype,
        "of" => HaskellLexKind::KwOf,
        "then" => HaskellLexKind::KwThen,
        "type" => HaskellLexKind::KwType,
        "where" => HaskellLexKind::KwWhere,
        "_" => HaskellLexKind::Underscore,
        _ => HaskellLexKind::VarId,
    }
}

/// Map a symbolic operator spelling to a reserved operator `HaskellLexKind`, `ConSym`, or `VarSym`.
pub(crate) fn classify_symbol(text: &str) -> HaskellLexKind {
    match text {
        "=" => HaskellLexKind::Equals,
        "->" | "→" => HaskellLexKind::Arrow,
        "<-" | "←" => HaskellLexKind::LeftArrow,
        "=>" | "⇒" => HaskellLexKind::FatArrow,
        "::" | "∷" => HaskellLexKind::DoubleColon,
        "|" => HaskellLexKind::Pipe,
        "\\" | "λ" => HaskellLexKind::Backslash,
        "@" => HaskellLexKind::At,
        "~" => HaskellLexKind::Tilde,
        "!" => HaskellLexKind::Bang,
        "." => HaskellLexKind::Dot,
        ".." => HaskellLexKind::DotDot,
        "-" => HaskellLexKind::Minus,
        "$" | "$$" => HaskellLexKind::Dollar,
        "∀" => HaskellLexKind::KwForallUnicode,
        "★" => HaskellLexKind::StarUnicode,
        _ => {
            if text.starts_with(':') {
                HaskellLexKind::ConSym
            } else {
                HaskellLexKind::VarSym
            }
        }
    }
}

/// Strictly iterative O(1)-stack Haskell 2010 + GHC lexer filling `storage.tokens`, `storage.comment_spans`,
/// and `storage.matching_delim`.
///
/// # Errors
/// Returns [`ParseError::Syntax`] on unterminated strings, block comments, or quotes,
/// or [`ParseError::SourceTooLarge`] / [`ParseError::NodeIndexOverflow`] if bounds exceed `u32`.
pub fn lex_haskell(
    source: ParserSource<'_>,
    storage: &mut HaskellParserStorage,
) -> Result<HaskellParseSummary, ParseError> {
    let text = source.as_ref();
    storage.tokens.clear();
    storage.comment_spans.clear();

    let mut bom_len = SourceOffset::ZERO;
    let mut cur = HsLexCursor {
        source: text,
        bytes: text.as_bytes(),
        pos: 0_usize,
        col: 1_u32,
        at_line_start: HaskellFlag::Yes,
        had_gap: HaskellFlag::Yes,
        unboxed_depth: 0_u32,
        quasiquotes_ext: HsExtState::Auto,
        th_quotes_ext: HsExtState::Auto,
        tokens_mask: HaskellTokenMask::EMPTY,
        whitespace: HaskellWhitespacePresence::Absent,
        storage,
    };

    if cur.bytes.starts_with(&HASKELL_BOM) {
        cur.pos = 3_usize;
        bom_len = SourceOffset::from(3_u32);
        cur.whitespace = HaskellWhitespacePresence::Present;
    }
    if cur.bytes.get(cur.pos..cur.pos.saturating_add(2_usize)) == Some(b"#!") {
        let start = cur.pos;
        while cur
            .bytes
            .get(cur.pos)
            .is_some_and(|&byte| is_newline_byte(byte) == HaskellFlag::No)
        {
            cur.pos = cur.pos.saturating_add(1_usize);
        }
        cur.storage.comment_spans.push(HaskellCommentSpan {
            start: SourceOffset::from(checked_u32(start)?),
            end: SourceOffset::from(checked_u32(cur.pos)?),
            kind: HaskellCommentKind::Cpp,
        });
        cur.tokens_mask.insert(HaskellTokenKind::Cpp);
        cur.had_gap = HaskellFlag::Yes;
    }

    while let Some(&byte) = cur.bytes.get(cur.pos) {
        cur.step_lex_byte(byte)?;
    }

    let eof_pos = SourceOffset::from(checked_u32(cur.bytes.len())?);
    cur.storage.tokens.push(HaskellLexToken {
        start: eof_pos,
        end: eof_pos,
        col: 0_u32,
        kind: HaskellLexKind::Eof,
        flags: TOK_LINE_START,
    });
    let summary = HaskellParseSummary {
        tokens: cur.tokens_mask,
        whitespace: cur.whitespace,
        bom_len,
    };
    cur.storage.compute_matching_delims()?;
    Ok(summary)
}

/// Crate-private iterative step methods for `HsLexStep`.
trait HsLexStep {
    /// Dispatch one byte at `self.pos` to the appropriate lexical scanner.
    fn step_lex_byte(&mut self, byte: u8) -> Result<(), ParseError>;
    /// Dispatch punctuation, delimiters, implicit params, labels, quotes, and symbols.
    fn step_lex_punct_or_sym(&mut self, byte: u8) -> Result<(), ParseError>;
    /// Scan `?foo` implicit variable or `#foo` overloaded label.
    fn scan_prefixed_ident(&mut self, kind: HaskellLexKind) -> Result<(), ParseError>;
}

impl HsLexStep for HsLexCursor<'_> {
    fn step_lex_byte(&mut self, byte: u8) -> Result<(), ParseError> {
        if matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b_u8 | 0x0c_u8) {
            self.skip_ascii_whitespace();
            return Ok(());
        }
        if byte.is_ascii_lowercase() || byte == b'_' {
            return self.scan_ascii_var_ident();
        }
        if byte.is_ascii_uppercase() {
            return self.scan_ascii_con_ident();
        }
        if byte == b'-' && self.try_scan_line_comment()? == HaskellFlag::Yes {
            return Ok(());
        }
        if byte == b'{' && self.bytes.get(self.pos.saturating_add(1_usize)) == Some(&b'-') {
            return self.scan_block_comment_or_pragma();
        }
        if byte == b'#'
            && self.col == 1_u32
            && is_cpp_line(self.source, self.pos) == HaskellFlag::Yes
        {
            return self.scan_cpp_line();
        }
        if byte.is_ascii_digit() {
            let start = self.pos;
            let start_col = self.col;
            let flags = self.current_flags();
            let scan = scan_number(self.bytes, start, start_col)?;
            self.push_token(start, scan.end, start_col, scan.kind, flags | scan.flags)?;
            self.pos = scan.end;
            self.col = scan.col;
            return Ok(());
        }
        if byte == b'"' {
            let start = self.pos;
            let start_col = self.col;
            let flags = self.current_flags();
            let scan = scan_string(self.source, start, start_col)?;
            self.push_token(
                start,
                scan.end,
                start_col,
                HaskellLexKind::StringLit,
                flags | scan.flags,
            )?;
            self.pos = scan.end;
            self.col = scan.col;
            return Ok(());
        }
        if byte == b'\'' {
            let start = self.pos;
            let start_col = self.col;
            let flags = self.current_flags();
            match scan_tick_or_char(self.source, start, start_col) {
                HsTickScan::Char(scan) => {
                    self.push_token(
                        start,
                        scan.end,
                        start_col,
                        HaskellLexKind::CharLit,
                        flags | scan.flags,
                    )?;
                    self.pos = scan.end;
                    self.col = scan.col;
                }
                HsTickScan::DoubleTick { end, col } => {
                    self.push_token(start, end, start_col, HaskellLexKind::DoubleTick, flags)?;
                    self.pos = end;
                    self.col = col;
                }
                HsTickScan::SingleTick { end, col } => {
                    self.push_token(start, end, start_col, HaskellLexKind::Tick, flags)?;
                    self.pos = end;
                    self.col = col;
                }
            }
            return Ok(());
        }
        self.step_lex_punct_or_sym(byte)
    }

    fn step_lex_punct_or_sym(&mut self, byte: u8) -> Result<(), ParseError> {
        let start = self.pos;
        let start_col = self.col;
        let flags = self.current_flags();

        if byte == b'?'
            && self
                .bytes
                .get(start.saturating_add(1_usize))
                .is_some_and(|nb| nb.is_ascii_lowercase() || *nb == b'_')
        {
            return self.scan_prefixed_ident(HaskellLexKind::ImplicitVar);
        }

        if byte == b'#'
            && (self.had_gap == HaskellFlag::Yes
                || self.storage.tokens.last().is_some_and(|prev| {
                    matches!(
                        prev.kind,
                        HaskellLexKind::LParen
                            | HaskellLexKind::LBracket
                            | HaskellLexKind::LBrace
                            | HaskellLexKind::Comma
                            | HaskellLexKind::Semicolon
                    )
                }))
            && self
                .bytes
                .get(start.saturating_add(1_usize))
                .is_some_and(|nb| nb.is_ascii_lowercase() || *nb == b'_')
        {
            return self.scan_prefixed_ident(HaskellLexKind::Label);
        }

        if byte == b'#'
            && self.unboxed_depth > 0_u32
            && self.bytes.get(start.saturating_add(1_usize)) == Some(&b')')
        {
            self.unboxed_depth = self.unboxed_depth.saturating_sub(1_u32);
            self.pos = start.saturating_add(2_usize);
            self.push_token(start, self.pos, start_col, HaskellLexKind::RUnboxed, flags)?;
            self.col = start_col.saturating_add(2_u32);
            return Ok(());
        }

        if byte == b'('
            && self.bytes.get(start.saturating_add(1_usize)) == Some(&b'#')
            && self
                .bytes
                .get(start.saturating_add(2_usize))
                .is_none_or(|&next| {
                    next != b')'
                        && (is_ascii_symbol(next) == HaskellFlag::No
                            || (next == b'#'
                                && self.bytes.get(start.saturating_add(3_usize)) == Some(&b')')))
                })
        {
            self.unboxed_depth = self.unboxed_depth.saturating_add(1_u32);
            self.pos = start.saturating_add(2_usize);
            self.push_token(start, self.pos, start_col, HaskellLexKind::LUnboxed, flags)?;
            self.col = start_col.saturating_add(2_u32);
            return Ok(());
        }

        if byte == b'[' {
            match try_scan_bracket_quote(
                self.source,
                start,
                start_col,
                self.quasiquotes_ext,
                self.th_quotes_ext,
            )? {
                HsBracketQuoteScan::Quote(scan) => {
                    self.push_token(start, scan.end, start_col, scan.kind, flags | scan.flags)?;
                    self.pos = scan.end;
                    self.col = scan.col;
                }
                HsBracketQuoteScan::PlainBracket => {
                    self.pos = start.saturating_add(1_usize);
                    self.push_token(start, self.pos, start_col, HaskellLexKind::LBracket, flags)?;
                    self.col = start_col.saturating_add(1_u32);
                }
            }
            return Ok(());
        }

        let single_punct = match byte {
            b'(' => HaskellLexKind::LParen,
            b')' => HaskellLexKind::RParen,
            b']' => HaskellLexKind::RBracket,
            b'{' => HaskellLexKind::LBrace,
            b'}' => HaskellLexKind::RBrace,
            b',' => HaskellLexKind::Comma,
            b';' => HaskellLexKind::Semicolon,
            b'`' => HaskellLexKind::Backtick,
            _ => HaskellLexKind::Eof,
        };
        if single_punct != HaskellLexKind::Eof {
            self.pos = start.saturating_add(1_usize);
            self.push_token(start, self.pos, start_col, single_punct, flags)?;
            self.col = start_col.saturating_add(1_u32);
            return Ok(());
        }

        if is_ascii_symbol(byte) == HaskellFlag::Yes {
            return self.scan_ascii_symbol(byte);
        }

        self.scan_unicode_token()
    }

    fn scan_prefixed_ident(&mut self, kind: HaskellLexKind) -> Result<(), ParseError> {
        let start = self.pos;
        let start_col = self.col;
        let flags = self.current_flags();
        self.pos = start.saturating_add(2_usize);
        while let Some(&nb) = self.bytes.get(self.pos) {
            if is_ascii_ident_cont(nb) == HaskellFlag::Yes {
                self.pos = self.pos.saturating_add(1_usize);
            } else {
                break;
            }
        }
        let width = checked_u32(self.pos.saturating_sub(start))?;
        self.push_token(start, self.pos, start_col, kind, flags)?;
        self.col = start_col.saturating_add(width);
        Ok(())
    }
}

/// Detect whether `#` at column 1 starts a C preprocessor directive.
fn is_cpp_line(source: &str, hash_pos: usize) -> HaskellFlag {
    let Some(after_hash) = source.get(hash_pos.saturating_add(1_usize)..) else {
        return HaskellFlag::No;
    };
    let rest = after_hash.trim_start_matches([' ', '\t']);
    let word_end = rest
        .bytes()
        .position(|byte| !byte.is_ascii_alphanumeric() && byte != b'_')
        .unwrap_or(rest.len());
    let Some(word) = rest.get(..word_end) else {
        return HaskellFlag::No;
    };
    if matches!(
        word,
        "if" | "ifdef"
            | "ifndef"
            | "else"
            | "elif"
            | "endif"
            | "define"
            | "undef"
            | "include"
            | "line"
            | "error"
            | "warning"
            | "pragma"
    ) || word
        .bytes()
        .next()
        .is_some_and(|byte| byte.is_ascii_digit())
    {
        HaskellFlag::Yes
    } else {
        HaskellFlag::No
    }
}
