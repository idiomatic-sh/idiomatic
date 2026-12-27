//! Strictly iterative O(1)-stack Elixir quoted-literal, heredoc, and sigil lexer helpers.

use crate::constants::{TOK_FLAG_HEREDOC, TOK_FLAG_KEYWORD_SUFFIX, TOK_FLAG_SINGLE_QUOTE};
use crate::lexer::{ElixirLexState, ElixirLexer, syntax_err};
use crate::operators::lex_to_token;
use crate::syntax::ElixirFlag;
use crate::tokens::{ElixirLexKind, ElixirLexToken, ElixirTokenKind, ElixirTokenLookup};
use ryo_parser::{ParseError, SourceOffset, checked_offset};

/// Kind of quoted construct currently active on the lexer mode stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElixirQuotedKind {
    /// Double-quoted string `"..."` or `"""..."""`.
    String,
    /// Single-quoted charlist `'...'` or `'''...'''`.
    Charlist,
    /// Quoted atom `:"..."` or `:'...'`.
    QuotedAtom,
    /// Sigil `~x/.../` or `~X"""..."""`.
    Sigil,
}

/// Delimiter shape for an active quoted literal or sigil.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElixirQuotedDelim {
    /// Single-byte closing delimiter (`"`, `'`, `/`, `|`, `)`, `]`, `}`, `>`).
    Single(u8),
    /// Triple-quote heredoc closing delimiter (`"""` or `'''`).
    Heredoc(u8),
}

/// Active quoted-literal scanner state stored on the iterative lexer mode stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ElixirQuotedState {
    /// Construct kind (string, charlist, quoted atom, sigil).
    pub(crate) kind: ElixirQuotedKind,
    /// Closing delimiter specification.
    pub(crate) delim: ElixirQuotedDelim,
    /// Raised when `#{...}` interpolation and `\` escapes are interpreted.
    pub(crate) allow_interp: ElixirFlag,
    /// Full-source byte offset of the opening delimiter for unclosed-literal diagnostics.
    pub(crate) open_start: SourceOffset,
    /// Full-source exclusive end offset of the opening delimiter.
    pub(crate) open_end: SourceOffset,
    /// Raised when the scanner is currently at the start of a line (for heredoc closing).
    pub(crate) at_line_start: ElixirFlag,
}

/// Outcome of inspecting a sigil opening after `~`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElixirSigilOpenOutcome {
    /// Valid sigil tokens emitted and `ElixirLexState::Quoted` pushed.
    Entered,
    /// Not a sigil (caller should try `~~~` / `~>` / `~>>` operators).
    NotSigil,
}

/// Event returned by a single flat quoted-body scan pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ElixirQuotedHit {
    /// Reached closing single-byte delimiter at `self.pos`.
    SingleClose,
    /// Reached closing triple-quote heredoc delimiter at `self.pos`.
    HeredocClose,
    /// Reached an interpreted `\` escape sequence at `self.pos`.
    Escape,
    /// Reached an interpreted `#{` interpolation opener at `self.pos`.
    Interp,
    /// Reached EOF before closing delimiter.
    Eof,
}

/// Map a single-byte sigil opening delimiter to its matching closing byte.
const fn sigil_close_byte(open: u8) -> u8 {
    match open {
        b'(' => b')',
        b'[' => b']',
        b'{' => b'}',
        b'<' => b'>',
        b'/' | b'|' | b'"' | b'\'' => open,
        _ => 0_u8,
    }
}

