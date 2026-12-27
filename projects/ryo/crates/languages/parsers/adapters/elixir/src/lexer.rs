//! Single-pass strictly iterative O(1)-stack pure-Rust Elixir lexer.

use crate::constants::{
    BYTES_PER_TOKEN_ESTIMATE, ELIXIR_BOM, MIN_TOKEN_CAP, TOK_FLAG_FOLLOWED_BY_SPACE,
    TOK_FLAG_PRECEDED_BY_NEWLINE, TOK_FLAG_PRECEDED_BY_SPACE,
};
use crate::lexer_atoms::ElixirAtomScan as _;
use crate::lexer_ops::ElixirOpScan as _;
use crate::lexer_quoted::{
    ElixirQuotedScan as _, ElixirQuotedState, ElixirSigilOpenOutcome, has_keyword_colon,
};
use crate::syntax::{ElixirCommentSpan, ElixirFlag, ElixirParseSummary, ElixirWhitespacePresence};
use crate::tokens::{ElixirLexKind, ElixirLexToken, ElixirTokenKind, ElixirTokenMask};
use ryo_parser::{ParseError, ParserSource, SourceOffset, checked_offset};

/// Outcome of lexing a `{` byte (either `{` delimiter or `{}:` keyword key).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ElixirLBraceOutcome {
    /// Emitted an opening `{` brace token.
    OpenBrace,
    /// Emitted a `{}:` keyword key token (balanced brace pair).
    EmptyTupleKeyword,
}

/// Active lexer state on the explicit iterative state stack (supports arbitrary `#{...}` nesting).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElixirLexState {
    /// Normal top-level Elixir code lexing ending at EOF.
    TopLevel,
    /// Elixir code inside `#{...}` interpolation tracking nested `{` braces until closing `}`.
    Interpolation {
        /// Number of open `{` braces nested inside the active interpolation segment.
        brace_depth: u32,
    },
    /// Scanning inside a quoted literal, heredoc, or sigil.
    Quoted(ElixirQuotedState),
}

/// Output buffers owned by [`crate::ElixirParserStorage`] and populated during single-pass lexing.
pub(crate) struct ElixirLexOutputs<'buf> {
    /// Output token vector populated in byte order, ending with `ElixirLexKind::Eof`.
    pub(crate) tokens: &'buf mut Vec<ElixirLexToken>,
    /// Output `#` comment spans in byte order.
    pub(crate) comments: &'buf mut Vec<ElixirCommentSpan>,
    /// Reusable explicit iterative lexer mode stack.
    pub(crate) modes: &'buf mut Vec<ElixirLexState>,
}

/// Pure-Rust single-pass iterative Elixir lexer.
pub(crate) struct ElixirLexer<'src, 'buf> {
    /// Validated full UTF-8 source text (including any leading UTF-8 BOM).
    pub(crate) source: &'src str,
    /// Raw UTF-8 bytes of `source`.
    pub(crate) bytes: &'src [u8],
    /// Current byte cursor inside `bytes`.
    pub(crate) pos: usize,
    /// Reusable output buffers.
    pub(crate) out: ElixirLexOutputs<'buf>,
    /// Exact set of lexical token kinds observed during lexing.
    pub(crate) token_mask: ElixirTokenMask,
    /// Raised once any whitespace trivia byte is skipped during lexing.
    pub(crate) has_whitespace: ElixirFlag,
    /// Pending horizontal whitespace/comment flag for the next emitted token.
    pub(crate) pending_space: ElixirFlag,
    /// Pending newline flag for the next emitted token.
    pub(crate) pending_newline: ElixirFlag,
}

/// Build a checked full-source syntax error at `start..end`.
pub(crate) fn syntax_err(start: usize, end: usize, message: &'static str) -> ParseError {
    let Ok(s_off) = checked_offset(start) else {
        return ParseError::SourceTooLarge { byte_len: start };
    };
    let Ok(e_off) = checked_offset(end) else {
        return ParseError::SourceTooLarge { byte_len: end };
    };
    ParseError::Syntax {
        start: u32::from(s_off),
        end: u32::from(e_off),
        message,
    }
}

