//! Core Elixir lexer state, mode stack, output buffers, and primitive token emission helpers.

use crate::constants::{
    TOK_FLAG_FOLLOWED_BY_SPACE, TOK_FLAG_PRECEDED_BY_NEWLINE, TOK_FLAG_PRECEDED_BY_SPACE,
};
use crate::schema::{
    BindingPower, BraceDepth, DraftCallFlags, ElixirLexFlags, ExAsciiByte, ExBytePos,
    ExDraftNodeId, ExMatchDelim, ExSourceBytes, ExSourceSlice, ExSyntaxMsg, ExTokPos,
};
use crate::syntax::{ElixirCommentSpan, ElixirFlag};
use crate::tokens::{ElixirLexKind, ElixirLexToken, ElixirTokenKind, ElixirTokenMask};
use ryo_parser::{NO_NODE, ParseError, SourceOffset};

impl ExDraftNodeId {
    /// Sentinel representing an absent draft node link.
    pub(crate) const NONE: Self = Self(NO_NODE);
}

impl BindingPower {
    /// Minimum Pratt precedence (`0`).
    pub(crate) const ZERO: Self = Self(0_u8);
}

impl ExBytePos {
    /// Zero byte offset.
    pub(crate) const ZERO: Self = Self(0_usize);

    /// Advance by 1 byte.
    #[inline]
    pub(crate) const fn add_one(self) -> Self {
        Self(self.0.saturating_add(1_usize))
    }

    /// Advance by 2 bytes.
    #[inline]
    pub(crate) const fn add_two(self) -> Self {
        Self(self.0.saturating_add(2_usize))
    }

    /// Advance by 3 bytes.
    #[inline]
    pub(crate) const fn add_three(self) -> Self {
        Self(self.0.saturating_add(3_usize))
    }

    /// Saturating forward byte advance.
    #[inline]
    pub(crate) const fn add(self, delta: Self) -> Self {
        Self(self.0.saturating_add(delta.0))
    }
}

impl ExTokPos {
    /// Zero token index.
    pub(crate) const ZERO: Self = Self(0_usize);

    /// Advance by 1 token.
    #[inline]
    pub(crate) const fn add_one(self) -> Self {
        Self(self.0.saturating_add(1_usize))
    }
}

impl ExMatchDelim {
    /// Sentinel representing an unpaired delimiter token.
    pub(crate) const NONE: Self = Self(NO_NODE);

    /// Checked conversion to a token-stream index.
    #[inline]
    pub(crate) fn to_tok_pos(self) -> Result<ExTokPos, ParseError> {
        ryo_parser::offset_to_usize(SourceOffset::from(self.0)).map(ExTokPos)
    }
}

impl BraceDepth {
    /// Zero nested braces inside an interpolation.
    pub(crate) const ZERO: Self = Self(0_u32);
}

impl ElixirLexFlags {
    /// Empty flag bitmask (`0`).
    pub const EMPTY: Self = Self(0_u8);

    /// Return whether any bit in `mask` is set in `self`.
    #[inline]
    pub(crate) const fn has_any(self, mask: Self) -> ElixirFlag {
        if (self.0 & mask.0) != 0_u8 {
            ElixirFlag::Yes
        } else {
            ElixirFlag::No
        }
    }

    /// Merge `bits` into `self` in place.
    #[inline]
    pub(crate) const fn set(&mut self, bits: Self) {
        self.0 |= bits.0;
    }
}

impl DraftCallFlags {
    /// Empty draft call-flag mask (`0`).
    pub(crate) const EMPTY: Self = Self(0_u8);

    /// Return whether `mask` is set in `self`.
    #[inline]
    pub(crate) const fn has_any(self, mask: Self) -> ElixirFlag {
        if (self.0 & mask.0) != 0_u8 {
            ElixirFlag::Yes
        } else {
            ElixirFlag::No
        }
    }

    /// Merge `flag` into `self` in place.
    #[inline]
    pub(crate) const fn set(&mut self, flag: Self) {
        self.0 |= flag.0;
    }
}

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
    Single(ExAsciiByte),
    /// Triple-quote heredoc closing delimiter (`"""` or `'''`).
    Heredoc(ExAsciiByte),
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