/// Check whether `pos` in `bytes` starts a triple-quote heredoc (`"""` or `'''`) followed by `[ \t]*\r?\n`.
fn is_heredoc_open(bytes: &[u8], pos: usize, quote: u8) -> ElixirFlag {
    let is_triple = bytes.get(pos) == Some(&quote)
        && bytes.get(pos.saturating_add(1_usize)) == Some(&quote)
        && bytes.get(pos.saturating_add(2_usize)) == Some(&quote);
    if !is_triple {
        return ElixirFlag::No;
    }
    let mut scan = pos.saturating_add(3_usize);
    while let Some(&byte) = bytes.get(scan) {
        if byte == b' ' || byte == b'\t' {
            scan = scan.saturating_add(1_usize);
        } else if byte == b'\r' {
            if bytes.get(scan.saturating_add(1_usize)) == Some(&b'\n') {
                return ElixirFlag::Yes;
            }
            return ElixirFlag::No;
        } else if byte == b'\n' {
            return ElixirFlag::Yes;
        } else {
            return ElixirFlag::No;
        }
    }
    ElixirFlag::No
}

/// Check whether `pos` starts a keyword-colon suffix (`:` followed by whitespace, not `::`).
#[inline]
pub(crate) fn has_keyword_colon(bytes: &[u8], pos: usize) -> ElixirFlag {
    if bytes.get(pos) != Some(&b':') {
        return ElixirFlag::No;
    }
    match bytes.get(pos.saturating_add(1_usize)) {
        Some(b' ' | b'\t' | b'\r' | b'\n' | 0x0B_u8 | 0x0C_u8) => ElixirFlag::Yes,
        Some(_) | None => ElixirFlag::No,
    }
}

/// Advance past one UTF-8 character starting at `pos` inside validated UTF-8 `source`.
#[inline]
pub(crate) fn next_char_end(source: &str, pos: usize) -> usize {
    match source.get(pos..).and_then(|tail| tail.chars().next()) {
        Some(ch) => pos.saturating_add(ch.len_utf8()),
        None => pos,
    }
}

/// Kind of hexadecimal escape sequence being validated inside an ordinary literal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ElixirHexEscape {
    /// Byte escape `\xH`, `\xHH`, or `\x{H...}`.
    Byte,
    /// Unicode scalar escape `\uHHHH` or `\u{H...}`.
    Unicode,
}

/// Decode one ASCII hexadecimal digit byte to `0..=15`.
#[inline]
const fn decode_hex_digit(byte: u8) -> Result<u32, ()> {
    match byte {
        b'0' => Ok(0_u32),
        b'1' => Ok(1_u32),
        b'2' => Ok(2_u32),
        b'3' => Ok(3_u32),
        b'4' => Ok(4_u32),
        b'5' => Ok(5_u32),
        b'6' => Ok(6_u32),
        b'7' => Ok(7_u32),
        b'8' => Ok(8_u32),
        b'9' => Ok(9_u32),
        b'a' | b'A' => Ok(10_u32),
        b'b' | b'B' => Ok(11_u32),
        b'c' | b'C' => Ok(12_u32),
        b'd' | b'D' => Ok(13_u32),
        b'e' | b'E' => Ok(14_u32),
        b'f' | b'F' => Ok(15_u32),
        _ => Err(()),
    }
}

/// Scan an Elixir escape sequence inside an ordinary string, charlist, quoted atom, or char literal.
pub(crate) fn scan_literal_escape_end(
    source: &str,
    pos: usize,
) -> Result<usize, (usize, &'static str)> {
    let bytes = source.as_bytes();
    let after_slash = pos.saturating_add(1_usize);
    let Some(&esc) = bytes.get(after_slash) else {
        return Err((after_slash, "unterminated escape sequence"));
    };
    if esc == b'\r' && bytes.get(after_slash.saturating_add(1_usize)) == Some(&b'\n') {
        return Ok(after_slash.saturating_add(2_usize));
    }
    if esc == b'x' {
        return scan_hex_escape_end(
            bytes,
            after_slash.saturating_add(1_usize),
            ElixirHexEscape::Byte,
        );
    }
    if esc == b'u' {
        return scan_hex_escape_end(
            bytes,
            after_slash.saturating_add(1_usize),
            ElixirHexEscape::Unicode,
        );
    }
    Ok(next_char_end(source, after_slash))
}

