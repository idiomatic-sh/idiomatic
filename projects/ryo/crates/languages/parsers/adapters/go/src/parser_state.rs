//! Iterative Go 1.24 parser state, draft arena helpers, and top-level frame dispatch loop.

use crate::constants::STR_FLAG_ESCAPED;
use crate::parser_decl;
use crate::parser_expr;
use crate::parser_for;
use crate::parser_frames::{GoParseFrame, GoSwitchGuardCtx};
use crate::parser_params;
use crate::parser_postfix;
use crate::parser_stmt;
use crate::parser_switch;
use crate::parser_types;
use crate::syntax::{GoField, GoFlag, GoNodeKind};
use crate::tokens::{GoLexKind, GoLexToken, GoOperator, GoTokenKind};
use ryo_parser::{
    DraftTreeArena, NO_NODE, NodeIndex, ParseError, SourceOffset, SourceSpan, checked_offset,
};

/// Shared 24-byte-per-node linked draft AST arena specialized for Go nodes, fields, and operators.
pub(crate) type GoDraftArena = DraftTreeArena<GoNodeKind, GoField, GoOperator>;

/// Whether draft AST arena operations have preserved every structural invariant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GoDraftInvariant {
    /// Every node allocation and child/parent link succeeded within bounds.
    Valid,
    /// An index overflow or missing draft record occurred and must fail loudly.
    Violated,
}

/// Convert a `u32` draft node index or byte offset into `usize` without lossy `.unwrap_or*`.
#[inline]
pub(crate) fn draft_idx(raw: u32) -> usize {
    match usize::try_from(raw) {
        Ok(wide) => wide,
        Err(_) => usize::MAX,
    }
}

/// Iterative Go 1.24 parser state writing directly into reusable draft node storage.
pub(crate) struct GoParserState<'src, 'buf> {
    /// Borrowed full UTF-8 source text (all offsets are directly in `source` byte coordinates).
    pub(crate) source: &'src str,
    /// Validated source byte length (`<= u32::MAX`).
    pub(crate) src_len: u32,
    /// Borrowed pre-lexed Go token stream ending with `GoLexKind::Eof`.
    pub(crate) tokens: &'buf [GoLexToken],
    /// Precomputed O(1) bidirectional matching delimiter indices (`open <-> close`).
    pub(crate) matching_delim: &'buf [u32],
    /// Current cursor index inside `tokens`.
    pub(crate) pos: usize,
    /// Reusable shared linked draft AST node arena.
    pub(crate) draft: &'buf mut GoDraftArena,
    /// Reusable explicit iterative continuation stack.
    pub(crate) frames: &'buf mut Vec<GoParseFrame>,
    /// Reusable explicit completed-node result stack.
    pub(crate) values: &'buf mut Vec<u32>,
    /// Expression nesting depth (`< 0` suppresses `T{...}` composite literals in control headers).
    pub(crate) xnest: i32,
    /// Whether `.(type)` stops postfix parsing inside a type-switch guard.
    pub(crate) guard_ctx: GoSwitchGuardCtx,
    /// Sticky structural invariant tracker failing loudly on any draft corruption or overflow.
    pub(crate) draft_invariant: GoDraftInvariant,
    /// Test-only counter of lookahead token inspections proving linear O(D) delimiter work.
    #[cfg(test)]
    pub(crate) lookahead_steps: core::cell::Cell<usize>,
}

