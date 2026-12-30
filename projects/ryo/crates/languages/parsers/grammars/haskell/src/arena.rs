//! Thin checked wrappers over `ryo_parser::DraftTreeArena`, scratch buffers, and leaf token recording for Haskell.

use crate::constants::{
    COMMENTS_RETAIN_CAP, DRAFT_RETAIN_CAP, FRAMES_RETAIN_CAP, LAYOUT_RETAIN_CAP, TOKENS_RETAIN_CAP,
};
use crate::fields::{HaskellCommentSpan, HaskellField};
use crate::frames::HsParseFrame;
use crate::lex_tokens::{HaskellLexKind, HaskellLexToken, HsLayoutEntry};
use crate::schema::{
    ColWidth, HaskellLexFlags, HsBytePos, HsDraftNodeId, HsDraftSpan, HsPairedDelim, HsTokPos,
    NestDepth, VisualCol,
};
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use crate::tokens::{HaskellTokenKind, HaskellTokenMask};
use ryo_parser::{
    ArenaDraftNode, BufferCapacity, DraftTreeArena, NO_NODE, NodeIndex, ParseError, SourceOffset,
    SourceSpan,
};

impl HsDraftNodeId {
    /// Sentinel representing an absent draft node link.
    pub(crate) const NONE: Self = Self(NO_NODE);
}

impl HsBytePos {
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

    /// Saturating backward byte retreat.
    #[inline]
    pub(crate) const fn sub(self, delta: Self) -> Self {
        Self(self.0.saturating_sub(delta.0))
    }
}

impl HsTokPos {
    /// Zero token index.
    pub(crate) const ZERO: Self = Self(0_usize);

    /// Advance by 1 token.
    #[inline]
    pub(crate) const fn add_one(self) -> Self {
        Self(self.0.saturating_add(1_usize))
    }

    /// Advance by 2 tokens.
    #[inline]
    pub(crate) const fn add_two(self) -> Self {
        Self(self.0.saturating_add(2_usize))
    }

    /// Advance by 3 tokens.
    #[inline]
    pub(crate) const fn add_three(self) -> Self {
        Self(self.0.saturating_add(3_usize))
    }

    /// Saturating forward token advance.
    #[inline]
    pub(crate) const fn add(self, delta: Self) -> Self {
        Self(self.0.saturating_add(delta.0))
    }
}

impl HsPairedDelim {
    /// Sentinel representing an unpaired delimiter token.
    pub(crate) const NONE: Self = Self(NO_NODE);
}

impl VisualCol {
    /// Zero / inactive column sentinel (`0`).
    pub const ZERO: Self = Self(0_u32);

    /// First column on a source line (`1`).
    pub const FIRST: Self = Self(1_u32);

    /// Advance by 1 visual column.
    #[inline]
    pub(crate) const fn add_one(self) -> Self {
        Self(self.0.saturating_add(1_u32))
    }

    /// Advance by 2 visual columns.
    #[inline]
    pub(crate) const fn add_two(self) -> Self {
        Self(self.0.saturating_add(2_u32))
    }

    /// Advance by 3 visual columns.
    #[inline]
    pub(crate) const fn add_three(self) -> Self {
        Self(self.0.saturating_add(3_u32))
    }

    /// Saturating column advance.
    #[inline]
    pub(crate) const fn add(self, delta: Self) -> Self {
        Self(self.0.saturating_add(delta.0))
    }
}

impl HaskellLexFlags {
    /// Empty lexical flag mask (`0`).
    pub const EMPTY: Self = Self(0_u8);

    /// Return whether any bit in `mask` is set.
    #[inline]
    pub(crate) const fn has_any(self, mask: Self) -> HaskellFlag {
        if (self.0 & mask.0) != 0_u8 {
            HaskellFlag::Yes
        } else {
            HaskellFlag::No
        }
    }

    /// Combine two lexical flag bitmasks with bitwise OR.
    #[inline]
    pub(crate) const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl NestDepth {
    /// Zero nesting depth (`0`).
    pub(crate) const ZERO: Self = Self(0_u32);

    /// Nesting depth `1`.
    pub(crate) const ONE: Self = Self(1_u32);

    /// Increment depth with saturation.
    #[inline]
    pub(crate) const fn inc(self) -> Self {
        Self(self.0.saturating_add(1_u32))
    }

    /// Decrement depth with saturation.
    #[inline]
    pub(crate) const fn dec(self) -> Self {
        Self(self.0.saturating_sub(1_u32))
    }
}

/// One entry on the O(N) delimiter-matching stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DelimStackEntry {
    /// Token index of the opening delimiter (`(`, `[`, `{`, or `(#`).
    pub(crate) open_idx: HsTokPos,
    /// Matching closing delimiter token kind.
    pub(crate) expected_close: HaskellLexKind,
}