/// Scan a raw backslash escape inside a sigil (`~r/.../`, `~s/.../`, etc.).
fn scan_sigil_escape_end(source: &str, pos: usize) -> Result<usize, (usize, &'static str)> {
    let bytes = source.as_bytes();
    let after_slash = pos.saturating_add(1_usize);
    let Some(&esc) = bytes.get(after_slash) else {
        return Err((after_slash, "unterminated escape sequence"));
    };
    if esc == b'\r' && bytes.get(after_slash.saturating_add(1_usize)) == Some(&b'\n') {
        return Ok(after_slash.saturating_add(2_usize));
    }
    Ok(next_char_end(source, after_slash))
}

/// Validate and scan `{H...}`, `\xH`/`\xHH`, or `\uHHHH` starting immediately after `\x`/`\u`.
fn scan_hex_escape_end(
    bytes: &[u8],
    mut scan: usize,
    kind: ElixirHexEscape,
) -> Result<usize, (usize, &'static str)> {
    let msg = match kind {
        ElixirHexEscape::Byte => "invalid hex escape sequence",
        ElixirHexEscape::Unicode => "invalid Unicode escape sequence",
    };
    if bytes.get(scan) == Some(&b'{') {
        scan = scan.saturating_add(1_usize);
        let mut digits = 0_usize;
        let mut value = 0_u32;
        while let Some(&byte) = bytes.get(scan) {
            if byte == b'}' {
                let end = scan.saturating_add(1_usize);
                if digits == 0_usize || digits > 6_usize || char::from_u32(value).is_none() {
                    return Err((end, msg));
                }
                return Ok(end);
            }
            let Ok(nibble) = decode_hex_digit(byte) else {
                return Err((scan, msg));
            };
            digits = digits.saturating_add(1_usize);
            if digits <= 6_usize {
                value = (value << 4_u32) | nibble;
            }
            scan = scan.saturating_add(1_usize);
        }
        return Err((scan, msg));
    }
    let (min_digits, max_digits) = match kind {
        ElixirHexEscape::Byte => (1_usize, 2_usize),
        ElixirHexEscape::Unicode => (4_usize, 4_usize),
    };
    let mut digits = 0_usize;
    let mut value = 0_u32;
    while digits < max_digits
        && let Some(&byte) = bytes.get(scan)
        && let Ok(nibble) = decode_hex_digit(byte)
    {
        value = (value << 4_u32) | nibble;
        digits = digits.saturating_add(1_usize);
        scan = scan.saturating_add(1_usize);
    }
    if digits < min_digits {
        return Err((scan, msg));
    }
    if kind == ElixirHexEscape::Unicode && char::from_u32(value).is_none() {
        return Err((scan, msg));
    }
    Ok(scan)
}

/// Internal quoted-literal, heredoc, and sigil scanners implemented on [`ElixirLexer`].
pub(crate) trait ElixirQuotedScan {
    /// Enter a string (`"` / `"""`) or charlist (`'` / `'''`) literal from normal mode.
    fn lex_quote_open(&mut self, quote: u8) -> Result<(), ParseError>;
    /// Enter a quoted atom (`:"..."` or `:'...'`) from normal mode.
    fn lex_quoted_atom_open(&mut self, quote: u8) -> Result<(), ParseError>;
    /// Attempt to lex a sigil starting at `~`; returns `NotSigil` if `~` begins an operator.
    fn try_lex_sigil(&mut self) -> Result<ElixirSigilOpenOutcome, ParseError>;
    /// Execute one strictly iterative step while inside `ElixirLexState::Quoted`.
    fn step_quoted(&mut self, state: ElixirQuotedState) -> Result<(), ParseError>;
}

