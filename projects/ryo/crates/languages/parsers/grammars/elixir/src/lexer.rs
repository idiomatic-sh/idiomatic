//! Single-pass strictly iterative O(1)-stack pure-Rust Elixir lexer driver.

use crate::constants::{
    BYTES_PER_TOKEN_ESTIMATE, ELIXIR_BOM, ELIXIR_ERR_INTERP, MIN_TOKEN_CAP,
    TOK_FLAG_PRECEDED_BY_NEWLINE, TOK_FLAG_PRECEDED_BY_SPACE,
};
use crate::lexer_atoms;
use crate::lexer_ops;
use crate::lexer_quoted;
use crate::lexer_state::{
    self, ElixirLexOutputs, ElixirLexState, ElixirLexer, ElixirSigilOpenOutcome,
};
use crate::schema::{
    BraceDepth, ElixirLexFlags, ExAsciiByte, ExBytePos, ExSourceBytes, ExSourceSlice, ExSyntaxMsg,
};
use crate::syntax::{ElixirFlag, ElixirWhitespacePresence};
use crate::tokens::{
    ElixirLexKind, ElixirLexToken, ElixirParseSummary, ElixirTokenKind, ElixirTokenMask,
};
use ryo_parser::{ParseError, ParserSource, SourceOffset};

/// Outcome of lexing a `{` byte (either `{` delimiter or `{}:` keyword key).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ElixirLBraceOutcome {
    /// Emitted an opening `{` brace token.
    OpenBrace,
    /// Emitted a `{}:` keyword key token (balanced brace pair).
    EmptyTupleKeyword,
}

impl ElixirLexOutputs<'_> {
    /// Lex an entire UTF-8 Elixir source file into `self`, returning [`ElixirParseSummary`].
    pub(crate) fn lex_elixir(
        self,
        source: ParserSource<'_>,
    ) -> Result<ElixirParseSummary, ParseError> {
        let text = source.as_ref();
        let eof_off = ryo_parser::checked_offset(text.len())?;
        let (bom_len, start_pos) = if text.starts_with(ELIXIR_BOM) {
            (SourceOffset::from(3_u32), ExBytePos(3_usize))
        } else {
            (SourceOffset::ZERO, ExBytePos::ZERO)
        };
        let est_tokens = text
            .len()
            .saturating_div(BYTES_PER_TOKEN_ESTIMATE)
            .max(MIN_TOKEN_CAP);
        if self.tokens.capacity() < est_tokens {
            self.tokens
                .reserve(est_tokens.saturating_sub(self.tokens.len()));
        }
        self.modes.push(ElixirLexState::TopLevel);
        let mut lexer = ElixirLexer {
            source: ExSourceSlice(text),
            bytes: ExSourceBytes(text.as_bytes()),
            pos: start_pos,
            out: self,
            token_mask: ElixirTokenMask::EMPTY,
            has_whitespace: ElixirFlag::No,
            pending_space: ElixirFlag::No,
            pending_newline: ElixirFlag::No,
        };
        run_lexer(&mut lexer, eof_off)?;
        let whitespace = match lexer.has_whitespace {
            ElixirFlag::Yes => ElixirWhitespacePresence::Present,
            ElixirFlag::No => ElixirWhitespacePresence::Absent,
        };
        Ok(ElixirParseSummary {
            tokens: lexer.token_mask,
            whitespace,
            bom_len,
        })
    }
}