/// Lex an entire UTF-8 Elixir source file into `out`, returning [`ElixirParseSummary`].
pub(crate) fn lex_elixir(
    source: ParserSource<'_>,
    out: ElixirLexOutputs<'_>,
) -> Result<ElixirParseSummary, ParseError> {
    let text = source.as_ref();
    let eof_off = checked_offset(text.len())?;
    let (bom_len, start_pos) = if text.starts_with(ELIXIR_BOM) {
        (SourceOffset::from(3_u32), 3_usize)
    } else {
        (SourceOffset::ZERO, 0_usize)
    };
    let est_tokens = text
        .len()
        .saturating_div(BYTES_PER_TOKEN_ESTIMATE)
        .max(MIN_TOKEN_CAP);
    if out.tokens.capacity() < est_tokens {
        out.tokens
            .reserve(est_tokens.saturating_sub(out.tokens.len()));
    }
    out.modes.push(ElixirLexState::TopLevel);
    let mut lexer = ElixirLexer {
        source: text,
        bytes: text.as_bytes(),
        pos: start_pos,
        out,
        token_mask: ElixirTokenMask::EMPTY,
        has_whitespace: ElixirFlag::No,
        pending_space: ElixirFlag::No,
        pending_newline: ElixirFlag::No,
    };
    lexer.run(eof_off)?;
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

impl ElixirLexer<'_, '_> {
    /// Main strictly iterative single-loop lexer trampoline over `self.out.modes`.
    fn run(&mut self, eof_off: SourceOffset) -> Result<(), ParseError> {
        while let Some(&mode) = self.out.modes.last() {
            match mode {
                ElixirLexState::Quoted(state) => {
                    if self.out.modes.pop().is_none() {
                        return Err(ParseError::EmptyTree);
                    }
                    self.step_quoted(state)?;
                }
                ElixirLexState::TopLevel => {
                    self.skip_ws_and_comments()?;
                    let Some(&byte) = self.bytes.get(self.pos) else {
                        if self.out.modes.pop().is_none() {
                            return Err(ParseError::EmptyTree);
                        }
                        continue;
                    };
                    match byte {
                        b'{' => match self.lex_lbrace()? {
                            ElixirLBraceOutcome::OpenBrace
                            | ElixirLBraceOutcome::EmptyTupleKeyword => {}
                        },
                        b'}' => self.emit_single(ElixirLexKind::RBrace, ElixirTokenKind::RBrace)?,
                        _ => self.dispatch_code_byte(byte)?,
                    }
                }
                ElixirLexState::Interpolation { brace_depth } => {
                    self.skip_ws_and_comments()?;
                    let Some(&byte) = self.bytes.get(self.pos) else {
                        return Err(syntax_err(
                            self.pos,
                            self.pos,
                            "unterminated string interpolation",
                        ));
                    };
                    match byte {
                        b'{' => {
                            if self.lex_lbrace()? == ElixirLBraceOutcome::OpenBrace
                                && let Some(ElixirLexState::Interpolation { brace_depth: depth }) =
                                    self.out.modes.last_mut()
                            {
                                *depth = brace_depth.saturating_add(1_u32);
                            }
                        }
                        b'}' => self.lex_interp_rbrace(brace_depth)?,
                        _ => self.dispatch_code_byte(byte)?,
                    }
                }
            }
        }
        self.mark_prev_followed_by_space();
        let mut flags = 0_u8;
        if self.pending_space == ElixirFlag::Yes {
            flags |= TOK_FLAG_PRECEDED_BY_SPACE;
        }
        if self.pending_newline == ElixirFlag::Yes {
            flags |= TOK_FLAG_PRECEDED_BY_NEWLINE;
        }
        self.out.tokens.push(ElixirLexToken {
            start: eof_off,
            end: eof_off,
            kind: ElixirLexKind::Eof,
            flags,
        });
        Ok(())
    }

    /// Record a vocabulary token kind into `self.token_mask`.
    #[inline]
    pub(crate) fn mark_token(&mut self, token: ElixirTokenKind) {
        self.token_mask.insert(token);
    }

    /// Mark the previously emitted token as immediately followed by whitespace, comment, or EOF.
    #[inline]
    fn mark_prev_followed_by_space(&mut self) {
        if let Some(prev) = self.out.tokens.last_mut() {
            prev.flags |= TOK_FLAG_FOLLOWED_BY_SPACE;
        }
    }

    /// Append one token with pending adjacency flags into `self.out.tokens`.
    #[inline]
    pub(crate) fn push_token(
        &mut self,
        start: usize,
        end: usize,
        kind: ElixirLexKind,
        extra_flags: u8,
    ) -> Result<(), ParseError> {
        let mut flags = extra_flags;
        if self.pending_space == ElixirFlag::Yes {
            flags |= TOK_FLAG_PRECEDED_BY_SPACE;
            self.mark_prev_followed_by_space();
        }
        if self.pending_newline == ElixirFlag::Yes {
            flags |= TOK_FLAG_PRECEDED_BY_NEWLINE;
            self.mark_prev_followed_by_space();
        }
        self.pending_space = ElixirFlag::No;
        self.pending_newline = ElixirFlag::No;
        let start_off = checked_offset(start)?;
        let end_off = checked_offset(end)?;
        self.out.tokens.push(ElixirLexToken {
            start: start_off,
            end: end_off,
            kind,
            flags,
        });
        Ok(())
    }

    /// Emit a single-byte delimiter token and advance `self.pos`.
    #[inline]
    pub(crate) fn emit_single(
        &mut self,
        kind: ElixirLexKind,
        tok: ElixirTokenKind,
    ) -> Result<(), ParseError> {
        let start = self.pos;
        self.pos = start.saturating_add(1_usize);
        self.mark_token(tok);
        self.push_token(start, self.pos, kind, 0_u8)
    }

    /// Handle `}` inside `#{...}` interpolation, closing the interpolation when `brace_depth == 0`.
    fn lex_interp_rbrace(&mut self, brace_depth: u32) -> Result<(), ParseError> {
        let start = self.pos;
        self.pos = start.saturating_add(1_usize);
        self.mark_token(ElixirTokenKind::RBrace);
        if brace_depth == 0_u32 {
            self.push_token(start, self.pos, ElixirLexKind::InterpEnd, 0_u8)?;
            if self.out.modes.pop().is_none() {
                return Err(ParseError::EmptyTree);
            }
            return Ok(());
        }
        if let Some(ElixirLexState::Interpolation { brace_depth: depth }) =
            self.out.modes.last_mut()
        {
            *depth = brace_depth.saturating_sub(1_u32);
        }
        self.push_token(start, self.pos, ElixirLexKind::RBrace, 0_u8)
    }

    /// Dispatch any normal-mode Elixir byte other than `{` and `}`.
    fn dispatch_code_byte(&mut self, byte: u8) -> Result<(), ParseError> {
        match byte {
            b'"' | b'\'' => self.lex_quote_open(byte),
            b':' => {
                if let Some(quote @ (b'"' | b'\'')) =
                    self.bytes.get(self.pos.saturating_add(1_usize)).copied()
                {
                    return self.lex_quoted_atom_open(quote);
                }
                self.lex_colon_or_atom()
            }
            b'~' => match self.try_lex_sigil()? {
                ElixirSigilOpenOutcome::Entered => Ok(()),
                ElixirSigilOpenOutcome::NotSigil => self.lex_tilde_op(),
            },
            b'%' => self.lex_percent_or_keyword(),
            b'0'..=b'9' => self.lex_number(),
            b'?' => self.lex_char_literal(),
            b'A'..=b'Z' => self.lex_alias_or_keyword(),
            b'a'..=b'z' | b'_' => self.lex_ident_or_keyword(),
            b'(' => self.emit_single(ElixirLexKind::LParen, ElixirTokenKind::LParen),
            b')' => self.emit_single(ElixirLexKind::RParen, ElixirTokenKind::RParen),
            b'[' => self.emit_single(ElixirLexKind::LBracket, ElixirTokenKind::LBracket),
            b']' => self.emit_single(ElixirLexKind::RBracket, ElixirTokenKind::RBracket),
            b',' => self.emit_single(ElixirLexKind::Comma, ElixirTokenKind::Comma),
            b';' => self.emit_single(ElixirLexKind::Semicolon, ElixirTokenKind::Semicolon),
            other if other >= 0x80_u8 => self.lex_unicode_ident(),
            _ => self.lex_operator(),
        }
    }

    /// Lex `{` or `{}:` keyword key, reporting whether an unmatched `{` was opened.
    fn lex_lbrace(&mut self) -> Result<ElixirLBraceOutcome, ParseError> {
        let start = self.pos;
        if self.bytes.get(start.saturating_add(1_usize)) == Some(&b'}')
            && has_keyword_colon(self.bytes, start.saturating_add(2_usize)) == ElixirFlag::Yes
        {
            self.pos = start.saturating_add(3_usize);
            self.mark_token(ElixirTokenKind::KeywordLex);
            self.push_token(start, self.pos, ElixirLexKind::Keyword, 0_u8)?;
            return Ok(ElixirLBraceOutcome::EmptyTupleKeyword);
        }
        self.pos = start.saturating_add(1_usize);
        self.mark_token(ElixirTokenKind::LBrace);
        self.push_token(start, self.pos, ElixirLexKind::LBrace, 0_u8)?;
        Ok(ElixirLBraceOutcome::OpenBrace)
    }

    /// Lex `%`, `%:`, or `%{}:` keyword keys.
    fn lex_percent_or_keyword(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        if self.bytes.get(start.saturating_add(1_usize)) == Some(&b'{')
            && self.bytes.get(start.saturating_add(2_usize)) == Some(&b'}')
            && has_keyword_colon(self.bytes, start.saturating_add(3_usize)) == ElixirFlag::Yes
        {
            self.pos = start.saturating_add(4_usize);
            self.mark_token(ElixirTokenKind::KeywordLex);
            return self.push_token(start, self.pos, ElixirLexKind::Keyword, 0_u8);
        }
        if has_keyword_colon(self.bytes, start.saturating_add(1_usize)) == ElixirFlag::Yes {
            self.pos = start.saturating_add(2_usize);
            self.mark_token(ElixirTokenKind::KeywordLex);
            return self.push_token(start, self.pos, ElixirLexKind::Keyword, 0_u8);
        }
        self.emit_single(ElixirLexKind::Percent, ElixirTokenKind::Percent)
    }
}