/// Private helper operations for [`ElixirQuotedScan`].
trait ElixirQuotedHelper {
    /// Record the vocabulary token kind for a sigil/quoted delimiter slice.
    fn mark_delim_token(&mut self, start: usize, end: usize, flags: u8) -> Result<(), ParseError>;
    /// Scan forward in a single-delimiter literal until close, escape, interpolation, or EOF.
    fn scan_single_delim(&mut self, state: ElixirQuotedState, close_byte: u8) -> ElixirQuotedHit;
    /// Scan forward in a triple-quote heredoc in a single flat loop without nested loops.
    fn scan_heredoc(&mut self, state: &mut ElixirQuotedState, quote_byte: u8) -> ElixirQuotedHit;
    /// Emit closing tokens for a single-delimiter quoted literal or sigil.
    fn finish_single_delim_close(
        &mut self,
        state: ElixirQuotedState,
        chunk_start: usize,
        close_byte: u8,
    ) -> Result<(), ParseError>;
    /// Emit closing heredoc delimiter tokens at `self.pos`.
    fn finish_heredoc_close(
        &mut self,
        chunk_start: usize,
        quote_byte: u8,
    ) -> Result<(), ParseError>;
    /// Emit pending `QuotedContent` and one `EscapeSequence`, then re-push `ElixirLexState::Quoted`.
    fn emit_escape_and_resume(
        &mut self,
        state: ElixirQuotedState,
        chunk_start: usize,
    ) -> Result<(), ParseError>;
    /// Emit pending `QuotedContent` and one heredoc `EscapeSequence`, updating `at_line_start`.
    fn emit_heredoc_escape(
        &mut self,
        state: ElixirQuotedState,
        chunk_start: usize,
    ) -> Result<(), ParseError>;
    /// Emit pending `QuotedContent` and `#{` (`InterpStart`), pushing nested `Interpolation` mode.
    fn emit_interp_start(
        &mut self,
        state: ElixirQuotedState,
        chunk_start: usize,
    ) -> Result<(), ParseError>;
    /// Consume optional trailing alphanumeric sigil modifiers immediately after closing delimiter.
    fn lex_sigil_modifiers(&mut self) -> Result<(), ParseError>;
}

impl ElixirQuotedScan for ElixirLexer<'_, '_> {
    fn lex_quote_open(&mut self, quote: u8) -> Result<(), ParseError> {
        let start = self.pos;
        let is_heredoc = is_heredoc_open(self.bytes, start, quote);
        let delim_len = if is_heredoc == ElixirFlag::Yes {
            3_usize
        } else {
            1_usize
        };
        let end = start.saturating_add(delim_len);
        let mut flags = if is_heredoc == ElixirFlag::Yes {
            TOK_FLAG_HEREDOC
        } else {
            0_u8
        };
        if quote == b'\'' {
            flags |= TOK_FLAG_SINGLE_QUOTE;
        }
        let kind = if quote == b'"' {
            self.mark_token(ElixirTokenKind::DoubleQuote);
            ElixirLexKind::StringStart
        } else {
            self.mark_token(ElixirTokenKind::SingleQuote);
            ElixirLexKind::CharlistStart
        };
        self.push_token(start, end, kind, flags)?;
        self.pos = end;
        let open_start = checked_offset(start)?;
        let open_end = checked_offset(end)?;
        let quoted_kind = if quote == b'"' {
            ElixirQuotedKind::String
        } else {
            ElixirQuotedKind::Charlist
        };
        let delim = if is_heredoc == ElixirFlag::Yes {
            ElixirQuotedDelim::Heredoc(quote)
        } else {
            ElixirQuotedDelim::Single(quote)
        };
        self.out
            .modes
            .push(ElixirLexState::Quoted(ElixirQuotedState {
                kind: quoted_kind,
                delim,
                allow_interp: ElixirFlag::Yes,
                open_start,
                open_end,
                at_line_start: ElixirFlag::No,
            }));
        Ok(())
    }