/// Main strictly iterative single-loop lexer trampoline over `lexer.out.modes`.
pub(super) fn run_lexer(
    lexer: &mut ElixirLexer<'_, '_>,
    eof_off: SourceOffset,
) -> Result<(), ParseError> {
    while let Some(&mode) = lexer.out.modes.last() {
        match mode {
            ElixirLexState::Quoted(state) => {
                if lexer.out.modes.pop().is_none() {
                    return Err(ParseError::EmptyTree);
                }
                lexer_quoted::step_quoted(lexer, state)?;
            }
            ElixirLexState::TopLevel => {
                lexer_atoms::skip_ws_and_comments(lexer)?;
                let Some(&byte) = lexer.bytes.0.get(lexer.pos.0) else {
                    if lexer.out.modes.pop().is_none() {
                        return Err(ParseError::EmptyTree);
                    }
                    continue;
                };
                match byte {
                    b'{' => match lex_lbrace(lexer)? {
                        ElixirLBraceOutcome::OpenBrace | ElixirLBraceOutcome::EmptyTupleKeyword => {
                        }
                    },
                    b'}' => lexer.emit_single(ElixirLexKind::RBrace, ElixirTokenKind::RBrace)?,
                    _ => dispatch_code_byte(lexer, ExAsciiByte(byte))?,
                }
            }
            ElixirLexState::Interpolation { brace_depth } => {
                lexer_atoms::skip_ws_and_comments(lexer)?;
                let Some(&byte) = lexer.bytes.0.get(lexer.pos.0) else {
                    return Err(lexer_state::syntax_err(
                        lexer.pos,
                        lexer.pos,
                        ExSyntaxMsg(ELIXIR_ERR_INTERP),
                    ));
                };
                match byte {
                    b'{' => {
                        if lex_lbrace(lexer)? == ElixirLBraceOutcome::OpenBrace
                            && let Some(ElixirLexState::Interpolation { brace_depth: depth }) =
                                lexer.out.modes.last_mut()
                        {
                            *depth = BraceDepth(brace_depth.0.saturating_add(1_u32));
                        }
                    }
                    b'}' => lex_interp_rbrace(lexer, brace_depth)?,
                    _ => dispatch_code_byte(lexer, ExAsciiByte(byte))?,
                }
            }
        }
    }
    lexer.mark_prev_followed_by_space();
    let mut flags = ElixirLexFlags::EMPTY;
    if lexer.pending_space == ElixirFlag::Yes {
        flags.set(ElixirLexFlags(TOK_FLAG_PRECEDED_BY_SPACE));
    }
    if lexer.pending_newline == ElixirFlag::Yes {
        flags.set(ElixirLexFlags(TOK_FLAG_PRECEDED_BY_NEWLINE));
    }
    lexer.out.tokens.push(ElixirLexToken {
        start: eof_off,
        end: eof_off,
        kind: ElixirLexKind::Eof,
        flags,
    });
    Ok(())
}

/// Handle `}` inside `#{...}` interpolation, closing the interpolation when `brace_depth == 0`.
pub(super) fn lex_interp_rbrace(
    lexer: &mut ElixirLexer<'_, '_>,
    brace_depth: BraceDepth,
) -> Result<(), ParseError> {
    let start = lexer.pos;
    lexer.pos = start.add_one();
    lexer.mark_token(ElixirTokenKind::RBrace);
    if brace_depth.0 == 0_u32 {
        lexer.push_token(
            start,
            lexer.pos,
            ElixirLexKind::InterpEnd,
            ElixirLexFlags::EMPTY,
        )?;
        if lexer.out.modes.pop().is_none() {
            return Err(ParseError::EmptyTree);
        }
        return Ok(());
    }
    if let Some(ElixirLexState::Interpolation { brace_depth: depth }) = lexer.out.modes.last_mut() {
        *depth = BraceDepth(brace_depth.0.saturating_sub(1_u32));
    }
    lexer.push_token(
        start,
        lexer.pos,
        ElixirLexKind::RBrace,
        ElixirLexFlags::EMPTY,
    )
}

