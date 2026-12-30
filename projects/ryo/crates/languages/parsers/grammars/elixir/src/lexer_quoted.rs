//! Strictly iterative O(1)-stack Elixir quoted-literal, heredoc, and sigil lexer helpers.

use crate::constants::{
    ELIXIR_ERR_ESCAPE_EOF, ELIXIR_ERR_HEREDOC_LIT, ELIXIR_ERR_HEX_ESCAPE, ELIXIR_ERR_QUOTED_LIT,
    ELIXIR_ERR_SIGIL_DELIM, ELIXIR_ERR_SIGIL_EOF, ELIXIR_ERR_UNICODE_ESCAPE, TOK_FLAG_HEREDOC,
    TOK_FLAG_KEYWORD_SUFFIX, TOK_FLAG_SINGLE_QUOTE,
};
use crate::lexer_state::{
    self, ElixirLexState, ElixirLexer, ElixirQuotedDelim, ElixirQuotedKind, ElixirQuotedState,
    ElixirSigilOpenOutcome,
};
use crate::operators;
use crate::schema::{
    BraceDepth, ElixirLexFlags, EscapeScanErr, ExAsciiByte, ExBytePos, ExSourceBytes,
    ExSourceSlice, ExSyntaxMsg, HexDigit,
};
use crate::syntax::ElixirFlag;
use crate::tokens::{ElixirLexKind, ElixirLexToken, ElixirTokenKind, ElixirTokenLookup};
use ryo_parser::{ParseError, ParserSource};

/// Event returned by a single flat quoted-body scan pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ElixirQuotedHit {
    /// Reached closing single-byte delimiter at `lexer.pos`.
    SingleClose,
    /// Reached closing triple-quote heredoc delimiter at `lexer.pos`.
    HeredocClose,
    /// Reached an interpreted `\` escape sequence at `lexer.pos`.
    Escape,
    /// Reached an interpreted `#{` interpolation opener at `lexer.pos`.
    Interp,
    /// Reached EOF before closing delimiter.
    Eof,
}

/// Map a single-byte sigil opening delimiter to its matching closing byte.
const fn sigil_close_byte(open: ExAsciiByte) -> ExAsciiByte {
    let close = match open.0 {
        b'(' => b')',
        b'[' => b']',
        b'{' => b'}',
        b'<' => b'>',
        b'/' | b'|' | b'"' | b'\'' => open.0,
        _ => 0_u8,
    };
    ExAsciiByte(close)
}