    fn lex_quoted_atom_open(&mut self, quote: u8) -> Result<(), ParseError> {
        let colon_start = self.pos;
        let quote_start = colon_start.saturating_add(1_usize);
        let quote_end = quote_start.saturating_add(1_usize);
        self.mark_token(ElixirTokenKind::Colon);
        self.push_token(
            colon_start,
            quote_start,
            ElixirLexKind::QuotedAtomColon,
            0_u8,
        )?;
        let flags = if quote == b'\'' {
            TOK_FLAG_SINGLE_QUOTE
        } else {
            0_u8
        };
        let start_kind = if quote == b'"' {
            self.mark_token(ElixirTokenKind::DoubleQuote);
            ElixirLexKind::StringStart
        } else {
            self.mark_token(ElixirTokenKind::SingleQuote);
            ElixirLexKind::CharlistStart
        };
        self.push_token(quote_start, quote_end, start_kind, flags)?;
        self.pos = quote_end;
        let open_start = checked_offset(colon_start)?;
        let open_end = checked_offset(quote_end)?;
        self.out
            .modes
            .push(ElixirLexState::Quoted(ElixirQuotedState {
                kind: ElixirQuotedKind::QuotedAtom,
                delim: ElixirQuotedDelim::Single(quote),
                allow_interp: ElixirFlag::Yes,
                open_start,
                open_end,
                at_line_start: ElixirFlag::No,
            }));
        Ok(())
    }

    fn try_lex_sigil(&mut self) -> Result<ElixirSigilOpenOutcome, ParseError> {
        let tilde_start = self.pos;
        let name_start = tilde_start.saturating_add(1_usize);
        let Some(&first) = self.bytes.get(name_start) else {
            return Ok(ElixirSigilOpenOutcome::NotSigil);
        };
        if !first.is_ascii_alphabetic() {
            return Ok(ElixirSigilOpenOutcome::NotSigil);
        }
        let allow_interp = if first.is_ascii_lowercase() {
            ElixirFlag::Yes
        } else {
            ElixirFlag::No
        };
        let mut name_end = name_start.saturating_add(1_usize);
        if allow_interp == ElixirFlag::No {
            while let Some(&byte) = self.bytes.get(name_end) {
                if byte.is_ascii_uppercase() || byte.is_ascii_digit() {
                    name_end = name_end.saturating_add(1_usize);
                } else {
                    break;
                }
            }
        }
        let Some(&open_byte) = self.bytes.get(name_end) else {
            return Err(syntax_err(tilde_start, name_end, "unterminated sigil"));
        };
        let close_byte = sigil_close_byte(open_byte);
        if close_byte == 0_u8 {
            return Err(syntax_err(tilde_start, name_end, "invalid sigil delimiter"));
        }
        let is_heredoc = if open_byte == b'"' || open_byte == b'\'' {
            is_heredoc_open(self.bytes, name_end, open_byte)
        } else {
            ElixirFlag::No
        };
        let delim_len = if is_heredoc == ElixirFlag::Yes {
            3_usize
        } else {
            1_usize
        };
        let open_end = name_end.saturating_add(delim_len);
        let mut open_flags = if is_heredoc == ElixirFlag::Yes {
            TOK_FLAG_HEREDOC
        } else {
            0_u8
        };
        if open_byte == b'\'' {
            open_flags |= TOK_FLAG_SINGLE_QUOTE;
        }
        self.mark_token(ElixirTokenKind::Tilde);
        self.mark_token(ElixirTokenKind::SigilNameLex);
        self.push_token(tilde_start, name_start, ElixirLexKind::SigilTilde, 0_u8)?;
        self.push_token(name_start, name_end, ElixirLexKind::SigilName, 0_u8)?;
        self.push_token(name_end, open_end, ElixirLexKind::SigilOpen, open_flags)?;
        self.mark_delim_token(name_end, open_end, open_flags)?;
        self.pos = open_end;
        let open_start_off = checked_offset(tilde_start)?;
        let open_end_off = checked_offset(open_end)?;
        let delim = if is_heredoc == ElixirFlag::Yes {
            ElixirQuotedDelim::Heredoc(open_byte)
        } else {
            ElixirQuotedDelim::Single(close_byte)
        };
        self.out
            .modes
            .push(ElixirLexState::Quoted(ElixirQuotedState {
                kind: ElixirQuotedKind::Sigil,
                delim,
                allow_interp,
                open_start: open_start_off,
                open_end: open_end_off,
                at_line_start: ElixirFlag::No,
            }));
        Ok(ElixirSigilOpenOutcome::Entered)
    }

