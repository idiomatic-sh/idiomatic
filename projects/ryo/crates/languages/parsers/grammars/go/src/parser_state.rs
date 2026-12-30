//! Iterative Go 1.24 parser state and draft arena helpers.

use crate::constants::{
    GO_EMPTY_STR, GO_ERR_MISSING_NODE, GO_ERR_UNEXPECTED_TOK, STR_FLAG_ESCAPED,
};
use crate::parser_frames::GoParseFrame;
use crate::parser_stmt_frames::GoSwitchGuardCtx;
#[cfg(test)]
use crate::schema::LookaheadSteps;
use crate::schema::{
    ExprNest, GoBytePos, GoDraftNodeId, GoDraftSpan, GoLexFlags, GoMatchDelim, GoSourceBytes,
    GoSourceSlice, GoSyntaxMsg, GoTokPos,
};
use crate::syntax::{GoField, GoFlag, GoNodeKind};
use crate::tokens::{GoLexKind, GoLexToken, GoOperator, GoTokenKind};
use ryo_parser::{DraftTreeArena, NO_NODE, NodeIndex, ParseError, SourceOffset, SourceSpan};

/// Whether draft AST arena operations have preserved every structural invariant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GoDraftInvariant {
    /// Every node allocation and child/parent link succeeded within bounds.
    Valid,
    /// An index overflow or missing draft record occurred and must fail loudly.
    Violated,
}

/// Convert a [`SourceOffset`] byte offset into a [`GoBytePos`] without lossy `.unwrap_or*`.
#[inline]
pub(crate) fn offset_to_byte_pos(offset: SourceOffset) -> GoBytePos {
    match usize::try_from(u32::from(offset)) {
        Ok(wide) => GoBytePos(wide),
        Err(_) => GoBytePos(usize::MAX),
    }
}

/// Convert a [`GoMatchDelim`] token index into a [`GoTokPos`] without lossy `.unwrap_or*`.
#[inline]
fn delim_to_tok_pos(delim: GoMatchDelim) -> GoTokPos {
    match usize::try_from(delim.0) {
        Ok(wide) => GoTokPos(wide),
        Err(_) => GoTokPos(usize::MAX),
    }
}

/// Compute end byte offset of one Go escape sequence starting at `\` at `pos` inside `bytes[..limit]`.
fn escape_len(bytes: GoSourceBytes<'_>, pos: GoBytePos, limit: GoBytePos) -> GoBytePos {
    let next = pos.add_one();
    let len = match bytes.0.get(next.0).copied() {
        Some(b'x' | b'0'..=b'7') => 4_usize,
        Some(b'u') => 6_usize,
        Some(b'U') => 10_usize,
        Some(_) => 2_usize,
        None => 1_usize,
    };
    GoBytePos(pos.add(GoBytePos(len)).0.min(limit.0))
}

/// Iterative Go 1.24 parser state writing directly into reusable draft node storage.
pub(crate) struct GoParserState<'src, 'buf> {
    /// Borrowed full UTF-8 source text (all offsets are directly in `source` byte coordinates).
    pub(crate) source: GoSourceSlice<'src>,
    /// Validated source byte length (`<= u32::MAX`).
    pub(crate) src_len: SourceOffset,
    /// Borrowed pre-lexed Go token stream ending with `GoLexKind::Eof`.
    pub(crate) tokens: &'buf [GoLexToken],
    /// Precomputed O(1) bidirectional matching delimiter indices (`open <-> close`).
    pub(crate) matching_delim: &'buf [GoMatchDelim],
    /// Current cursor index inside `tokens`.
    pub(crate) pos: GoTokPos,
    /// Reusable shared linked draft AST node arena.
    pub(crate) draft: &'buf mut DraftTreeArena<GoNodeKind, GoField, GoOperator>,
    /// Reusable explicit iterative continuation stack.
    pub(crate) frames: &'buf mut Vec<GoParseFrame>,
    /// Reusable explicit completed-node result stack.
    pub(crate) values: &'buf mut Vec<GoDraftNodeId>,
    /// Expression nesting depth (`< 0` suppresses `T{...}` composite literals in control headers).
    pub(crate) xnest: ExprNest,
    /// Whether `.(type)` stops postfix parsing inside a type-switch guard.
    pub(crate) guard_ctx: GoSwitchGuardCtx,
    /// Sticky structural invariant tracker failing loudly on any draft corruption or overflow.
    pub(crate) draft_invariant: GoDraftInvariant,
    /// Test-only counter of lookahead token inspections proving linear O(D) delimiter work.
    #[cfg(test)]
    pub(crate) lookahead_steps: LookaheadSteps,
}

