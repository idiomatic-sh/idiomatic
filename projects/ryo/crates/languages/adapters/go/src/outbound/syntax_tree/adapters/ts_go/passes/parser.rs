//! Iterative O(1)-stack Go 1.24 parser core, draft arena helpers, and preorder flattener.

use super::super::constants::{BYTES_PER_NODE_ESTIMATE, MIN_NODE_CAP, NONE_NODE};
use super::super::schemas;
use super::super::types::{DraftNode, FlatGoNode, LexKind, LexToken, SourceText, TsGoStorage};
use super::lexer::{self, STR_FLAG_ESCAPED};
use super::parser_frames::{DeclFrame, ParseFrame, SwitchGuardCtx};
use super::{
    parser_decl, parser_expr, parser_for, parser_params, parser_postfix, parser_stmt,
    parser_switch, parser_types,
};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SiblingEdges};
use ryo_language::{ByteSpan, Flag, Offset};

/// Initial explicit parser continuation stack capacity.
const PARSE_STACK_INIT_CAP: usize = 64_usize;

/// Initial parser value stack capacity.
const VALUE_STACK_INIT_CAP: usize = 32_usize;

/// Initial flattener stack capacity.
const FLATTEN_STACK_INIT_CAP: usize = 64_usize;

/// Iterative Go 1.24 parser state writing directly into reusable draft node storage.
pub(super) struct GoParser<'src, 'buf> {
    /// Borrowed post-BOM UTF-8 source text.
    pub(super) source: &'src str,
    /// Borrowed pre-lexed Go token stream ending with `LexKind::Eof`.
    pub(super) tokens: &'buf [LexToken],
    /// Current cursor index inside `tokens`.
    pub(super) pos: usize,
    /// Leading BOM byte shift for diagnostic spans.
    pub(super) bom: Offset,
    /// Reusable linked draft AST node arena.
    pub(super) draft: &'buf mut Vec<DraftNode>,
    /// Explicit iterative continuation stack.
    pub(super) frames: Vec<ParseFrame>,
    /// Explicit completed-node result stack.
    pub(super) values: Vec<u32>,
    /// Expression nesting depth (`< 0` suppresses `T{...}` composite literals in control headers).
    pub(super) xnest: i32,
    /// Whether `.(type)` stops postfix parsing inside a type-switch guard.
    pub(super) guard_ctx: SwitchGuardCtx,
}