/// Active lexer state on the explicit iterative state stack (supports arbitrary `#{...}` nesting).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElixirLexState {
    /// Normal top-level Elixir code lexing ending at EOF.
    TopLevel,
    /// Elixir code inside `#{...}` interpolation tracking nested `{` braces until closing `}`.
    Interpolation {
        /// Number of open `{` braces nested inside the active interpolation segment.
        brace_depth: BraceDepth,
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
    pub(crate) source: ExSourceSlice<'src>,
    /// Raw UTF-8 bytes of `source`.
    pub(crate) bytes: ExSourceBytes<'src>,
    /// Current byte cursor inside `bytes`.
    pub(crate) pos: ExBytePos,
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
pub(crate) fn syntax_err(start: ExBytePos, end: ExBytePos, message: ExSyntaxMsg) -> ParseError {
    let Ok(s_off) = ryo_parser::checked_offset(start.0) else {
        return ParseError::SourceTooLarge { byte_len: start.0 };
    };
    let Ok(e_off) = ryo_parser::checked_offset(end.0) else {
        return ParseError::SourceTooLarge { byte_len: end.0 };
    };
    ParseError::Syntax {
        start: u32::from(s_off),
        end: u32::from(e_off),
        message: message.0,
    }
}

/// Check whether `pos` starts a keyword-colon suffix (`:` followed by whitespace, not `::`).
#[inline]
pub(crate) fn has_keyword_colon(bytes: ExSourceBytes<'_>, pos: ExBytePos) -> ElixirFlag {
    if bytes.0.get(pos.0) != Some(&b':') {
        return ElixirFlag::No;
    }
    match bytes.0.get(pos.0.saturating_add(1_usize)) {
        Some(b' ' | b'\t' | b'\r' | b'\n' | 0x0B_u8 | 0x0C_u8) => ElixirFlag::Yes,
        Some(_) | None => ElixirFlag::No,
    }
}

/// Advance past one UTF-8 character starting at `pos` inside validated UTF-8 `source`.
#[inline]
pub(crate) fn next_char_end(source: ExSourceSlice<'_>, pos: ExBytePos) -> ExBytePos {
    match source.0.get(pos.0..).and_then(|tail| tail.chars().next()) {
        Some(ch) => pos.add(ExBytePos(ch.len_utf8())),
        None => pos,
    }
}

impl ElixirLexer<'_, '_> {
    /// Record a vocabulary token kind into `self.token_mask`.
    #[inline]
    pub(crate) fn mark_token(&mut self, token: ElixirTokenKind) {
        self.token_mask.insert(token);
    }

    /// Mark the previously emitted token as immediately followed by whitespace, comment, or EOF.
    #[inline]
    pub(crate) fn mark_prev_followed_by_space(&mut self) {
        if let Some(prev) = self.out.tokens.last_mut() {
            prev.flags.set(ElixirLexFlags(TOK_FLAG_FOLLOWED_BY_SPACE));
        }
    }

    /// Append one token with pending adjacency flags into `self.out.tokens`.
    #[inline]
    pub(crate) fn push_token(
        &mut self,
        start: ExBytePos,
        end: ExBytePos,
        kind: ElixirLexKind,
        extra_flags: ElixirLexFlags,
    ) -> Result<(), ParseError> {
        let mut flags = extra_flags;
        if self.pending_space == ElixirFlag::Yes {
            flags.set(ElixirLexFlags(TOK_FLAG_PRECEDED_BY_SPACE));
            self.mark_prev_followed_by_space();
        }
        if self.pending_newline == ElixirFlag::Yes {
            flags.set(ElixirLexFlags(TOK_FLAG_PRECEDED_BY_NEWLINE));
            self.mark_prev_followed_by_space();
        }
        self.pending_space = ElixirFlag::No;
        self.pending_newline = ElixirFlag::No;
        let start_off = ryo_parser::checked_offset(start.0)?;
        let end_off = ryo_parser::checked_offset(end.0)?;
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
        self.pos = start.add_one();
        self.mark_token(tok);
        self.push_token(start, self.pos, kind, ElixirLexFlags::EMPTY)
    }
}