impl<'src> GoParserState<'src, '_> {
    /// Record one lookahead token inspection under unit tests.
    #[cfg(test)]
    #[inline]
    pub(crate) fn note_lookahead_step(&self) {
        self.lookahead_steps
            .set(self.lookahead_steps.get().saturating_add(1_usize));
    }

    /// Look up the [`GoLexKind`] at token index `idx`, returning [`GoLexKind::Eof`] past end.
    #[inline]
    pub(crate) fn token_kind_at(&self, idx: usize) -> GoLexKind {
        match self.tokens.get(idx) {
            Some(&tok) => tok.kind,
            None => GoLexKind::Eof,
        }
    }

    /// Look up `(start, end)` byte offsets for draft node `idx` without fabricating sentinels.
    #[inline]
    pub(crate) fn draft_span(&self, idx: u32) -> (u32, u32) {
        match NodeIndex::try_from(idx).and_then(|node_idx| self.draft.span(node_idx)) {
            Ok(span) => (u32::from(span.start), u32::from(span.end)),
            Err(_) => (0_u32, 0_u32),
        }
    }

    /// Look up the inclusive start byte offset for draft node `idx`, defaulting to `fallback` if absent.
    #[inline]
    pub(crate) fn draft_start_or(&self, idx: u32, fallback: u32) -> u32 {
        match NodeIndex::try_from(idx).and_then(|node_idx| self.draft.span(node_idx)) {
            Ok(span) => u32::from(span.start),
            Err(_) => fallback,
        }
    }

    /// Look up the exclusive end byte offset for draft node `idx`, defaulting to `fallback` if absent.
    #[inline]
    pub(crate) fn draft_end_or(&self, idx: u32, fallback: u32) -> u32 {
        match NodeIndex::try_from(idx).and_then(|node_idx| self.draft.span(node_idx)) {
            Ok(span) => u32::from(span.end),
            Err(_) => fallback,
        }
    }

    /// Peek the current lexical token (returns synthetic EOF token if past end).
    #[inline]
    pub(crate) fn cur(&self) -> GoLexToken {
        if let Some(&tok) = self.tokens.get(self.pos) {
            tok
        } else {
            GoLexToken {
                start: SourceOffset::from(self.src_len),
                end: SourceOffset::from(self.src_len),
                kind: GoLexKind::Eof,
                flags: 0_u8,
            }
        }
    }

    /// Peek the token `offset` positions ahead of `self.pos`.
    #[inline]
    pub(crate) fn peek(&self, offset: usize) -> GoLexToken {
        if let Some(&tok) = self.tokens.get(self.pos.saturating_add(offset)) {
            tok
        } else {
            GoLexToken {
                start: SourceOffset::from(self.src_len),
                end: SourceOffset::from(self.src_len),
                kind: GoLexKind::Eof,
                flags: 0_u8,
            }
        }
    }

    /// Advance past and return the current token.
    #[inline]
    pub(crate) fn bump(&mut self) -> GoLexToken {
        let tok = self.cur();
        if self.pos < self.tokens.len() {
            self.pos = self.pos.saturating_add(1_usize);
        }
        tok
    }

    /// Borrow source text covered by `tok`.
    #[inline]
    pub(crate) fn tok_text(&self, tok: GoLexToken) -> &'src str {
        let Some(text) = self
            .source
            .get(draft_idx(u32::from(tok.start))..draft_idx(u32::from(tok.end)))
        else {
            return "";
        };
        text
    }

    /// Build a [`ParseError::Syntax`] diagnostic at the current token.
    #[inline]
    pub(crate) fn err_here(&self, message: &'static str) -> ParseError {
        let tok = self.cur();
        ParseError::Syntax {
            start: u32::from(tok.start),
            end: u32::from(tok.end),
            message,
        }
    }

    /// Expect and consume `expected`, returning its [`GoLexToken`] or a diagnostic error.
    #[inline]
    pub(crate) fn expect(&mut self, expected: GoLexKind) -> Result<GoLexToken, ParseError> {
        let tok = self.cur();
        if tok.kind == expected {
            self.pos = self.pos.saturating_add(1_usize);
            Ok(tok)
        } else {
            Err(self.err_here("unexpected token"))
        }
    }

    /// Expect and consume `expected` when its token span is not needed.
    #[inline]
    pub(crate) fn expect_kind(&mut self, expected: GoLexKind) -> Result<(), ParseError> {
        if self.cur().kind == expected {
            self.pos = self.pos.saturating_add(1_usize);
            Ok(())
        } else {
            Err(self.err_here("unexpected token"))
        }
    }

    /// Consume a single `Semi` or `AsiSemi` if present.
    #[inline]
    pub(crate) fn eat_semi(&mut self) -> GoFlag {
        if matches!(self.cur().kind, GoLexKind::Semi | GoLexKind::AsiSemi) {
            self.pos = self.pos.saturating_add(1_usize);
            GoFlag::Yes
        } else {
            GoFlag::No
        }
    }

    /// Skip any consecutive synthetic `AsiSemi` tokens.
    #[inline]
    pub(crate) fn skip_asi_semis(&mut self) {
        while self.cur().kind == GoLexKind::AsiSemi {
            self.pos = self.pos.saturating_add(1_usize);
        }
    }

    /// Allocate one new draft AST node and return its checked non-sentinel index.
    #[inline]
    pub(crate) fn alloc_node(&mut self, kind: GoNodeKind, start: u32, end: u32) -> u32 {
        if let Ok(idx) = self.draft.alloc(
            kind,
            GoField::None,
            SourceSpan::new(SourceOffset::from(start), SourceOffset::from(end)),
            GoOperator::None,
        ) {
            u32::from(idx)
        } else {
            self.draft_invariant = GoDraftInvariant::Violated;
            NO_NODE
        }
    }

    /// Append `child` as the next child of `parent` with structural `field`, returning the new `last_child`.
    #[inline]
    pub(crate) fn append_child(
        &mut self,
        parent: u32,
        last_child: u32,
        child: u32,
        field: GoField,
    ) -> u32 {
        let (Ok(parent_idx), Ok(child_idx)) =
            (NodeIndex::try_from(parent), NodeIndex::try_from(child))
        else {
            self.draft_invariant = GoDraftInvariant::Violated;
            return child;
        };
        debug_assert_eq!(
            self.draft
                .get(parent_idx)
                .map(|node| u32::from(node.last_child())),
            Ok(last_child),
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
        parent: u32,
        last_child: u32,
        child: u32,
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
    pub(crate) fn set_op(&mut self, idx: u32, op: GoTokenKind) {
        if let Ok(node_idx) = NodeIndex::try_from(idx)
            && let Ok(node) = self.draft.get_mut(node_idx)
        {
            node.set_meta(GoOperator::Token(op));
        } else {
            self.draft_invariant = GoDraftInvariant::Violated;
        }
    }

    /// Set the operator enum directly on draft node `idx`.
    #[inline]
    pub(crate) fn set_operator(&mut self, idx: u32, op: GoOperator) {
        if let Ok(node_idx) = NodeIndex::try_from(idx)
            && let Ok(node) = self.draft.get_mut(node_idx)
        {
            node.set_meta(op);
        } else {
            self.draft_invariant = GoDraftInvariant::Violated;
        }
    }

    /// Set the exclusive end byte offset on draft node `idx`.
    #[inline]
    pub(crate) fn set_end(&mut self, idx: u32, end: u32) {
        if let Ok(node_idx) = NodeIndex::try_from(idx)
            && let Ok(node) = self.draft.get_mut(node_idx)
        {
            node.set_end(SourceOffset::from(end));
        } else {
            self.draft_invariant = GoDraftInvariant::Violated;
        }
    }

    /// Pop one completed draft node index from `self.values`.
    #[inline]
    pub(crate) fn pop_val(&mut self) -> Result<u32, ParseError> {
        self.values
            .pop()
            .ok_or_else(|| self.err_here("missing expression or syntax node"))
    }

    /// Emit a `RawStringLiteral` or `InterpretedStringLiteral` with its exact content/escape children.
    pub(crate) fn emit_string_literal(&mut self, tok: GoLexToken) -> u32 {
        let tok_start = u32::from(tok.start);
        let tok_end = u32::from(tok.end);
        if tok.kind == GoLexKind::RawStringLit {
            let node = self.alloc_node(GoNodeKind::RawStringLiteral, tok_start, tok_end);
            let inner_start = tok_start.saturating_add(1_u32);
            let inner_end = tok_end.saturating_sub(1_u32).max(inner_start);
            if inner_end > inner_start {
                let content =
                    self.alloc_node(GoNodeKind::RawStringLiteralContent, inner_start, inner_end);
                self.append_final_child(node, NO_NODE, content, GoField::None);
                self.set_end(node, tok_end);
            }
            return node;
        }
        let node = self.alloc_node(GoNodeKind::InterpretedStringLiteral, tok_start, tok_end);
        let inner_start = tok_start.saturating_add(1_u32);
        let inner_end = tok_end.saturating_sub(1_u32).max(inner_start);
        if inner_end <= inner_start {
            return node;
        }
        let mut last = NO_NODE;
        if (tok.flags & STR_FLAG_ESCAPED) == 0_u8 {
            let content = self.alloc_node(
                GoNodeKind::InterpretedStringLiteralContent,
                inner_start,
                inner_end,
            );
            self.append_final_child(node, last, content, GoField::None);
            self.set_end(node, tok_end);
            return node;
        }
        let bytes = self.source.as_bytes();
        let mut scan = draft_idx(inner_start);
        let limit = draft_idx(inner_end);
        let mut chunk_start = scan;
        while scan < limit {
            if bytes.get(scan) == Some(&b'\\') {
                if scan > chunk_start {
                    let (Ok(cstart), Ok(cend)) =
                        (checked_offset(chunk_start), checked_offset(scan))
                    else {
                        self.draft_invariant = GoDraftInvariant::Violated;
                        return node;
                    };
                    let content = self.alloc_node(
                        GoNodeKind::InterpretedStringLiteralContent,
                        u32::from(cstart),
                        u32::from(cend),
                    );
                    last = self.append_child(node, last, content, GoField::None);
                }
                let esc_end = escape_len(bytes, scan, limit);
                let (Ok(estart), Ok(eend)) = (checked_offset(scan), checked_offset(esc_end)) else {
                    self.draft_invariant = GoDraftInvariant::Violated;
                    return node;
                };
                let esc = self.alloc_node(
                    GoNodeKind::EscapeSequence,
                    u32::from(estart),
                    u32::from(eend),
                );
                last = self.append_child(node, last, esc, GoField::None);
                scan = esc_end;
                chunk_start = scan;
            } else {
                scan = scan.saturating_add(1_usize);
            }
        }
        if limit > chunk_start {
            let (Ok(cstart), Ok(cend)) = (checked_offset(chunk_start), checked_offset(limit))
            else {
                self.draft_invariant = GoDraftInvariant::Violated;
                return node;
            };
            let content = self.alloc_node(
                GoNodeKind::InterpretedStringLiteralContent,
                u32::from(cstart),
                u32::from(cend),
            );
            self.append_final_child(node, last, content, GoField::None);
        }
        self.set_end(node, tok_end);
        node
    }

    /// Look up the matching delimiter index (`open <-> close`) in O(1) from precomputed `matching_delim`.
    #[inline]
    pub(crate) fn find_matching_delim(&self, delim_idx: usize) -> usize {
        #[cfg(test)]
        self.note_lookahead_step();
        let Some(&paired) = self.matching_delim.get(delim_idx) else {
            return self.tokens.len();
        };
        if paired == NO_NODE {
            self.tokens.len()
        } else {
            draft_idx(paired)
        }
    }

    /// Execute the single top-level iterative frame-dispatch loop (zero recursion).
    pub(crate) fn run(&mut self) -> Result<(), ParseError> {
        while let Some(frame) = self.frames.pop() {
            match frame {
                GoParseFrame::Decl(sub) => parser_decl::step(self, sub)?,
                GoParseFrame::Type(sub) => parser_types::step(self, sub)?,
                GoParseFrame::Param(sub) => parser_params::step(self, sub)?,
                GoParseFrame::Stmt(sub) => parser_stmt::step(self, sub)?,
                GoParseFrame::For(sub) => parser_for::step(self, sub)?,
                GoParseFrame::Switch(sub) => parser_switch::step(self, sub)?,
                GoParseFrame::Expr(sub) => parser_expr::step(self, sub)?,
                GoParseFrame::Postfix(sub) => parser_postfix::step(self, sub)?,
            }
            if self.draft_invariant == GoDraftInvariant::Violated {
                return Err(ParseError::NodeIndexOverflow { index: usize::MAX });
            }
        }
        Ok(())
    }
}

/// Compute end byte offset of one Go escape sequence starting at `\` at `pos` inside `bytes[..limit]`.
fn escape_len(bytes: &[u8], pos: usize, limit: usize) -> usize {
    let next = pos.saturating_add(1_usize);
    let len = match bytes.get(next).copied() {
        Some(b'x' | b'0'..=b'7') => 4_usize,
        Some(b'u') => 6_usize,
        Some(b'U') => 10_usize,
        Some(_) => 2_usize,
        None => 1_usize,
    };
    pos.saturating_add(len).min(limit)
}