impl<'src> GoParser<'src, '_> {
    /// Peek the current lexical token (returns synthetic EOF token if past end).
    #[inline]
    pub(super) fn cur(&self) -> LexToken {
        if let Some(&tok) = self.tokens.get(self.pos) {
            tok
        } else {
            LexToken {
                start: schemas::usize_to_u32(self.source.len()),
                end: schemas::usize_to_u32(self.source.len()),
                kind: LexKind::Eof,
                flags: 0_u8,
            }
        }
    }

    /// Peek the token `offset` positions ahead of `self.pos`.
    #[inline]
    pub(super) fn peek(&self, offset: usize) -> LexToken {
        if let Some(&tok) = self.tokens.get(self.pos.saturating_add(offset)) {
            tok
        } else {
            LexToken {
                start: schemas::usize_to_u32(self.source.len()),
                end: schemas::usize_to_u32(self.source.len()),
                kind: LexKind::Eof,
                flags: 0_u8,
            }
        }
    }

    /// Advance past and return the current token.
    #[inline]
    pub(super) fn bump(&mut self) -> LexToken {
        let tok = self.cur();
        if self.pos < self.tokens.len() {
            self.pos = self.pos.saturating_add(1_usize);
        }
        tok
    }

    /// Borrow source text covered by `tok`.
    #[inline]
    pub(super) fn tok_text(&self, tok: LexToken) -> &'src str {
        let Some(text) = self
            .source
            .get(schemas::u32_to_usize(tok.start)..schemas::u32_to_usize(tok.end))
        else {
            return "";
        };
        text
    }

    /// Build a syntax-error `ByteSpan` at the current token.
    #[inline]
    pub(super) fn err_here(&self) -> ByteSpan {
        let tok = self.cur();
        let shift = u32::from(self.bom);
        ByteSpan {
            start: Offset::from(tok.start.saturating_add(shift)),
            end: Offset::from(tok.end.saturating_add(shift)),
        }
    }

    /// Expect and consume `expected`, returning its `LexToken` or a diagnostic span.
    #[inline]
    pub(super) fn expect(&mut self, expected: LexKind) -> Result<LexToken, ByteSpan> {
        let tok = self.cur();
        if tok.kind == expected {
            self.pos = self.pos.saturating_add(1_usize);
            Ok(tok)
        } else {
            Err(self.err_here())
        }
    }

    /// Expect and consume `expected` when its token span is not needed.
    #[inline]
    pub(super) fn expect_kind(&mut self, expected: LexKind) -> Result<(), ByteSpan> {
        if self.cur().kind == expected {
            self.pos = self.pos.saturating_add(1_usize);
            Ok(())
        } else {
            Err(self.err_here())
        }
    }

    /// Consume a single `Semi` or `AsiSemi` if present.
    #[inline]
    pub(super) fn eat_semi(&mut self) -> Flag {
        if matches!(self.cur().kind, LexKind::Semi | LexKind::AsiSemi) {
            self.pos = self.pos.saturating_add(1_usize);
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Skip any consecutive synthetic `AsiSemi` tokens.
    #[inline]
    pub(super) fn skip_asi_semis(&mut self) {
        while self.cur().kind == LexKind::AsiSemi {
            self.pos = self.pos.saturating_add(1_usize);
        }
    }

    /// Allocate one new draft AST node and return its index.
    #[inline]
    pub(super) fn alloc_node(&mut self, kind: Node, start: u32, end: u32) -> u32 {
        let idx = schemas::usize_to_u32(self.draft.len());
        self.draft.push(DraftNode {
            start,
            end,
            first_child: NONE_NODE,
            next_sibling: NONE_NODE,
            kind_raw: schemas::encode_node(kind),
            field_raw: 0_u8,
            op_raw: 0_u8,
        });
        idx
    }

    /// Append `child` as the next child of `parent` with structural `role`.
    #[inline]
    pub(super) fn append_child(
        &mut self,
        parent: u32,
        last_child: &mut u32,
        child: u32,
        role: Role,
    ) {
        let child_end = if let Some(cnode) = self.draft.get_mut(schemas::u32_to_usize(child)) {
            cnode.field_raw = schemas::encode_role(role);
            cnode.next_sibling = NONE_NODE;
            cnode.end
        } else {
            0_u32
        };
        if *last_child == NONE_NODE {
            if let Some(pnode) = self.draft.get_mut(schemas::u32_to_usize(parent)) {
                pnode.first_child = child;
                if child_end > pnode.end {
                    pnode.end = child_end;
                }
            }
        } else {
            if let Some(prev) = self.draft.get_mut(schemas::u32_to_usize(*last_child)) {
                prev.next_sibling = child;
            }
            if let Some(pnode) = self.draft.get_mut(schemas::u32_to_usize(parent))
                && child_end > pnode.end
            {
                pnode.end = child_end;
            }
        }
        *last_child = child;
    }

    /// Set the operator token code on draft node `idx`.
    #[inline]
    pub(super) fn set_op(&mut self, idx: u32, op: Token) {
        if let Some(node) = self.draft.get_mut(schemas::u32_to_usize(idx)) {
            node.op_raw = schemas::encode_op(op);
        }
    }

    /// Set the exclusive end byte offset on draft node `idx`.
    #[inline]
    pub(super) fn set_end(&mut self, idx: u32, end: u32) {
        if let Some(node) = self.draft.get_mut(schemas::u32_to_usize(idx)) {
            node.end = end;
        }
    }

    /// Pop one completed draft node index from `self.values`.
    #[inline]
    pub(super) fn pop_val(&mut self) -> Result<u32, ByteSpan> {
        self.values.pop().ok_or_else(|| self.err_here())
    }

    /// Emit a `RawStringLiteral` or `InterpretedStringLiteral` with its exact content/escape children.
    pub(super) fn emit_string_literal(&mut self, tok: LexToken) -> u32 {
        if tok.kind == LexKind::RawStringLit {
            let node = self.alloc_node(Node::RawStringLiteral, tok.start, tok.end);
            let inner_start = tok.start.saturating_add(1_u32);
            let inner_end = tok.end.saturating_sub(1_u32).max(inner_start);
            if inner_end > inner_start {
                let content =
                    self.alloc_node(Node::RawStringLiteralContent, inner_start, inner_end);
                let mut last = NONE_NODE;
                self.append_child(node, &mut last, content, Role::None);
                self.set_end(node, tok.end);
            }
            return node;
        }
        let node = self.alloc_node(Node::InterpretedStringLiteral, tok.start, tok.end);
        let inner_start = tok.start.saturating_add(1_u32);
        let inner_end = tok.end.saturating_sub(1_u32).max(inner_start);
        if inner_end <= inner_start {
            return node;
        }
        let mut last = NONE_NODE;
        if (tok.flags & STR_FLAG_ESCAPED) == 0_u8 {
            let content = self.alloc_node(
                Node::InterpretedStringLiteralContent,
                inner_start,
                inner_end,
            );
            self.append_child(node, &mut last, content, Role::None);
            self.set_end(node, tok.end);
            return node;
        }
        let bytes = self.source.as_bytes();
        let mut scan = schemas::u32_to_usize(inner_start);
        let limit = schemas::u32_to_usize(inner_end);
        let mut chunk_start = scan;
        while scan < limit {
            if bytes.get(scan) == Some(&b'\\') {
                if scan > chunk_start {
                    let content = self.alloc_node(
                        Node::InterpretedStringLiteralContent,
                        schemas::usize_to_u32(chunk_start),
                        schemas::usize_to_u32(scan),
                    );
                    self.append_child(node, &mut last, content, Role::None);
                }
                let esc_end = escape_len(bytes, scan, limit);
                let esc = self.alloc_node(
                    Node::EscapeSequence,
                    schemas::usize_to_u32(scan),
                    schemas::usize_to_u32(esc_end),
                );
                self.append_child(node, &mut last, esc, Role::None);
                scan = esc_end;
                chunk_start = scan;
            } else {
                scan = scan.saturating_add(1_usize);
            }
        }
        if limit > chunk_start {
            let content = self.alloc_node(
                Node::InterpretedStringLiteralContent,
                schemas::usize_to_u32(chunk_start),
                schemas::usize_to_u32(limit),
            );
            self.append_child(node, &mut last, content, Role::None);
        }
        self.set_end(node, tok.end);
        node
    }

    /// Find the token index of the matching closing delimiter (`)`, `]`, or `}`) for `open_idx`.
    pub(super) fn find_matching_delim(&self, open_idx: usize) -> usize {
        let mut depth = 0_usize;
        let mut idx = open_idx;
        while let Some(tok) = self.tokens.get(idx) {
            if matches!(
                tok.kind,
                LexKind::Lparen | LexKind::Lbrack | LexKind::Lbrace
            ) {
                depth = depth.saturating_add(1_usize);
            } else if matches!(
                tok.kind,
                LexKind::Rparen | LexKind::Rbrack | LexKind::Rbrace
            ) {
                depth = depth.saturating_sub(1_usize);
                if depth == 0_usize {
                    return idx;
                }
            } else if tok.kind == LexKind::Eof {
                return idx;
            } else {
                // Inner non-delimiter token.
            }
            idx = idx.saturating_add(1_usize);
        }
        self.tokens.len()
    }

    /// Execute the single top-level iterative frame-dispatch loop (zero recursion).
    fn run(&mut self) -> Result<(), ByteSpan> {
        while let Some(frame) = self.frames.pop() {
            match frame {
                ParseFrame::Decl(sub) => parser_decl::step(self, sub)?,
                ParseFrame::Type(sub) => parser_types::step(self, sub)?,
                ParseFrame::Param(sub) => parser_params::step(self, sub)?,
                ParseFrame::Stmt(sub) => parser_stmt::step(self, sub)?,
                ParseFrame::For(sub) => parser_for::step(self, sub)?,
                ParseFrame::Switch(sub) => parser_switch::step(self, sub)?,
                ParseFrame::Expr(sub) => parser_expr::step(self, sub)?,
                ParseFrame::Postfix(sub) => parser_postfix::step(self, sub)?,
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

/// Active node frame during iterative preorder flattening of `DraftNode` -> `FlatGoNode`.
#[derive(Clone, Copy)]
struct FlattenFrame {
    /// Preorder index inside `out` whose `subtree_end` will be patched when its children finish.
    flat_idx: u32,
    /// Next draft child index to visit (`NONE_NODE` when all children of this frame are done).
    next_child: u32,
    /// Whether at least one child has already been emitted under this frame.
    seen_child: Flag,
}

/// Iterative preorder flattener writing `TsGoStorage::draft` into `TsGoStorage::nodes`.
struct PreorderFlattener<'a>(&'a mut TsGoStorage);

impl PreorderFlattener<'_> {
    /// Flatten linked `draft` rooted at index `0` into exact preorder `nodes`.
    fn run(&mut self) {
        let draft = self.0.draft.as_slice();
        let out = &mut self.0.nodes;
        out.clear();
        if out.capacity() < draft.len() {
            out.reserve(draft.len().saturating_sub(out.len()));
        }
        let Some(&root) = draft.first() else {
            return;
        };
        out.push(FlatGoNode {
            start: root.start,
            end: root.end,
            subtree_end: 1_u32,
            parent: 0_u32,
            kind_raw: root.kind_raw,
            field_raw: root.field_raw,
            edges: SiblingEdges::Neither,
            op_raw: root.op_raw,
        });
        let mut stack = Vec::with_capacity(FLATTEN_STACK_INIT_CAP);
        stack.push(FlattenFrame {
            flat_idx: 0_u32,
            next_child: root.first_child,
            seen_child: Flag::Lowered,
        });
        while let Some(top) = stack.last_mut() {
            let child_draft_idx = top.next_child;
            if child_draft_idx == NONE_NODE {
                let done_flat = top.flat_idx;
                match stack.pop() {
                    Some(_) | None => {}
                }
                let end_idx = schemas::usize_to_u32(out.len());
                if let Some(node) = out.get_mut(schemas::u32_to_usize(done_flat)) {
                    node.subtree_end = end_idx;
                }
                continue;
            }
            let Some(&child) = draft.get(schemas::u32_to_usize(child_draft_idx)) else {
                top.next_child = NONE_NODE;
                continue;
            };
            let has_prev = top.seen_child;
            let has_next = if child.next_sibling == NONE_NODE {
                Flag::Lowered
            } else {
                Flag::Raised
            };
            let edges = match (has_prev, has_next) {
                (Flag::Lowered, Flag::Lowered) => SiblingEdges::Neither,
                (Flag::Lowered, Flag::Raised) => SiblingEdges::NoPrev,
                (Flag::Raised, Flag::Lowered) => SiblingEdges::NoNext,
                (Flag::Raised, Flag::Raised) => SiblingEdges::Both,
            };
            let parent_flat = top.flat_idx;
            top.next_child = child.next_sibling;
            top.seen_child = Flag::Raised;

            let child_flat_idx = schemas::usize_to_u32(out.len());
            out.push(FlatGoNode {
                start: child.start,
                end: child.end,
                subtree_end: child_flat_idx.saturating_add(1_u32),
                parent: parent_flat,
                kind_raw: child.kind_raw,
                field_raw: child.field_raw,
                edges,
                op_raw: child.op_raw,
            });
            if child.first_child != NONE_NODE {
                stack.push(FlattenFrame {
                    flat_idx: child_flat_idx,
                    next_child: child.first_child,
                    seen_child: Flag::Lowered,
                });
            }
        }
    }
}

/// Lex and parse `source` into flat preorder `storage.nodes` and `storage.tokens`.
pub(in super::super) fn parse_into_flat(
    source: SourceText<'_>,
    bom: Offset,
    storage: &mut TsGoStorage,
) -> Result<KindMask, ByteSpan> {
    let token_mask = lexer::lex_go(source, bom, &mut storage.tokens)?;
    storage.draft.clear();
    let est_nodes = (source.0.len() / BYTES_PER_NODE_ESTIMATE).max(MIN_NODE_CAP);
    if storage.draft.capacity() < est_nodes {
        storage
            .draft
            .reserve(est_nodes.saturating_sub(storage.draft.len()));
    }
    let src_len = schemas::usize_to_u32(source.0.len());
    let mut parser = GoParser {
        source: source.0,
        tokens: storage.tokens.as_slice(),
        pos: 0_usize,
        bom,
        draft: &mut storage.draft,
        frames: Vec::with_capacity(PARSE_STACK_INIT_CAP),
        values: Vec::with_capacity(VALUE_STACK_INIT_CAP),
        xnest: 0_i32,
        guard_ctx: SwitchGuardCtx::Normal,
    };
    let root = parser.alloc_node(Node::SourceFile, 0_u32, src_len);
    parser
        .frames
        .push(ParseFrame::Decl(DeclFrame::TopLevelNext {
            root,
            last_child: NONE_NODE,
        }));
    parser.run()?;
    if parser.cur().kind != LexKind::Eof {
        return Err(parser.err_here());
    }
    parser.set_end(root, src_len);
    PreorderFlattener(storage).run();
    Ok(token_mask)
}