    fn step_quoted(&mut self, mut state: ElixirQuotedState) -> Result<(), ParseError> {
        let chunk_start = self.pos;
        let hit = match state.delim {
            ElixirQuotedDelim::Single(close_byte) => self.scan_single_delim(state, close_byte),
            ElixirQuotedDelim::Heredoc(quote_byte) => self.scan_heredoc(&mut state, quote_byte),
        };
        match hit {
            ElixirQuotedHit::SingleClose => {
                let ElixirQuotedDelim::Single(close_byte) = state.delim else {
                    return Err(ParseError::EmptyTree);
                };
                self.finish_single_delim_close(state, chunk_start, close_byte)?;
                if state.kind == ElixirQuotedKind::Sigil {
                    self.lex_sigil_modifiers()?;
                }
                Ok(())
            }
            ElixirQuotedHit::HeredocClose => {
                let ElixirQuotedDelim::Heredoc(quote_byte) = state.delim else {
                    return Err(ParseError::EmptyTree);
                };
                self.finish_heredoc_close(chunk_start, quote_byte)?;
                if state.kind == ElixirQuotedKind::Sigil {
                    self.lex_sigil_modifiers()?;
                }
                Ok(())
            }
            ElixirQuotedHit::Escape => match state.delim {
                ElixirQuotedDelim::Single(_) => self.emit_escape_and_resume(state, chunk_start),
                ElixirQuotedDelim::Heredoc(_) => self.emit_heredoc_escape(state, chunk_start),
            },
            ElixirQuotedHit::Interp => self.emit_interp_start(state, chunk_start),
            ElixirQuotedHit::Eof => {
                let message = match state.delim {
                    ElixirQuotedDelim::Single(_) => "unterminated quoted literal",
                    ElixirQuotedDelim::Heredoc(_) => "unterminated heredoc literal",
                };
                Err(ParseError::Syntax {
                    start: u32::from(state.open_start),
                    end: u32::from(state.open_end),
                    message,
                })
            }
        }
    }
}

impl ElixirQuotedHelper for ElixirLexer<'_, '_> {
    fn mark_delim_token(&mut self, start: usize, end: usize, flags: u8) -> Result<(), ParseError> {
        let sample = ElixirLexToken {
            start: checked_offset(start)?,
            end: checked_offset(end)?,
            kind: ElixirLexKind::SigilOpen,
            flags,
        };
        if let ElixirTokenLookup::Present(tok) = lex_to_token(sample, self.source) {
            self.mark_token(tok);
        }
        Ok(())
    }

    /// Scan forward in a single-delimiter literal until close, escape, interpolation, or EOF.
    fn scan_single_delim(&mut self, state: ElixirQuotedState, close_byte: u8) -> ElixirQuotedHit {
        while let Some(&byte) = self.bytes.get(self.pos) {
            if byte == close_byte {
                return ElixirQuotedHit::SingleClose;
            }
            if byte == b'\\' {
                if state.allow_interp == ElixirFlag::Yes {
                    return ElixirQuotedHit::Escape;
                }
                let next_pos = self.pos.saturating_add(1_usize);
                if let Some(&next_byte) = self.bytes.get(next_pos)
                    && (next_byte == b'\\' || next_byte == close_byte)
                {
                    self.pos = next_pos.saturating_add(1_usize);
                    continue;
                }
                self.pos = next_pos;
                continue;
            }
            if state.allow_interp == ElixirFlag::Yes
                && byte == b'#'
                && self.bytes.get(self.pos.saturating_add(1_usize)) == Some(&b'{')
            {
                return ElixirQuotedHit::Interp;
            }
            self.pos = self.pos.saturating_add(1_usize);
        }
        ElixirQuotedHit::Eof
    }