/// Reusable non-role scratch buffers owned by [`crate::HaskellParserStorage`].
#[derive(Debug)]
pub(crate) struct HsScratch {
    /// Pre-lexed Haskell token stream ending with `HaskellLexKind::Eof`.
    pub(crate) tokens: Vec<HaskellLexToken>,
    /// Captured comments, haddock comments, pragmas, and CPP directives in source byte order.
    pub(crate) comment_spans: Vec<HaskellCommentSpan>,
    /// Precomputed O(1) bidirectional matching delimiter index table (`open <-> close`).
    pub(crate) matching_delim: Vec<HsPairedDelim>,
    /// Reusable shared linked draft AST arena (owns draft nodes + flattener/span stacks).
    pub(crate) draft: DraftTreeArena<HaskellNodeKind, HaskellField>,
    /// Reusable explicit iterative continuation stack.
    pub(crate) frames: Vec<HsParseFrame>,
    /// Reusable explicit offside-rule / explicit-brace layout stack.
    pub(crate) layout: Vec<HsLayoutEntry>,
    /// Reusable explicit delimiter-matching stack.
    pub(crate) delim_stack: Vec<DelimStackEntry>,
}

impl HsScratch {
    /// Construct empty scratch buffers with zero initial heap allocations.
    pub(crate) const fn empty() -> Self {
        Self {
            tokens: Vec::new(),
            comment_spans: Vec::new(),
            matching_delim: Vec::new(),
            draft: DraftTreeArena::empty(),
            frames: Vec::new(),
            layout: Vec::new(),
            delim_stack: Vec::new(),
        }
    }

    /// Release oversized temporary parse-only scratch buffers immediately after flattening.
    pub(crate) fn release_parse_scratch(&mut self) {
        self.draft.release_scratch(
            BufferCapacity::from(DRAFT_RETAIN_CAP),
            BufferCapacity::from(FRAMES_RETAIN_CAP),
        );
        self.matching_delim.clear();
        if self.matching_delim.capacity() > TOKENS_RETAIN_CAP {
            self.matching_delim.shrink_to(TOKENS_RETAIN_CAP);
        }
        self.frames.clear();
        if self.frames.capacity() > FRAMES_RETAIN_CAP {
            self.frames.shrink_to(FRAMES_RETAIN_CAP);
        }
        self.layout.clear();
        if self.layout.capacity() > LAYOUT_RETAIN_CAP {
            self.layout.shrink_to(LAYOUT_RETAIN_CAP);
        }
        self.delim_stack.clear();
        if self.delim_stack.capacity() > FRAMES_RETAIN_CAP {
            self.delim_stack.shrink_to(FRAMES_RETAIN_CAP);
        }
    }

    /// Reset all reusable buffers to bounded retained capacities.
    pub(crate) fn reset_all(&mut self) {
        self.tokens.clear();
        if self.tokens.capacity() > TOKENS_RETAIN_CAP {
            self.tokens.shrink_to(TOKENS_RETAIN_CAP);
        }
        self.comment_spans.clear();
        if self.comment_spans.capacity() > COMMENTS_RETAIN_CAP {
            self.comment_spans.shrink_to(COMMENTS_RETAIN_CAP);
        }
        self.release_parse_scratch();
    }