/// Check whether `pos` in `bytes` starts a triple-quote heredoc (`"""` or `'''`) followed by `[ \t]*\r?\n`.
fn is_heredoc_open(bytes: ExSourceBytes<'_>, pos: ExBytePos, quote: ExAsciiByte) -> ElixirFlag {
    let is_triple = bytes.0.get(pos.0) == Some(&quote.0)
        && bytes.0.get(pos.0.saturating_add(1_usize)) == Some(&quote.0)
        && bytes.0.get(pos.0.saturating_add(2_usize)) == Some(&quote.0);
    if !is_triple {
        return ElixirFlag::No;
    }
    let mut scan = pos.0.saturating_add(3_usize);
    while let Some(&byte) = bytes.0.get(scan) {
        if byte == b' ' || byte == b'\t' {
            scan = scan.saturating_add(1_usize);
        } else if byte == b'\r' {
            if bytes.0.get(scan.saturating_add(1_usize)) == Some(&b'\n') {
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
const fn decode_hex_digit(byte: ExAsciiByte) -> Result<HexDigit, ()> {
    let val = match byte.0 {
        b'0' => 0_u32,
        b'1' => 1_u32,
        b'2' => 2_u32,
        b'3' => 3_u32,
        b'4' => 4_u32,
        b'5' => 5_u32,
        b'6' => 6_u32,
        b'7' => 7_u32,
        b'8' => 8_u32,
        b'9' => 9_u32,
        b'a' | b'A' => 10_u32,
        b'b' | b'B' => 11_u32,
        b'c' | b'C' => 12_u32,
        b'd' | b'D' => 13_u32,
        b'e' | b'E' => 14_u32,
        b'f' | b'F' => 15_u32,
        _ => return Err(()),
    };
    Ok(HexDigit(val))
}

/// Scan an Elixir escape sequence inside an ordinary string, charlist, quoted atom, or char literal.
pub(crate) fn scan_literal_escape_end(
    source: ExSourceSlice<'_>,
    pos: ExBytePos,
) -> Result<ExBytePos, EscapeScanErr> {
    let bytes = ExSourceBytes(source.0.as_bytes());
    let after_slash = pos.add_one();
    let Some(&esc) = bytes.0.get(after_slash.0) else {
        return Err(EscapeScanErr {
            end: after_slash,
            message: ExSyntaxMsg(ELIXIR_ERR_ESCAPE_EOF),
        });
    };
    if esc == b'\r' && bytes.0.get(after_slash.0.saturating_add(1_usize)) == Some(&b'\n') {
        return Ok(after_slash.add_two());
    }
    if esc == b'x' {
        return scan_hex_escape_end(bytes, after_slash.add_one(), ElixirHexEscape::Byte);
    }
    if esc == b'u' {
        return scan_hex_escape_end(bytes, after_slash.add_one(), ElixirHexEscape::Unicode);
    }
    Ok(lexer_state::next_char_end(source, after_slash))
}

/// Scan a raw backslash escape inside a sigil (`~r/.../`, `~s/.../`, etc.).
fn scan_sigil_escape_end(
    source: ExSourceSlice<'_>,
    pos: ExBytePos,
) -> Result<ExBytePos, EscapeScanErr> {
    let bytes = source.0.as_bytes();
    let after_slash = pos.add_one();
    let Some(&esc) = bytes.get(after_slash.0) else {
        return Err(EscapeScanErr {
            end: after_slash,
            message: ExSyntaxMsg(ELIXIR_ERR_ESCAPE_EOF),
        });
    };
    if esc == b'\r' && bytes.get(after_slash.0.saturating_add(1_usize)) == Some(&b'\n') {
        return Ok(after_slash.add_two());
    }
    Ok(lexer_state::next_char_end(source, after_slash))
}

/// Validate and scan `{H...}`, `\xH`/`\xHH`, or `\uHHHH` starting immediately after `\x`/`\u`.
fn scan_hex_escape_end(
    bytes: ExSourceBytes<'_>,
    mut scan: ExBytePos,
    kind: ElixirHexEscape,
) -> Result<ExBytePos, EscapeScanErr> {
    let message = match kind {
        ElixirHexEscape::Byte => ExSyntaxMsg(ELIXIR_ERR_HEX_ESCAPE),
        ElixirHexEscape::Unicode => ExSyntaxMsg(ELIXIR_ERR_UNICODE_ESCAPE),
    };
    if bytes.0.get(scan.0) == Some(&b'{') {
        scan = scan.add_one();
        let mut digits = 0_usize;
        let mut value = 0_u32;
        while let Some(&byte) = bytes.0.get(scan.0) {
            if byte == b'}' {
                let end = scan.add_one();
                if digits == 0_usize || digits > 6_usize || char::from_u32(value).is_none() {
                    return Err(EscapeScanErr { end, message });
                }
                return Ok(end);
            }
            let Ok(nibble) = decode_hex_digit(ExAsciiByte(byte)) else {
                return Err(EscapeScanErr { end: scan, message });
            };
            digits = digits.saturating_add(1_usize);
            if digits <= 6_usize {
                value = (value << 4_u32) | nibble.0;
            }
            scan = scan.add_one();
        }
        return Err(EscapeScanErr { end: scan, message });
    }
    let (min_digits, max_digits) = match kind {
        ElixirHexEscape::Byte => (1_usize, 2_usize),
        ElixirHexEscape::Unicode => (4_usize, 4_usize),
    };
    let mut digits = 0_usize;
    let mut value = 0_u32;
    while digits < max_digits
        && let Some(&byte) = bytes.0.get(scan.0)
        && let Ok(nibble) = decode_hex_digit(ExAsciiByte(byte))
    {
        value = (value << 4_u32) | nibble.0;
        digits = digits.saturating_add(1_usize);
        scan = scan.add_one();
    }
    if digits < min_digits {
        return Err(EscapeScanErr { end: scan, message });
    }
    if kind == ElixirHexEscape::Unicode && char::from_u32(value).is_none() {
        return Err(EscapeScanErr { end: scan, message });
    }
    Ok(scan)
}

/// Enter a string (`"` / `"""`) or charlist (`'` / `'''`) literal from normal mode.
pub(crate) fn lex_quote_open(
    lexer: &mut ElixirLexer<'_, '_>,
    quote: ExAsciiByte,
) -> Result<(), ParseError> {
    let start = lexer.pos;
    let is_heredoc = is_heredoc_open(lexer.bytes, start, quote);
    let delim_len = if is_heredoc == ElixirFlag::Yes {
        3_usize
    } else {
        1_usize
    };
    let end = start.add(ExBytePos(delim_len));
    let mut flags = if is_heredoc == ElixirFlag::Yes {
        ElixirLexFlags(TOK_FLAG_HEREDOC)
    } else {
        ElixirLexFlags::EMPTY
    };
    if quote.0 == b'\'' {
        flags.set(ElixirLexFlags(TOK_FLAG_SINGLE_QUOTE));
    }
    let kind = if quote.0 == b'"' {
        lexer.mark_token(ElixirTokenKind::DoubleQuote);
        ElixirLexKind::StringStart
    } else {
        lexer.mark_token(ElixirTokenKind::SingleQuote);
        ElixirLexKind::CharlistStart
    };
    lexer.push_token(start, end, kind, flags)?;
    lexer.pos = end;
    let open_start = ryo_parser::checked_offset(start.0)?;
    let open_end = ryo_parser::checked_offset(end.0)?;
    let quoted_kind = if quote.0 == b'"' {
        ElixirQuotedKind::String
    } else {
        ElixirQuotedKind::Charlist
    };
    let delim = if is_heredoc == ElixirFlag::Yes {
        ElixirQuotedDelim::Heredoc(quote)
    } else {
        ElixirQuotedDelim::Single(quote)
    };
    lexer
        .out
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

/// Enter a quoted atom (`:"..."` or `:'...'`) from normal mode.
pub(crate) fn lex_quoted_atom_open(
    lexer: &mut ElixirLexer<'_, '_>,
    quote: ExAsciiByte,
) -> Result<(), ParseError> {
    let colon_start = lexer.pos;
    let quote_start = colon_start.add_one();
    let quote_end = quote_start.add_one();
    lexer.mark_token(ElixirTokenKind::Colon);
    lexer.push_token(
        colon_start,
        quote_start,
        ElixirLexKind::QuotedAtomColon,
        ElixirLexFlags::EMPTY,
    )?;
    let flags = if quote.0 == b'\'' {
        ElixirLexFlags(TOK_FLAG_SINGLE_QUOTE)
    } else {
        ElixirLexFlags::EMPTY
    };
    let start_kind = if quote.0 == b'"' {
        lexer.mark_token(ElixirTokenKind::DoubleQuote);
        ElixirLexKind::StringStart
    } else {
        lexer.mark_token(ElixirTokenKind::SingleQuote);
        ElixirLexKind::CharlistStart
    };
    lexer.push_token(quote_start, quote_end, start_kind, flags)?;
    lexer.pos = quote_end;
    let open_start = ryo_parser::checked_offset(colon_start.0)?;
    let open_end = ryo_parser::checked_offset(quote_end.0)?;
    lexer
        .out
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

/// Attempt to lex a sigil starting at `~`; returns `NotSigil` if `~` begins an operator.
pub(crate) fn try_lex_sigil(
    lexer: &mut ElixirLexer<'_, '_>,
) -> Result<ElixirSigilOpenOutcome, ParseError> {
    let tilde_start = lexer.pos;
    let name_start = tilde_start.add_one();
    let Some(&first) = lexer.bytes.0.get(name_start.0) else {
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
    let mut name_end = name_start.add_one();
    if allow_interp == ElixirFlag::No {
        while let Some(&byte) = lexer.bytes.0.get(name_end.0) {
            if byte.is_ascii_uppercase() || byte.is_ascii_digit() {
                name_end = name_end.add_one();
            } else {
                break;
            }
        }
    }
    let Some(&open_byte) = lexer.bytes.0.get(name_end.0) else {
        return Err(lexer_state::syntax_err(
            tilde_start,
            name_end,
            ExSyntaxMsg(ELIXIR_ERR_SIGIL_EOF),
        ));
    };
    let close_byte = sigil_close_byte(ExAsciiByte(open_byte));
    if close_byte.0 == 0_u8 {
        return Err(lexer_state::syntax_err(
            tilde_start,
            name_end,
            ExSyntaxMsg(ELIXIR_ERR_SIGIL_DELIM),
        ));
    }
    let is_heredoc = if open_byte == b'"' || open_byte == b'\'' {
        is_heredoc_open(lexer.bytes, name_end, ExAsciiByte(open_byte))
    } else {
        ElixirFlag::No
    };
    let delim_len = if is_heredoc == ElixirFlag::Yes {
        3_usize
    } else {
        1_usize
    };
    let open_end = name_end.add(ExBytePos(delim_len));
    let mut open_flags = if is_heredoc == ElixirFlag::Yes {
        ElixirLexFlags(TOK_FLAG_HEREDOC)
    } else {
        ElixirLexFlags::EMPTY
    };
    if open_byte == b'\'' {
        open_flags.set(ElixirLexFlags(TOK_FLAG_SINGLE_QUOTE));
    }
    lexer.mark_token(ElixirTokenKind::Tilde);
    lexer.mark_token(ElixirTokenKind::SigilNameLex);
    lexer.push_token(
        tilde_start,
        name_start,
        ElixirLexKind::SigilTilde,
        ElixirLexFlags::EMPTY,
    )?;
    lexer.push_token(
        name_start,
        name_end,
        ElixirLexKind::SigilName,
        ElixirLexFlags::EMPTY,
    )?;
    lexer.push_token(name_end, open_end, ElixirLexKind::SigilOpen, open_flags)?;
    mark_delim_token(lexer, name_end, open_end, open_flags)?;
    lexer.pos = open_end;
    let open_start_off = ryo_parser::checked_offset(tilde_start.0)?;
    let open_end_off = ryo_parser::checked_offset(open_end.0)?;
    let delim = if is_heredoc == ElixirFlag::Yes {
        ElixirQuotedDelim::Heredoc(ExAsciiByte(open_byte))
    } else {
        ElixirQuotedDelim::Single(close_byte)
    };
    lexer
        .out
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

/// Result of one flat heredoc scan pass carrying updated line-start state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ElixirHeredocScan {
    /// Terminating scan event.
    hit: ElixirQuotedHit,
    /// Updated line-start state after scanning.
    at_line_start: ElixirFlag,
}

/// Execute one strictly iterative step while inside `ElixirLexState::Quoted`.
pub(crate) fn step_quoted(
    lexer: &mut ElixirLexer<'_, '_>,
    mut state: ElixirQuotedState,
) -> Result<(), ParseError> {
    let chunk_start = lexer.pos;
    let hit = match state.delim {
        ElixirQuotedDelim::Single(close_byte) => scan_single_delim(lexer, state, close_byte),
        ElixirQuotedDelim::Heredoc(quote_byte) => {
            let scanned = scan_heredoc(lexer, state, quote_byte);
            state.at_line_start = scanned.at_line_start;
            scanned.hit
        }
    };
    match hit {
        ElixirQuotedHit::SingleClose => {
            let ElixirQuotedDelim::Single(close_byte) = state.delim else {
                return Err(ParseError::EmptyTree);
            };
            finish_single_delim_close(lexer, state, chunk_start, close_byte)?;
            if state.kind == ElixirQuotedKind::Sigil {
                lex_sigil_modifiers(lexer)?;
            }
            Ok(())
        }
        ElixirQuotedHit::HeredocClose => {
            let ElixirQuotedDelim::Heredoc(quote_byte) = state.delim else {
                return Err(ParseError::EmptyTree);
            };
            finish_heredoc_close(lexer, chunk_start, quote_byte)?;
            if state.kind == ElixirQuotedKind::Sigil {
                lex_sigil_modifiers(lexer)?;
            }
            Ok(())
        }
        ElixirQuotedHit::Escape => match state.delim {
            ElixirQuotedDelim::Single(_) => emit_escape_and_resume(lexer, state, chunk_start),
            ElixirQuotedDelim::Heredoc(_) => emit_heredoc_escape(lexer, state, chunk_start),
        },
        ElixirQuotedHit::Interp => emit_interp_start(lexer, state, chunk_start),
        ElixirQuotedHit::Eof => {
            let message = match state.delim {
                ElixirQuotedDelim::Single(_) => ELIXIR_ERR_QUOTED_LIT,
                ElixirQuotedDelim::Heredoc(_) => ELIXIR_ERR_HEREDOC_LIT,
            };
            Err(ParseError::Syntax {
                start: u32::from(state.open_start),
                end: u32::from(state.open_end),
                message,
            })
        }
    }
}

/// Record the vocabulary token kind for a sigil/quoted delimiter slice.
pub(super) fn mark_delim_token(
    lexer: &mut ElixirLexer<'_, '_>,
    start: ExBytePos,
    end: ExBytePos,
    flags: ElixirLexFlags,
) -> Result<(), ParseError> {
    let sample = ElixirLexToken {
        start: ryo_parser::checked_offset(start.0)?,
        end: ryo_parser::checked_offset(end.0)?,
        kind: ElixirLexKind::SigilOpen,
        flags,
    };
    if let ElixirTokenLookup::Present(tok) =
        operators::lex_to_token(sample, ParserSource::from(lexer.source.0))
    {
        lexer.mark_token(tok);
    }
    Ok(())
}

/// Scan forward in a single-delimiter literal until close, escape, interpolation, or EOF.
pub(super) fn scan_single_delim(
    lexer: &mut ElixirLexer<'_, '_>,
    state: ElixirQuotedState,
    close_byte: ExAsciiByte,
) -> ElixirQuotedHit {
    while let Some(&byte) = lexer.bytes.0.get(lexer.pos.0) {
        if byte == close_byte.0 {
            return ElixirQuotedHit::SingleClose;
        }
        if byte == b'\\' {
            if state.allow_interp == ElixirFlag::Yes {
                return ElixirQuotedHit::Escape;
            }
            let next_pos = lexer.pos.add_one();
            if let Some(&next_byte) = lexer.bytes.0.get(next_pos.0)
                && (next_byte == b'\\' || next_byte == close_byte.0)
            {
                lexer.pos = next_pos.add_one();
                continue;
            }
            lexer.pos = next_pos;
            continue;
        }
        if state.allow_interp == ElixirFlag::Yes
            && byte == b'#'
            && lexer.bytes.0.get(lexer.pos.0.saturating_add(1_usize)) == Some(&b'{')
        {
            return ElixirQuotedHit::Interp;
        }
        lexer.pos = lexer.pos.add_one();
    }
    ElixirQuotedHit::Eof
}

/// Scan forward in a triple-quote heredoc in a single flat loop without nested loops.
pub(super) fn scan_heredoc(
    lexer: &mut ElixirLexer<'_, '_>,
    mut state: ElixirQuotedState,
    quote_byte: ExAsciiByte,
) -> ElixirHeredocScan {
    while let Some(&byte) = lexer.bytes.0.get(lexer.pos.0) {
        if state.at_line_start == ElixirFlag::Yes {
            if byte == b' ' || byte == b'\t' {
                lexer.pos = lexer.pos.add_one();
                continue;
            }
            if byte == quote_byte.0
                && lexer.bytes.0.get(lexer.pos.0.saturating_add(1_usize)) == Some(&quote_byte.0)
                && lexer.bytes.0.get(lexer.pos.0.saturating_add(2_usize)) == Some(&quote_byte.0)
            {
                return ElixirHeredocScan {
                    hit: ElixirQuotedHit::HeredocClose,
                    at_line_start: state.at_line_start,
                };
            }
            state.at_line_start = ElixirFlag::No;
        }
        if byte == b'\n' {
            lexer.pos = lexer.pos.add_one();
            state.at_line_start = ElixirFlag::Yes;
            continue;
        }
        if state.allow_interp == ElixirFlag::Yes && byte == b'\\' {
            return ElixirHeredocScan {
                hit: ElixirQuotedHit::Escape,
                at_line_start: state.at_line_start,
            };
        }
        if state.allow_interp == ElixirFlag::Yes
            && byte == b'#'
            && lexer.bytes.0.get(lexer.pos.0.saturating_add(1_usize)) == Some(&b'{')
        {
            state.at_line_start = ElixirFlag::No;
            return ElixirHeredocScan {
                hit: ElixirQuotedHit::Interp,
                at_line_start: state.at_line_start,
            };
        }
        lexer.pos = lexer.pos.add_one();
    }
    ElixirHeredocScan {
        hit: ElixirQuotedHit::Eof,
        at_line_start: state.at_line_start,
    }
}

/// Emit closing tokens for a single-delimiter quoted literal or sigil.
pub(super) fn finish_single_delim_close(
    lexer: &mut ElixirLexer<'_, '_>,
    state: ElixirQuotedState,
    chunk_start: ExBytePos,
    close_byte: ExAsciiByte,
) -> Result<(), ParseError> {
    if lexer.pos.0 > chunk_start.0 {
        lexer.mark_token(ElixirTokenKind::QuotedContentLex);
        lexer.push_token(
            chunk_start,
            lexer.pos,
            ElixirLexKind::QuotedContent,
            ElixirLexFlags::EMPTY,
        )?;
    }
    let close_start = lexer.pos;
    let close_end = close_start.add_one();
    let mut flags = if close_byte.0 == b'\'' {
        ElixirLexFlags(TOK_FLAG_SINGLE_QUOTE)
    } else {
        ElixirLexFlags::EMPTY
    };
    let is_kw = matches!(
        state.kind,
        ElixirQuotedKind::String | ElixirQuotedKind::Charlist
    ) && lexer_state::has_keyword_colon(lexer.bytes, close_end) == ElixirFlag::Yes;
    if is_kw {
        flags.set(ElixirLexFlags(TOK_FLAG_KEYWORD_SUFFIX));
    }
    lexer.push_token(close_start, close_end, ElixirLexKind::QuotedEnd, flags)?;
    mark_delim_token(lexer, close_start, close_end, flags)?;
    lexer.pos = if is_kw {
        close_end.add_one()
    } else {
        close_end
    };
    Ok(())
}

/// Emit closing heredoc delimiter tokens at `lexer.pos`.
pub(super) fn finish_heredoc_close(
    lexer: &mut ElixirLexer<'_, '_>,
    chunk_start: ExBytePos,
    quote_byte: ExAsciiByte,
) -> Result<(), ParseError> {
    let ws_end = lexer.pos;
    if ws_end.0 > chunk_start.0 {
        lexer.mark_token(ElixirTokenKind::QuotedContentLex);
        lexer.push_token(
            chunk_start,
            ws_end,
            ElixirLexKind::QuotedContent,
            ElixirLexFlags::EMPTY,
        )?;
    }
    let close_end = ws_end.add_three();
    let mut flags = ElixirLexFlags(TOK_FLAG_HEREDOC);
    if quote_byte.0 == b'\'' {
        flags.set(ElixirLexFlags(TOK_FLAG_SINGLE_QUOTE));
    }
    lexer.push_token(ws_end, close_end, ElixirLexKind::QuotedEnd, flags)?;
    mark_delim_token(lexer, ws_end, close_end, flags)?;
    lexer.pos = close_end;
    Ok(())
}

/// Emit pending `QuotedContent` and one `EscapeSequence`, then re-push `ElixirLexState::Quoted`.
pub(super) fn emit_escape_and_resume(
    lexer: &mut ElixirLexer<'_, '_>,
    state: ElixirQuotedState,
    chunk_start: ExBytePos,
) -> Result<(), ParseError> {
    if lexer.pos.0 > chunk_start.0 {
        lexer.mark_token(ElixirTokenKind::QuotedContentLex);
        lexer.push_token(
            chunk_start,
            lexer.pos,
            ElixirLexKind::QuotedContent,
            ElixirLexFlags::EMPTY,
        )?;
    }
    let esc_start = lexer.pos;
    let scan_res = if state.kind == ElixirQuotedKind::Sigil {
        scan_sigil_escape_end(lexer.source, esc_start)
    } else {
        scan_literal_escape_end(lexer.source, esc_start)
    };
    let esc_end = match scan_res {
        Ok(end) => end,
        Err(err) => return Err(lexer_state::syntax_err(esc_start, err.end, err.message)),
    };
    lexer.mark_token(ElixirTokenKind::EscapeSequenceLex);
    lexer.push_token(
        esc_start,
        esc_end,
        ElixirLexKind::EscapeSequence,
        ElixirLexFlags::EMPTY,
    )?;
    lexer.pos = esc_end;
    lexer.out.modes.push(ElixirLexState::Quoted(state));
    Ok(())
}

/// Emit pending `QuotedContent` and one heredoc `EscapeSequence`, updating `at_line_start`.
pub(super) fn emit_heredoc_escape(
    lexer: &mut ElixirLexer<'_, '_>,
    mut state: ElixirQuotedState,
    chunk_start: ExBytePos,
) -> Result<(), ParseError> {
    if lexer.pos.0 > chunk_start.0 {
        lexer.mark_token(ElixirTokenKind::QuotedContentLex);
        lexer.push_token(
            chunk_start,
            lexer.pos,
            ElixirLexKind::QuotedContent,
            ElixirLexFlags::EMPTY,
        )?;
    }
    let esc_start = lexer.pos;
    let scan_res = if state.kind == ElixirQuotedKind::Sigil {
        scan_sigil_escape_end(lexer.source, esc_start)
    } else {
        scan_literal_escape_end(lexer.source, esc_start)
    };
    let esc_end = match scan_res {
        Ok(end) => end,
        Err(err) => return Err(lexer_state::syntax_err(esc_start, err.end, err.message)),
    };
    lexer.mark_token(ElixirTokenKind::EscapeSequenceLex);
    lexer.push_token(
        esc_start,
        esc_end,
        ElixirLexKind::EscapeSequence,
        ElixirLexFlags::EMPTY,
    )?;
    if lexer.bytes.0.get(esc_end.0.saturating_sub(1_usize)) == Some(&b'\n') {
        state.at_line_start = ElixirFlag::Yes;
    }
    lexer.pos = esc_end;
    lexer.out.modes.push(ElixirLexState::Quoted(state));
    Ok(())
}

/// Emit pending `QuotedContent` and `#{` (`InterpStart`), pushing nested `Interpolation` mode.
pub(super) fn emit_interp_start(
    lexer: &mut ElixirLexer<'_, '_>,
    state: ElixirQuotedState,
    chunk_start: ExBytePos,
) -> Result<(), ParseError> {
    if lexer.pos.0 > chunk_start.0 {
        lexer.mark_token(ElixirTokenKind::QuotedContentLex);
        lexer.push_token(
            chunk_start,
            lexer.pos,
            ElixirLexKind::QuotedContent,
            ElixirLexFlags::EMPTY,
        )?;
    }
    let interp_start = lexer.pos;
    let interp_end = interp_start.add_two();
    lexer.mark_token(ElixirTokenKind::InterpStart);
    lexer.push_token(
        interp_start,
        interp_end,
        ElixirLexKind::InterpStart,
        ElixirLexFlags::EMPTY,
    )?;
    lexer.pos = interp_end;
    lexer.out.modes.push(ElixirLexState::Quoted(state));
    lexer.out.modes.push(ElixirLexState::Interpolation {
        brace_depth: BraceDepth::ZERO,
    });
    Ok(())
}

/// Consume optional trailing alphanumeric sigil modifiers immediately after closing delimiter.
pub(super) fn lex_sigil_modifiers(lexer: &mut ElixirLexer<'_, '_>) -> Result<(), ParseError> {
    let mod_start = lexer.pos;
    while let Some(&byte) = lexer.bytes.0.get(lexer.pos.0) {
        if byte.is_ascii_alphanumeric() {
            lexer.pos = lexer.pos.add_one();
        } else {
            break;
        }
    }
    if lexer.pos.0 > mod_start.0 {
        lexer.mark_token(ElixirTokenKind::SigilModifiersLex);
        lexer.push_token(
            mod_start,
            lexer.pos,
            ElixirLexKind::SigilModifiers,
            ElixirLexFlags::EMPTY,
        )?;
    }
    Ok(())
}