    /// Scan forward in a triple-quote heredoc in a single flat loop without nested loops.
    fn scan_heredoc(&mut self, state: &mut ElixirQuotedState, quote_byte: u8) -> ElixirQuotedHit {
        while let Some(&byte) = self.bytes.get(self.pos) {
            if state.at_line_start == ElixirFlag::Yes {
                if byte == b' ' || byte == b'\t' {
                    self.pos = self.pos.saturating_add(1_usize);
                    continue;
                }
                if byte == quote_byte
                    && self.bytes.get(self.pos.saturating_add(1_usize)) == Some(&quote_byte)
                    && self.bytes.get(self.pos.saturating_add(2_usize)) == Some(&quote_byte)
                {
                    return ElixirQuotedHit::HeredocClose;
                }
                state.at_line_start = ElixirFlag::No;
            }
            if byte == b'\n' {
                self.pos = self.pos.saturating_add(1_usize);
                state.at_line_start = ElixirFlag::Yes;
                continue;
            }
            if state.allow_interp == ElixirFlag::Yes && byte == b'\\' {
                return ElixirQuotedHit::Escape;
            }
            if state.allow_interp == ElixirFlag::Yes
                && byte == b'#'
                && self.bytes.get(self.pos.saturating_add(1_usize)) == Some(&b'{')
            {
                state.at_line_start = ElixirFlag::No;
                return ElixirQuotedHit::Interp;
            }
            self.pos = self.pos.saturating_add(1_usize);
        }
        ElixirQuotedHit::Eof
    }

    /// Emit closing tokens for a single-delimiter quoted literal or sigil.
    fn finish_single_delim_close(
        &mut self,
        state: ElixirQuotedState,
        chunk_start: usize,
        close_byte: u8,
    ) -> Result<(), ParseError> {
        if self.pos > chunk_start {
            self.mark_token(ElixirTokenKind::QuotedContentLex);
            self.push_token(chunk_start, self.pos, ElixirLexKind::QuotedContent, 0_u8)?;
        }
        let close_start = self.pos;
        let close_end = close_start.saturating_add(1_usize);
        let mut flags = if close_byte == b'\'' {
            TOK_FLAG_SINGLE_QUOTE
        } else {
            0_u8
        };
        let is_kw = matches!(
            state.kind,
            ElixirQuotedKind::String | ElixirQuotedKind::Charlist
        ) && has_keyword_colon(self.bytes, close_end) == ElixirFlag::Yes;
        if is_kw {
            flags |= TOK_FLAG_KEYWORD_SUFFIX;
        }
        self.push_token(close_start, close_end, ElixirLexKind::QuotedEnd, flags)?;
        self.mark_delim_token(close_start, close_end, flags)?;
        self.pos = if is_kw {
            close_end.saturating_add(1_usize)
        } else {
            close_end
        };
        Ok(())
    }

    /// Emit closing heredoc delimiter tokens at `self.pos`.
    fn finish_heredoc_close(
        &mut self,
        chunk_start: usize,
        quote_byte: u8,
    ) -> Result<(), ParseError> {
        let ws_end = self.pos;
        if ws_end > chunk_start {
            self.mark_token(ElixirTokenKind::QuotedContentLex);
            self.push_token(chunk_start, ws_end, ElixirLexKind::QuotedContent, 0_u8)?;
        }
        let close_end = ws_end.saturating_add(3_usize);
        let mut flags = TOK_FLAG_HEREDOC;
        if quote_byte == b'\'' {
            flags |= TOK_FLAG_SINGLE_QUOTE;
        }
        self.push_token(ws_end, close_end, ElixirLexKind::QuotedEnd, flags)?;
        self.mark_delim_token(ws_end, close_end, flags)?;
        self.pos = close_end;
        Ok(())
    }