impl<'src> GoParserState<'src, '_> {
    /// Record one lookahead token inspection under unit tests.
    #[cfg(test)]
    #[inline]
    pub(crate) fn note_lookahead_step(&mut self) {
        self.lookahead_steps = LookaheadSteps(self.lookahead_steps.0.saturating_add(1_usize));
    }

    /// Look up the [`GoLexKind`] at token index `idx`, returning [`GoLexKind::Eof`] past end.
    #[inline]
    pub(crate) fn token_kind_at(&self, idx: GoTokPos) -> GoLexKind {
        match self.tokens.get(idx.0) {
            Some(&tok) => tok.kind,
            None => GoLexKind::Eof,
        }
    }

    /// Look up [`GoDraftSpan`] for draft node `idx` without fabricating sentinels.
    #[inline]
    pub(crate) fn draft_span(&self, idx: GoDraftNodeId) -> GoDraftSpan {
        match NodeIndex::try_from(idx.0).and_then(|node_idx| self.draft.span(node_idx)) {
            Ok(span) => GoDraftSpan {
                start: span.start,
                end: span.end,
            },
            Err(_) => GoDraftSpan {
                start: SourceOffset::ZERO,
                end: SourceOffset::ZERO,
            },
        }
    }

    /// Look up the inclusive start byte offset for draft node `idx`, defaulting to `fallback` if absent.
    #[inline]
    pub(crate) fn draft_start_or(
        &self,
        idx: GoDraftNodeId,
        fallback: SourceOffset,
    ) -> SourceOffset {
        match NodeIndex::try_from(idx.0).and_then(|node_idx| self.draft.span(node_idx)) {
            Ok(span) => span.start,
            Err(_) => fallback,
        }
    }

    /// Look up the exclusive end byte offset for draft node `idx`, defaulting to `fallback` if absent.
    #[inline]
    pub(crate) fn draft_end_or(&self, idx: GoDraftNodeId, fallback: SourceOffset) -> SourceOffset {
        match NodeIndex::try_from(idx.0).and_then(|node_idx| self.draft.span(node_idx)) {
            Ok(span) => span.end,
            Err(_) => fallback,
        }
    }

    /// Peek the current lexical token (returns synthetic EOF token if past end).
    #[inline]
    pub(crate) fn cur(&self) -> GoLexToken {
        if let Some(&tok) = self.tokens.get(self.pos.0) {
            tok
        } else {
            GoLexToken {
                start: self.src_len,
                end: self.src_len,
                kind: GoLexKind::Eof,
                flags: GoLexFlags::EMPTY,
            }
        }
    }

    /// Peek the token `offset` positions ahead of `self.pos`.
    #[inline]
    pub(crate) fn peek(&self, offset: GoTokPos) -> GoLexToken {
        if let Some(&tok) = self.tokens.get(self.pos.add(offset).0) {
            tok
        } else {
            GoLexToken {
                start: self.src_len,
                end: self.src_len,
                kind: GoLexKind::Eof,
                flags: GoLexFlags::EMPTY,
            }
        }
    }

    /// Advance past and return the current token.
    #[inline]
    pub(crate) fn bump(&mut self) -> GoLexToken {
        let tok = self.cur();
        if self.pos.0 < self.tokens.len() {
            self.pos = self.pos.add_one();
        }
        tok
    }

    /// Advance `self.pos` by one token when the token itself is not needed.
    #[inline]
    pub(crate) fn advance(&mut self) {
        self.pos = self.pos.add_one();
    }

    /// Borrow source text covered by `tok`.
    #[inline]
    pub(crate) fn tok_text(&self, tok: GoLexToken) -> GoSourceSlice<'src> {
        let Some(text) = self
            .source
            .0
            .get(offset_to_byte_pos(tok.start).0..offset_to_byte_pos(tok.end).0)
        else {
            return GoSourceSlice(GO_EMPTY_STR);
        };
        GoSourceSlice(text)
    }

    /// Build a [`ParseError::Syntax`] diagnostic at the current token.
    #[inline]
    pub(crate) fn err_here(&self, message: GoSyntaxMsg) -> ParseError {
        let tok = self.cur();
        ParseError::Syntax {
            start: u32::from(tok.start),
            end: u32::from(tok.end),
            message: message.0,
        }
    }

    /// Expect and consume `expected`, returning its [`GoLexToken`] or a diagnostic error.
    #[inline]
    pub(crate) fn expect(&mut self, expected: GoLexKind) -> Result<GoLexToken, ParseError> {
        let tok = self.cur();
        if tok.kind == expected {
            self.pos = self.pos.add_one();
            Ok(tok)
        } else {
            Err(self.err_here(GoSyntaxMsg(GO_ERR_UNEXPECTED_TOK)))
        }
    }

    /// Expect and consume `expected` when its token span is not needed.
    #[inline]
    pub(crate) fn expect_kind(&mut self, expected: GoLexKind) -> Result<(), ParseError> {
        if self.cur().kind == expected {
            self.pos = self.pos.add_one();
            Ok(())
        } else {
            Err(self.err_here(GoSyntaxMsg(GO_ERR_UNEXPECTED_TOK)))
        }
    }

    /// Consume a single `Semi` or `AsiSemi` if present.
    #[inline]
    pub(crate) fn eat_semi(&mut self) -> GoFlag {
        if matches!(self.cur().kind, GoLexKind::Semi | GoLexKind::AsiSemi) {
            self.pos = self.pos.add_one();
            GoFlag::Yes
        } else {
            GoFlag::No
        }
    }

    /// Skip any consecutive synthetic `AsiSemi` tokens.
    #[inline]
    pub(crate) fn skip_asi_semis(&mut self) {
        while self.cur().kind == GoLexKind::AsiSemi {
            self.pos = self.pos.add_one();
        }
    }

    /// Allocate one new draft AST node and return its checked non-sentinel index.
    #[inline]
    pub(crate) fn alloc_node(
        &mut self,
        kind: GoNodeKind,
        start: SourceOffset,
        end: SourceOffset,
    ) -> GoDraftNodeId {
        if let Ok(idx) = self.draft.alloc(
            kind,
            GoField::None,
            SourceSpan::new(start, end),
            GoOperator::None,
        ) {
            GoDraftNodeId(u32::from(idx))
        } else {
            self.draft_invariant = GoDraftInvariant::Violated;
            GoDraftNodeId::NONE
        }
    }

    /// Append `child` as the next child of `parent` with structural `field`, returning the new `last_child`.
    #[inline]
    pub(crate) fn append_child(
        &mut self,
        parent: GoDraftNodeId,
        last_child: GoDraftNodeId,
        child: GoDraftNodeId,
        field: GoField,
    ) -> GoDraftNodeId {
        let (Ok(parent_idx), Ok(child_idx)) =
            (NodeIndex::try_from(parent.0), NodeIndex::try_from(child.0))
        else {
            self.draft_invariant = GoDraftInvariant::Violated;
            return child;
        };
        debug_assert_eq!(
            self.draft
                .get(parent_idx)
                .map(|node| u32::from(node.last_child())),
            Ok(last_child.0),
            "tracked last_child must agree with DraftTreeArena tail"
        );
        if self
            .draft
            .append_child_with_field(parent_idx, child_idx, field)
            .is_err()
        {
            self.draft_invariant = GoDraftInvariant::Violated;
        }
        child
    }

    /// Append `child` as the final child of `parent` when its trailing handle is not needed again.
    #[inline]
    pub(crate) fn append_final_child(
        &mut self,
        parent: GoDraftNodeId,
        last_child: GoDraftNodeId,
        child: GoDraftNodeId,
        field: GoField,
    ) {
        let appended = self.append_child(parent, last_child, child, field);
        debug_assert_eq!(
            appended, child,
            "append_child must return the newly appended child index"
        );
    }

    /// Set the operator token tag on draft node `idx`.
    #[inline]
    pub(crate) fn set_op(&mut self, idx: GoDraftNodeId, op: GoTokenKind) {
        if let Ok(node_idx) = NodeIndex::try_from(idx.0)
            && let Ok(node) = self.draft.get_mut(node_idx)
        {
            node.set_meta(GoOperator::Token(op));
        } else {
            self.draft_invariant = GoDraftInvariant::Violated;
        }
    }

    /// Set the operator enum directly on draft node `idx`.
    #[inline]
    pub(crate) fn set_operator(&mut self, idx: GoDraftNodeId, op: GoOperator) {
        if let Ok(node_idx) = NodeIndex::try_from(idx.0)
            && let Ok(node) = self.draft.get_mut(node_idx)
        {
            node.set_meta(op);
        } else {
            self.draft_invariant = GoDraftInvariant::Violated;
        }
    }

    /// Set the exclusive end byte offset on draft node `idx`.
    #[inline]
    pub(crate) fn set_end(&mut self, idx: GoDraftNodeId, end: SourceOffset) {
        if let Ok(node_idx) = NodeIndex::try_from(idx.0)
            && let Ok(node) = self.draft.get_mut(node_idx)
        {
            node.set_end(end);
        } else {
            self.draft_invariant = GoDraftInvariant::Violated;
        }
    }

    /// Pop one completed draft node index from `self.values`.
    #[inline]
    pub(crate) fn pop_val(&mut self) -> Result<GoDraftNodeId, ParseError> {
        self.values
            .pop()
            .ok_or_else(|| self.err_here(GoSyntaxMsg(GO_ERR_MISSING_NODE)))
    }

    /// Emit a `RawStringLiteral` or `InterpretedStringLiteral` with its exact content/escape children.
    pub(crate) fn emit_string_literal(&mut self, tok: GoLexToken) -> GoDraftNodeId {
        let tok_start = tok.start;
        let tok_end = tok.end;
        let inner_start = SourceOffset::from(u32::from(tok_start).saturating_add(1_u32));
        let inner_end = SourceOffset::from(
            u32::from(tok_end)
                .saturating_sub(1_u32)
                .max(u32::from(inner_start)),
        );
        if tok.kind == GoLexKind::RawStringLit {
            let node = self.alloc_node(GoNodeKind::RawStringLiteral, tok_start, tok_end);
            if inner_end > inner_start {
                let content =
                    self.alloc_node(GoNodeKind::RawStringLiteralContent, inner_start, inner_end);
                self.append_final_child(node, GoDraftNodeId::NONE, content, GoField::None);
                self.set_end(node, tok_end);
            }
            return node;
        }
        let node = self.alloc_node(GoNodeKind::InterpretedStringLiteral, tok_start, tok_end);
        if inner_end <= inner_start {
            return node;
        }
        let mut last = GoDraftNodeId::NONE;
        if tok.flags.has_any(GoLexFlags(STR_FLAG_ESCAPED)) == GoFlag::No {
            let content = self.alloc_node(
                GoNodeKind::InterpretedStringLiteralContent,
                inner_start,
                inner_end,
            );
            self.append_final_child(node, last, content, GoField::None);
            self.set_end(node, tok_end);
            return node;
        }
        let bytes = GoSourceBytes(self.source.0.as_bytes());
        let mut scan = offset_to_byte_pos(inner_start);
        let limit = offset_to_byte_pos(inner_end);
        let mut chunk_start = scan;
        while scan.0 < limit.0 {
            if bytes.0.get(scan.0) == Some(&b'\\') {
                if scan.0 > chunk_start.0 {
                    let (Ok(cstart), Ok(cend)) = (
                        ryo_parser::checked_offset(chunk_start.0),
                        ryo_parser::checked_offset(scan.0),
                    ) else {
                        self.draft_invariant = GoDraftInvariant::Violated;
                        return node;
                    };
                    let content =
                        self.alloc_node(GoNodeKind::InterpretedStringLiteralContent, cstart, cend);
                    last = self.append_child(node, last, content, GoField::None);
                }
                let esc_end = escape_len(bytes, scan, limit);
                let (Ok(estart), Ok(eend)) = (
                    ryo_parser::checked_offset(scan.0),
                    ryo_parser::checked_offset(esc_end.0),
                ) else {
                    self.draft_invariant = GoDraftInvariant::Violated;
                    return node;
                };
                let esc = self.alloc_node(GoNodeKind::EscapeSequence, estart, eend);
                last = self.append_child(node, last, esc, GoField::None);
                scan = esc_end;
                chunk_start = scan;
            } else {
                scan = scan.add_one();
            }
        }
        if limit.0 > chunk_start.0 {
            let (Ok(cstart), Ok(cend)) = (
                ryo_parser::checked_offset(chunk_start.0),
                ryo_parser::checked_offset(limit.0),
            ) else {
                self.draft_invariant = GoDraftInvariant::Violated;
                return node;
            };
            let content =
                self.alloc_node(GoNodeKind::InterpretedStringLiteralContent, cstart, cend);
            self.append_final_child(node, last, content, GoField::None);
        }
        self.set_end(node, tok_end);
        node
    }

    /// Look up the matching delimiter index (`open <-> close`) in O(1) from precomputed `matching_delim`.
    #[inline]
    pub(crate) fn find_matching_delim(&mut self, delim_idx: GoTokPos) -> GoTokPos {
        #[cfg(test)]
        self.note_lookahead_step();
        let Some(&paired) = self.matching_delim.get(delim_idx.0) else {
            return GoTokPos(self.tokens.len());
        };
        if paired.0 == NO_NODE {
            GoTokPos(self.tokens.len())
        } else {
            delim_to_tok_pos(paired)
        }
    }
}