/// Dispatch any normal-mode Elixir byte other than `{` and `}`.
pub(super) fn dispatch_code_byte(
    lexer: &mut ElixirLexer<'_, '_>,
    byte: ExAsciiByte,
) -> Result<(), ParseError> {
    match byte.0 {
        b'"' | b'\'' => lexer_quoted::lex_quote_open(lexer, byte),
        b':' => {
            if let Some(quote @ (b'"' | b'\'')) = lexer
                .bytes
                .0
                .get(lexer.pos.0.saturating_add(1_usize))
                .copied()
            {
                return lexer_quoted::lex_quoted_atom_open(lexer, ExAsciiByte(quote));
            }
            lexer_ops::lex_colon_or_atom(lexer)
        }
        b'~' => match lexer_quoted::try_lex_sigil(lexer)? {
            ElixirSigilOpenOutcome::Entered => Ok(()),
            ElixirSigilOpenOutcome::NotSigil => lexer_ops::lex_tilde_op(lexer),
        },
        b'%' => lex_percent_or_keyword(lexer),
        b'0'..=b'9' => lexer_atoms::lex_number(lexer),
        b'?' => lexer_atoms::lex_char_literal(lexer),
        b'A'..=b'Z' => lexer_atoms::lex_alias_or_keyword(lexer),
        b'a'..=b'z' | b'_' => lexer_atoms::lex_ident_or_keyword(lexer),
        b'(' => lexer.emit_single(ElixirLexKind::LParen, ElixirTokenKind::LParen),
        b')' => lexer.emit_single(ElixirLexKind::RParen, ElixirTokenKind::RParen),
        b'[' => lexer.emit_single(ElixirLexKind::LBracket, ElixirTokenKind::LBracket),
        b']' => lexer.emit_single(ElixirLexKind::RBracket, ElixirTokenKind::RBracket),
        b',' => lexer.emit_single(ElixirLexKind::Comma, ElixirTokenKind::Comma),
        b';' => lexer.emit_single(ElixirLexKind::Semicolon, ElixirTokenKind::Semicolon),
        other if other >= 0x80_u8 => lexer_atoms::lex_unicode_ident(lexer),
        _ => lexer_ops::lex_operator(lexer),
    }
}

/// Lex `{` or `{}:` keyword key, reporting whether an unmatched `{` was opened.
pub(super) fn lex_lbrace(
    lexer: &mut ElixirLexer<'_, '_>,
) -> Result<ElixirLBraceOutcome, ParseError> {
    let start = lexer.pos;
    if lexer.bytes.0.get(start.0.saturating_add(1_usize)) == Some(&b'}')
        && lexer_state::has_keyword_colon(lexer.bytes, start.add_two()) == ElixirFlag::Yes
    {
        lexer.pos = start.add_three();
        lexer.mark_token(ElixirTokenKind::KeywordLex);
        lexer.push_token(
            start,
            lexer.pos,
            ElixirLexKind::Keyword,
            ElixirLexFlags::EMPTY,
        )?;
        return Ok(ElixirLBraceOutcome::EmptyTupleKeyword);
    }
    lexer.pos = start.add_one();
    lexer.mark_token(ElixirTokenKind::LBrace);
    lexer.push_token(
        start,
        lexer.pos,
        ElixirLexKind::LBrace,
        ElixirLexFlags::EMPTY,
    )?;
    Ok(ElixirLBraceOutcome::OpenBrace)
}

/// Lex `%`, `%:`, or `%{}:` keyword keys.
pub(super) fn lex_percent_or_keyword(lexer: &mut ElixirLexer<'_, '_>) -> Result<(), ParseError> {
    let start = lexer.pos;
    if lexer.bytes.0.get(start.0.saturating_add(1_usize)) == Some(&b'{')
        && lexer.bytes.0.get(start.0.saturating_add(2_usize)) == Some(&b'}')
        && lexer_state::has_keyword_colon(lexer.bytes, start.add_three()) == ElixirFlag::Yes
    {
        lexer.pos = start.add(ExBytePos(4_usize));
        lexer.mark_token(ElixirTokenKind::KeywordLex);
        return lexer.push_token(
            start,
            lexer.pos,
            ElixirLexKind::Keyword,
            ElixirLexFlags::EMPTY,
        );
    }
    if lexer_state::has_keyword_colon(lexer.bytes, start.add_one()) == ElixirFlag::Yes {
        lexer.pos = start.add_two();
        lexer.mark_token(ElixirTokenKind::KeywordLex);
        return lexer.push_token(
            start,
            lexer.pos,
            ElixirLexKind::Keyword,
            ElixirLexFlags::EMPTY,
        );
    }
    lexer.emit_single(ElixirLexKind::Percent, ElixirTokenKind::Percent)
}