    /// Emit pending `QuotedContent` and one `EscapeSequence`, then re-push `ElixirLexState::Quoted`.
    fn emit_escape_and_resume(
        &mut self,
        state: ElixirQuotedState,
        chunk_start: usize,
    ) -> Result<(), ParseError> {
        if self.pos > chunk_start {
            self.mark_token(ElixirTokenKind::QuotedContentLex);
            self.push_token(chunk_start, self.pos, ElixirLexKind::QuotedContent, 0_u8)?;
        }
        let esc_start = self.pos;
        let scan_res = if state.kind == ElixirQuotedKind::Sigil {
            scan_sigil_escape_end(self.source, esc_start)
        } else {
            scan_literal_escape_end(self.source, esc_start)
        };
        let esc_end = match scan_res {
            Ok(end) => end,
            Err((err_end, message)) => return Err(syntax_err(esc_start, err_end, message)),
        };
        self.mark_token(ElixirTokenKind::EscapeSequenceLex);
        self.push_token(esc_start, esc_end, ElixirLexKind::EscapeSequence, 0_u8)?;
        self.pos = esc_end;
        self.out.modes.push(ElixirLexState::Quoted(state));
        Ok(())
    }

    /// Emit pending `QuotedContent` and one heredoc `EscapeSequence`, updating `at_line_start`.
    fn emit_heredoc_escape(
        &mut self,
        mut state: ElixirQuotedState,
        chunk_start: usize,
    ) -> Result<(), ParseError> {
        if self.pos > chunk_start {
            self.mark_token(ElixirTokenKind::QuotedContentLex);
            self.push_token(chunk_start, self.pos, ElixirLexKind::QuotedContent, 0_u8)?;
        }
        let esc_start = self.pos;
        let scan_res = if state.kind == ElixirQuotedKind::Sigil {
            scan_sigil_escape_end(self.source, esc_start)
        } else {
            scan_literal_escape_end(self.source, esc_start)
        };
        let esc_end = match scan_res {
            Ok(end) => end,
            Err((err_end, message)) => return Err(syntax_err(esc_start, err_end, message)),
        };
        self.mark_token(ElixirTokenKind::EscapeSequenceLex);
        self.push_token(esc_start, esc_end, ElixirLexKind::EscapeSequence, 0_u8)?;
        if self.bytes.get(esc_end.saturating_sub(1_usize)) == Some(&b'\n') {
            state.at_line_start = ElixirFlag::Yes;
        }
        self.pos = esc_end;
        self.out.modes.push(ElixirLexState::Quoted(state));
        Ok(())
    }

    /// Emit pending `QuotedContent` and `#{` (`InterpStart`), pushing nested `Interpolation` mode.
    fn emit_interp_start(
        &mut self,
        state: ElixirQuotedState,
        chunk_start: usize,
    ) -> Result<(), ParseError> {
        if self.pos > chunk_start {
            self.mark_token(ElixirTokenKind::QuotedContentLex);
            self.push_token(chunk_start, self.pos, ElixirLexKind::QuotedContent, 0_u8)?;
        }
        let interp_start = self.pos;
        let interp_end = interp_start.saturating_add(2_usize);
        self.mark_token(ElixirTokenKind::InterpStart);
        self.push_token(interp_start, interp_end, ElixirLexKind::InterpStart, 0_u8)?;
        self.pos = interp_end;
        self.out.modes.push(ElixirLexState::Quoted(state));
        self.out
            .modes
            .push(ElixirLexState::Interpolation { brace_depth: 0_u32 });
        Ok(())
    }

    /// Consume optional trailing alphanumeric sigil modifiers immediately after closing delimiter.
    fn lex_sigil_modifiers(&mut self) -> Result<(), ParseError> {
        let mod_start = self.pos;
        while let Some(&byte) = self.bytes.get(self.pos) {
            if byte.is_ascii_alphanumeric() {
                self.pos = self.pos.saturating_add(1_usize);
            } else {
                break;
            }
        }
        if self.pos > mod_start {
            self.mark_token(ElixirTokenKind::SigilModifiersLex);
            self.push_token(mod_start, self.pos, ElixirLexKind::SigilModifiers, 0_u8)?;
        }
        Ok(())
    }
}
