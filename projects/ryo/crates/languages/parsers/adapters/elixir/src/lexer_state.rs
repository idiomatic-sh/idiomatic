//! Core Elixir lexer state, mode stack, output buffers, and primitive token emission helpers.

use crate::constants::{
    TOK_FLAG_FOLLOWED_BY_SPACE, TOK_FLAG_PRECEDED_BY_NEWLINE, TOK_FLAG_PRECEDED_BY_SPACE,
};
use crate::schema::{
    BindingPower, BraceDepth, DraftCallFlags, ExAsciiByte, ExBytePos, ExDraftNodeId, ExMatchDelim,
    ExSourceBytes, ExSourceSlice, ExSyntaxMsg, ExTokPos, LexFlags,
};
use crate::syntax::{CommentSpan, LexFlag};
use crate::tokens::{LexKind, LexToken, Mask, Token};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::{NO_NODE, SourceOffset};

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
        usize::try_from(self.0)
            .map(ExTokPos)
            .map_err(|_| ParseError::SourceTooLarge {
                byte_len: usize::MAX,
            })
    }
}

impl BraceDepth {
    /// Zero nested braces inside an interpolation.
    pub(crate) const ZERO: Self = Self(0_u32);
}

impl LexFlags {
    /// Empty flag bitmask (`0`).
    pub const EMPTY: Self = Self(0_u8);

    /// Return whether any bit in `mask` is set in `self`.
    #[inline]
    pub(crate) const fn has_any(self, mask: Self) -> LexFlag {
        if (self.0 & mask.0) != 0_u8 {
            LexFlag::Yes
        } else {
            LexFlag::No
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
    pub(crate) const fn has_any(self, mask: Self) -> LexFlag {
        if (self.0 & mask.0) != 0_u8 {
            LexFlag::Yes
        } else {
            LexFlag::No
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
    pub(crate) allow_interp: LexFlag,
    /// Full-source byte offset of the opening delimiter for unclosed-literal diagnostics.
    pub(crate) open_start: SourceOffset,
    /// Full-source exclusive end offset of the opening delimiter.
    pub(crate) open_end: SourceOffset,
    /// Raised when the scanner is currently at the start of a line (for heredoc closing).
    pub(crate) at_line_start: LexFlag,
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

/// Output buffers owned by [`crate::Storage`] and populated during single-pass lexing.
pub(crate) struct ElixirLexOutputs<'buf> {
    /// Output token vector populated in byte order, ending with `LexKind::Eof`.
    pub(crate) tokens: &'buf mut Vec<LexToken>,
    /// Output `#` comment spans in byte order.
    pub(crate) comments: &'buf mut Vec<CommentSpan>,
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
    pub(crate) token_mask: Mask,
    /// Raised once any whitespace trivia byte is skipped during lexing.
    pub(crate) has_whitespace: LexFlag,
    /// Pending horizontal whitespace/comment flag for the next emitted token.
    pub(crate) pending_space: LexFlag,
    /// Pending newline flag for the next emitted token.
    pub(crate) pending_newline: LexFlag,
}

/// Build a checked full-source syntax error at `start..end`.
pub(crate) fn syntax_err(start: ExBytePos, end: ExBytePos, message: ExSyntaxMsg) -> ParseError {
    let Ok(s_off) = SourceOffset::try_from(start.0) else {
        return ParseError::SourceTooLarge { byte_len: start.0 };
    };
    let Ok(e_off) = SourceOffset::try_from(end.0) else {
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
pub(crate) fn has_keyword_colon(bytes: ExSourceBytes<'_>, pos: ExBytePos) -> LexFlag {
    if bytes.0.get(pos.0) != Some(&b':') {
        return LexFlag::No;
    }
    match bytes.0.get(pos.0.saturating_add(1_usize)) {
        Some(b' ' | b'\t' | b'\r' | b'\n' | 0x0B_u8 | 0x0C_u8) => LexFlag::Yes,
        Some(_) | None => LexFlag::No,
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
    pub(crate) fn mark_token(&mut self, token: Token) {
        self.token_mask.insert(token);
    }

    /// Mark the previously emitted token as immediately followed by whitespace, comment, or EOF.
    #[inline]
    pub(crate) fn mark_prev_followed_by_space(&mut self) {
        if let Some(prev) = self.out.tokens.last_mut() {
            prev.flags.set(LexFlags(TOK_FLAG_FOLLOWED_BY_SPACE));
        }
    }

    /// Append one token with pending adjacency flags into `self.out.tokens`.
    #[inline]
    pub(crate) fn push_token(
        &mut self,
        start: ExBytePos,
        end: ExBytePos,
        kind: LexKind,
        extra_flags: LexFlags,
    ) -> Result<(), ParseError> {
        let mut flags = extra_flags;
        if self.pending_space == LexFlag::Yes {
            flags.set(LexFlags(TOK_FLAG_PRECEDED_BY_SPACE));
            self.mark_prev_followed_by_space();
        }
        if self.pending_newline == LexFlag::Yes {
            flags.set(LexFlags(TOK_FLAG_PRECEDED_BY_NEWLINE));
            self.mark_prev_followed_by_space();
        }
        self.pending_space = LexFlag::No;
        self.pending_newline = LexFlag::No;
        let start_off = SourceOffset::try_from(start.0)?;
        let end_off = SourceOffset::try_from(end.0)?;
        self.out.tokens.push(LexToken {
            start: start_off,
            end: end_off,
            kind,
            flags,
        });
        Ok(())
    }

    /// Emit a single-byte delimiter token and advance `self.pos`.
    #[inline]
    pub(crate) fn emit_single(&mut self, kind: LexKind, tok: Token) -> Result<(), ParseError> {
        let start = self.pos;
        self.pos = start.add_one();
        self.mark_token(tok);
        self.push_token(start, self.pos, kind, LexFlags::EMPTY)
    }
}