    /// Precompute bidirectional matching delimiter indices (`open <-> close`) in one O(N) stack pass.
    pub(crate) fn compute_matching_delims(&mut self) -> Result<(), ParseError> {
        let token_count = self.tokens.len();
        self.matching_delim.clear();
        if self.matching_delim.capacity() > TOKENS_RETAIN_CAP && token_count <= TOKENS_RETAIN_CAP {
            self.matching_delim.shrink_to(TOKENS_RETAIN_CAP);
        }
        if self.matching_delim.capacity() < token_count {
            self.matching_delim
                .reserve(token_count.saturating_sub(self.matching_delim.len()));
        }
        self.matching_delim.resize(token_count, HsPairedDelim::NONE);
        self.delim_stack.clear();
        for (idx, tok) in self.tokens.iter().enumerate() {
            let expected_close = if tok.kind == HaskellLexKind::LParen {
                HaskellLexKind::RParen
            } else if tok.kind == HaskellLexKind::LBracket {
                HaskellLexKind::RBracket
            } else if tok.kind == HaskellLexKind::LBrace {
                HaskellLexKind::RBrace
            } else if tok.kind == HaskellLexKind::LUnboxed {
                HaskellLexKind::RUnboxed
            } else if matches!(
                tok.kind,
                HaskellLexKind::RParen
                    | HaskellLexKind::RBracket
                    | HaskellLexKind::RBrace
                    | HaskellLexKind::RUnboxed
            ) {
                if let Some(&entry) = self.delim_stack.last()
                    && entry.expected_close == tok.kind
                {
                    match self.delim_stack.pop() {
                        Some(_) | None => {}
                    }
                    let open_u32 = u32::from(ryo_parser::checked_node_index(entry.open_idx.0)?);
                    let close_u32 = u32::from(ryo_parser::checked_node_index(idx)?);
                    if let Some(slot) = self.matching_delim.get_mut(entry.open_idx.0) {
                        *slot = HsPairedDelim(close_u32);
                    }
                    if let Some(slot) = self.matching_delim.get_mut(idx) {
                        *slot = HsPairedDelim(open_u32);
                    }
                }
                continue;
            } else {
                continue;
            };
            self.delim_stack.push(DelimStackEntry {
                open_idx: HsTokPos(idx),
                expected_close,
            });
        }
        self.delim_stack.clear();
        if self.delim_stack.capacity() > FRAMES_RETAIN_CAP {
            self.delim_stack.shrink_to(FRAMES_RETAIN_CAP);
        }
        Ok(())
    }
}

/// Convert a [`SourceOffset`] into a [`HsBytePos`] without lossy fallbacks or `as`.
#[inline]
pub(crate) fn offset_to_byte_pos(offset: SourceOffset) -> HsBytePos {
    let raw = u32::from(offset);
    match usize::try_from(raw) {
        Ok(wide) => HsBytePos(wide),
        Err(_) => unreachable!("Haskell u32 offset {raw} does not fit in usize"),
    }
}

/// Convert a [`HsPairedDelim`] token index into a [`HsTokPos`] without lossy fallbacks or `as`.
#[inline]
pub(crate) fn delim_to_tok_pos(delim: HsPairedDelim) -> HsTokPos {
    match usize::try_from(delim.0) {
        Ok(wide) => HsTokPos(wide),
        Err(_) => unreachable!(
            "Haskell u32 delimiter index {} does not fit in usize",
            delim.0
        ),
    }
}

/// Convert a [`HsBytePos`] into a checked [`SourceOffset`].
#[inline]
pub(crate) fn checked_source_offset(pos: HsBytePos) -> Result<SourceOffset, ParseError> {
    ryo_parser::checked_offset(pos.0)
}

/// Convert a byte width into a checked [`ColWidth`].
#[inline]
pub(crate) fn checked_col_width(width: HsBytePos) -> Result<ColWidth, ParseError> {
    match u32::try_from(width.0) {
        Ok(narrow) => Ok(ColWidth(narrow)),
        Err(_) => Err(ParseError::SourceTooLarge { byte_len: width.0 }),
    }
}

/// Allocate one draft node in `draft`, returning its checked [`HsDraftNodeId`].
#[inline]
pub(crate) fn alloc_draft(
    draft: &mut DraftTreeArena<HaskellNodeKind, HaskellField>,
    kind: HaskellNodeKind,
    field: HaskellField,
    start: SourceOffset,
    end: SourceOffset,
) -> Result<HsDraftNodeId, ParseError> {
    let idx = draft.alloc(kind, field, SourceSpan::new(start, end), ())?;
    Ok(HsDraftNodeId(u32::from(idx)))
}

/// Checked immutable lookup of `draft[idx]`, failing loudly on out-of-bounds indices.
#[inline]
pub(crate) fn draft_node(
    draft: &DraftTreeArena<HaskellNodeKind, HaskellField>,
    idx: HsDraftNodeId,
) -> Result<&ArenaDraftNode<HaskellNodeKind, HaskellField>, ParseError> {
    draft.get(NodeIndex::try_from(idx.0)?)
}

/// Checked mutable lookup of `draft[idx]`, failing loudly on out-of-bounds indices.
#[inline]
pub(crate) fn draft_node_mut(
    draft: &mut DraftTreeArena<HaskellNodeKind, HaskellField>,
    idx: HsDraftNodeId,
) -> Result<&mut ArenaDraftNode<HaskellNodeKind, HaskellField>, ParseError> {
    draft.get_mut(NodeIndex::try_from(idx.0)?)
}

/// Append `child_idx` to the end of `parent_idx`'s child list in O(1) and expand `parent_idx`'s span.
///
/// # Errors
/// Returns [`ParseError`] if any referenced draft index is out of bounds, `child_idx == parent_idx`,
/// or `child_idx` was already attached to a parent.
#[inline]
pub(crate) fn append_child(
    draft: &mut DraftTreeArena<HaskellNodeKind, HaskellField>,
    parent_idx: HsDraftNodeId,
    child_idx: HsDraftNodeId,
    field: HaskellField,
) -> Result<(), ParseError> {
    draft.append_child_with_field(
        NodeIndex::try_from(parent_idx.0)?,
        NodeIndex::try_from(child_idx.0)?,
        field,
    )
}

/// Update `node_idx`'s inclusive start / exclusive end span to cover `start..end`.
///
/// # Errors
/// Returns [`ParseError`] if `node_idx` is out of bounds.
#[inline]
pub(crate) fn expand_span(
    draft: &mut DraftTreeArena<HaskellNodeKind, HaskellField>,
    node_idx: HsDraftNodeId,
    start: SourceOffset,
    end: SourceOffset,
) -> Result<(), ParseError> {
    draft.expand_span(
        NodeIndex::try_from(node_idx.0)?,
        SourceSpan::new(start, end),
    )
}

/// Extend `node_idx`'s exclusive end offset to at least `end` without moving `start` backwards.
///
/// # Errors
/// Returns [`ParseError`] if `node_idx` is out of bounds.
#[inline]
pub(crate) fn expand_end(
    draft: &mut DraftTreeArena<HaskellNodeKind, HaskellField>,
    node_idx: HsDraftNodeId,
    end: SourceOffset,
) -> Result<(), ParseError> {
    draft.expand_end(NodeIndex::try_from(node_idx.0)?, end)
}

/// Return the checked [`HsDraftSpan`] of `draft[idx]`.
///
/// # Errors
/// Returns [`ParseError`] if `idx` is out of bounds.
#[inline]
pub(crate) fn draft_span(
    draft: &DraftTreeArena<HaskellNodeKind, HaskellField>,
    idx: HsDraftNodeId,
) -> Result<HsDraftSpan, ParseError> {
    let span = draft.span(NodeIndex::try_from(idx.0)?)?;
    Ok(HsDraftSpan {
        start: span.start,
        end: span.end,
    })
}

/// Record the lexical token kind associated with a leaf Haskell AST node, if any.
#[inline]
pub(crate) fn record_leaf_token(kind: HaskellNodeKind, mask: &mut HaskellTokenMask) {
    let tok = if kind == HaskellNodeKind::Pragma {
        HaskellTokenKind::PragmaLex
    } else if matches!(
        kind,
        HaskellNodeKind::Variable
            | HaskellNodeKind::ImplicitVariable
            | HaskellNodeKind::Label
            | HaskellNodeKind::Name
    ) {
        HaskellTokenKind::VariableLex
    } else if kind == HaskellNodeKind::Constructor {
        HaskellTokenKind::ConstructorLex
    } else if kind == HaskellNodeKind::Operator {
        HaskellTokenKind::OperatorLex
    } else if kind == HaskellNodeKind::ConstructorOperator {
        HaskellTokenKind::ConstructorOperatorLex
    } else if kind == HaskellNodeKind::Integer {
        HaskellTokenKind::IntegerLex
    } else if kind == HaskellNodeKind::Float {
        HaskellTokenKind::FloatLex
    } else if kind == HaskellNodeKind::Char {
        HaskellTokenKind::CharLex
    } else if kind == HaskellNodeKind::String {
        HaskellTokenKind::StringLex
    } else if kind == HaskellNodeKind::ModuleId {
        HaskellTokenKind::ModuleIdLex
    } else if kind == HaskellNodeKind::QuasiquoteBody {
        HaskellTokenKind::QuasiquoteBodyLex
    } else {
        return;
    };
    mask.insert(tok);
}
