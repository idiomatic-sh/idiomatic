//! Iterative Go 1.24 block, statement-list, simple-statement, and `if`-statement parsing steps.

use super::super::constants::NONE_NODE;
use super::super::schemas;
use super::super::types::{DecodedNodeKind, DraftNode, LexKind, OpLookup};
use super::parser::GoParser;
use super::parser_frames::{ExprFrame, ParseFrame, StmtFrame, StmtListStop};
use super::{parser_decl, parser_for, parser_switch};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSpan, Flag};

/// Whether `kind` is an assignment or compound-assignment operator (`=`, `+=`, `-=`, etc.).
#[inline]
fn assign_op_token(kind: LexKind) -> OpLookup {
    if kind == LexKind::Assign {
        OpLookup::Present(Token::Assign)
    } else if kind == LexKind::AddAssign {
        OpLookup::Present(Token::AddAssign)
    } else if kind == LexKind::SubAssign {
        OpLookup::Present(Token::SubAssign)
    } else if kind == LexKind::MulAssign {
        OpLookup::Present(Token::MulAssign)
    } else if kind == LexKind::QuoAssign {
        OpLookup::Present(Token::QuoAssign)
    } else if kind == LexKind::RemAssign {
        OpLookup::Present(Token::RemAssign)
    } else if kind == LexKind::AndAssign {
        OpLookup::Present(Token::AndAssign)
    } else if kind == LexKind::OrAssign {
        OpLookup::Present(Token::OrAssign)
    } else if kind == LexKind::XorAssign {
        OpLookup::Present(Token::XorAssign)
    } else if kind == LexKind::ShlAssign {
        OpLookup::Present(Token::ShlAssign)
    } else if kind == LexKind::ShrAssign {
        OpLookup::Present(Token::ShrAssign)
    } else if kind == LexKind::AndNotAssign {
        OpLookup::Present(Token::AndNotAssign)
    } else {
        OpLookup::Absent
    }
}

/// Unwrap an `ExpressionStatement` into its inner expression node, or error if not an expression statement.
pub(super) fn unwrap_expr_stmt(parser: &GoParser<'_, '_>, stmt: u32) -> Result<u32, ByteSpan> {
    let Some(node) = parser.draft.get(schemas::u32_to_usize(stmt)) else {
        return Err(parser.err_here());
    };
    if schemas::decode_node(node.kind_raw) == DecodedNodeKind::Known(Node::ExpressionStatement)
        && node.first_child != NONE_NODE
    {
        Ok(node.first_child)
    } else {
        Err(parser.err_here())
    }
}

/// Whether `kind` stops the active `StatementList`.
#[inline]
pub(super) fn is_stmt_list_stop(kind: LexKind, stop: StmtListStop) -> Flag {
    let matched = match stop {
        StmtListStop::Rbrace => matches!(kind, LexKind::Rbrace | LexKind::Eof),
        StmtListStop::CaseOrRbrace => matches!(
            kind,
            LexKind::KwCase | LexKind::KwDefault | LexKind::Rbrace | LexKind::Eof
        ),
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Whether `stmt` (or the trailing body of nested `LabeledStatement`s) ended in `EmptyStatement` (`;`).
fn ended_with_empty_stmt(draft: &[DraftNode], mut stmt: u32) -> Flag {
    loop {
        let Some(&node) = draft.get(schemas::u32_to_usize(stmt)) else {
            return Flag::Lowered;
        };
        match schemas::decode_node(node.kind_raw) {
            DecodedNodeKind::Known(Node::EmptyStatement) => return Flag::Raised,
            DecodedNodeKind::Known(Node::LabeledStatement) => {
                let Some(&label) = draft.get(schemas::u32_to_usize(node.first_child)) else {
                    return Flag::Lowered;
                };
                if label.next_sibling == NONE_NODE {
                    return Flag::Lowered;
                }
                stmt = label.next_sibling;
            }
            DecodedNodeKind::Known(_) | DecodedNodeKind::Unknown => return Flag::Lowered,
        }
    }
}

/// Dispatch one block, statement-list, simple-statement, or `if`-statement [`StmtFrame`] step.
pub(super) fn step(parser: &mut GoParser<'_, '_>, frame: StmtFrame) -> Result<(), ByteSpan> {
    match frame {
        StmtFrame::ParseBlock => StmtPass(parser).start_block(),
        StmtFrame::FinishBlock { block, stmt_list } => {
            let rb = parser.expect(LexKind::Rbrace)?;
            let mut last = NONE_NODE;
            parser.append_child(block, &mut last, stmt_list, Role::None);
            parser.set_end(block, rb.end);
            parser.values.push(block);
            Ok(())
        }
        StmtFrame::StmtListNext {
            list,
            last_child,
            stop,
        } => {
            parser.skip_asi_semis();
            if is_stmt_list_stop(parser.cur().kind, stop) == Flag::Raised {
                return Ok(());
            }
            parser
                .frames
                .push(ParseFrame::Stmt(StmtFrame::StmtListAfter {
                    list,
                    last_child,
                    stop,
                }));
            parser.frames.push(ParseFrame::Stmt(StmtFrame::ParseStmt));
            Ok(())
        }
        StmtFrame::StmtListAfter {
            list,
            mut last_child,
            stop,
        } => {
            let stmt = parser.pop_val()?;
            let is_empty_tail = ended_with_empty_stmt(parser.draft.as_slice(), stmt);
            parser.append_child(list, &mut last_child, stmt, Role::None);
            if is_empty_tail == Flag::Lowered
                && is_stmt_list_stop(parser.cur().kind, stop) == Flag::Lowered
                && parser.eat_semi() == Flag::Lowered
            {
                return Err(parser.err_here());
            }
            parser
                .frames
                .push(ParseFrame::Stmt(StmtFrame::StmtListNext {
                    list,
                    last_child,
                    stop,
                }));
            Ok(())
        }
        StmtFrame::ParseStmt => StmtPass(parser).start_stmt(),
        StmtFrame::FinishLabeled {
            labeled,
            mut label_node,
        } => {
            let body = parser.pop_val()?;
            parser.append_child(labeled, &mut label_node, body, Role::None);
            parser.values.push(labeled);
            Ok(())
        }
        StmtFrame::FinishSingleChild { stmt } => {
            let child = parser.pop_val()?;
            let mut last = NONE_NODE;
            parser.append_child(stmt, &mut last, child, Role::None);
            parser.values.push(stmt);
            Ok(())
        }
        StmtFrame::ParseSimpleStmt => {
            StmtPass(parser).start_simple_stmt();
            Ok(())
        }
        StmtFrame::SimpleAfterFirst { lhs_list, lhs_last } => {
            step_simple_stmt_after_first(parser, lhs_list, lhs_last)
        }
        StmtFrame::FinishSend { send, mut channel } => {
            let val = parser.pop_val()?;
            parser.append_child(send, &mut channel, val, Role::Value);
            parser.values.push(send);
            Ok(())
        }
        StmtFrame::FinishAssign { stmt, mut lhs } => {
            let rhs = parser.pop_val()?;
            parser.append_child(stmt, &mut lhs, rhs, Role::Right);
            parser.values.push(stmt);
            Ok(())
        }
        StmtFrame::IfAfterFirst { .. }
        | StmtFrame::IfAfterCond { .. }
        | StmtFrame::IfAfterConsequence { .. }
        | StmtFrame::IfFinishAlternative { .. } => StmtPass(parser).step_if_frame(frame),
    }
}

/// Finish simple statement after an expression (handling `,`, `++`, `--`, `<-`, `:=`, `=`/`op=`).
pub(super) fn step_simple_stmt_after_first(
    parser: &mut GoParser<'_, '_>,
    mut lhs_list: u32,
    mut lhs_last: u32,
) -> Result<(), ByteSpan> {
    let expr = parser.pop_val()?;
    let (expr_start, expr_end) = parser
        .draft
        .get(schemas::u32_to_usize(expr))
        .map_or((0_u32, 0_u32), |node| (node.start, node.end));

    if parser.cur().kind == LexKind::Comma {
        parser.pos = parser.pos.saturating_add(1_usize);
        if lhs_list == NONE_NODE {
            lhs_list = parser.alloc_node(Node::ExpressionList, expr_start, expr_end);
        }
        parser.append_child(lhs_list, &mut lhs_last, expr, Role::None);
        parser
            .frames
            .push(ParseFrame::Stmt(StmtFrame::SimpleAfterFirst {
                lhs_list,
                lhs_last,
            }));
        parser
            .frames
            .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
        return Ok(());
    }

    if lhs_list == NONE_NODE {
        let next = parser.cur().kind;
        if next == LexKind::Inc || next == LexKind::Dec {
            let op_tok = parser.bump();
            let (node_kind, tok_kind) = if next == LexKind::Inc {
                (Node::IncStatement, Token::Inc)
            } else {
                (Node::DecStatement, Token::Dec)
            };
            let stmt = parser.alloc_node(node_kind, expr_start, op_tok.end);
            parser.set_op(stmt, tok_kind);
            let mut last = NONE_NODE;
            parser.append_child(stmt, &mut last, expr, Role::None);
            parser.set_end(stmt, op_tok.end);
            parser.values.push(stmt);
            return Ok(());
        }
        if next == LexKind::Arrow {
            parser.pos = parser.pos.saturating_add(1_usize);
            let send = parser.alloc_node(Node::SendStatement, expr_start, expr_end);
            parser.set_op(send, Token::Arrow);
            let mut last = NONE_NODE;
            parser.append_child(send, &mut last, expr, Role::Channel);
            parser.frames.push(ParseFrame::Stmt(StmtFrame::FinishSend {
                send,
                channel: expr,
            }));
            parser
                .frames
                .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }
    }

    if parser.cur().kind == LexKind::Define {
        StmtPass(parser).finish_assign_or_define(
            lhs_list,
            lhs_last,
            expr,
            Node::ShortVarDeclaration,
            Token::Define,
        );
        return Ok(());
    }
    if let OpLookup::Present(op_tok) = assign_op_token(parser.cur().kind) {
        StmtPass(parser).finish_assign_or_define(
            lhs_list,
            lhs_last,
            expr,
            Node::AssignmentStatement,
            op_tok,
        );
        return Ok(());
    }
    if lhs_list != NONE_NODE {
        return Err(parser.err_here());
    }
    let expr_stmt = parser.alloc_node(Node::ExpressionStatement, expr_start, expr_end);
    let mut last = NONE_NODE;
    parser.append_child(expr_stmt, &mut last, expr, Role::None);
    parser.values.push(expr_stmt);
    Ok(())
}

/// Stateful pass wrapper for `parser_stmt.rs` methods over [`GoParser`].
struct StmtPass<'a, 'src, 'buf>(&'a mut GoParser<'src, 'buf>);

impl StmtPass<'_, '_, '_> {
    /// Dispatch `if`-statement continuation frames.
    fn step_if_frame(&mut self, frame: StmtFrame) -> Result<(), ByteSpan> {
        match frame {
            StmtFrame::IfAfterFirst {
                if_node,
                saved_xnest,
            } => self.step_if_after_first(if_node, saved_xnest),
            StmtFrame::IfAfterCond {
                if_node,
                mut last_child,
                saved_xnest,
            } => {
                let cond = self.0.pop_val()?;
                self.0
                    .append_child(if_node, &mut last_child, cond, Role::Condition);
                self.0.xnest = saved_xnest;
                self.0
                    .frames
                    .push(ParseFrame::Stmt(StmtFrame::IfAfterConsequence {
                        if_node,
                        last_child,
                    }));
                self.0.frames.push(ParseFrame::Stmt(StmtFrame::ParseBlock));
                Ok(())
            }
            StmtFrame::IfAfterConsequence {
                if_node,
                mut last_child,
            } => {
                let cons = self.0.pop_val()?;
                self.0
                    .append_child(if_node, &mut last_child, cons, Role::Consequence);
                if self.0.cur().kind == LexKind::KwElse {
                    self.0.pos = self.0.pos.saturating_add(1_usize);
                    self.0
                        .frames
                        .push(ParseFrame::Stmt(StmtFrame::IfFinishAlternative {
                            if_node,
                            last_child,
                        }));
                    if self.0.cur().kind == LexKind::KwIf {
                        return self.start_if_stmt();
                    }
                    if self.0.cur().kind == LexKind::Lbrace {
                        self.0.frames.push(ParseFrame::Stmt(StmtFrame::ParseBlock));
                        return Ok(());
                    }
                    return Err(self.0.err_here());
                }
                self.0.values.push(if_node);
                Ok(())
            }
            StmtFrame::IfFinishAlternative {
                if_node,
                mut last_child,
            } => {
                let alt = self.0.pop_val()?;
                self.0
                    .append_child(if_node, &mut last_child, alt, Role::Alternative);
                self.0.values.push(if_node);
                Ok(())
            }
            StmtFrame::ParseBlock
            | StmtFrame::FinishBlock { .. }
            | StmtFrame::StmtListNext { .. }
            | StmtFrame::StmtListAfter { .. }
            | StmtFrame::ParseStmt
            | StmtFrame::FinishLabeled { .. }
            | StmtFrame::FinishSingleChild { .. }
            | StmtFrame::ParseSimpleStmt
            | StmtFrame::SimpleAfterFirst { .. }
            | StmtFrame::FinishSend { .. }
            | StmtFrame::FinishAssign { .. } => Err(self.0.err_here()),
        }
    }

    /// Start parsing `{ [statement_list] }`.
    fn start_block(&mut self) -> Result<(), ByteSpan> {
        let lb = self.0.expect(LexKind::Lbrace)?;
        let block = self.0.alloc_node(Node::Block, lb.start, lb.end);
        self.0.skip_asi_semis();
        if self.0.cur().kind == LexKind::Rbrace {
            let rb = self.0.bump();
            self.0.set_end(block, rb.end);
            self.0.values.push(block);
            return Ok(());
        }
        let first_start = self.0.cur().start;
        let stmt_list = self
            .0
            .alloc_node(Node::StatementList, first_start, first_start);
        self.0.frames.push(ParseFrame::Stmt(StmtFrame::FinishBlock {
            block,
            stmt_list,
        }));
        self.0
            .frames
            .push(ParseFrame::Stmt(StmtFrame::StmtListNext {
                list: stmt_list,
                last_child: NONE_NODE,
                stop: StmtListStop::Rbrace,
            }));
        Ok(())
    }

    /// Dispatch one Go `_statement` starting at `self.0.pos`.
    fn start_stmt(&mut self) -> Result<(), ByteSpan> {
        let kind = self.0.cur().kind;
        if matches!(kind, LexKind::KwConst | LexKind::KwVar | LexKind::KwType) {
            return parser_decl::start_decl(self.0);
        }
        if kind == LexKind::Lbrace {
            return self.start_block();
        }
        if kind == LexKind::Semi {
            let semi = self.0.bump();
            let node = self
                .0
                .alloc_node(Node::EmptyStatement, semi.start, semi.end);
            self.0.values.push(node);
            return Ok(());
        }
        if matches!(
            kind,
            LexKind::KwReturn
                | LexKind::KwGo
                | LexKind::KwDefer
                | LexKind::KwFallthrough
                | LexKind::KwBreak
                | LexKind::KwContinue
                | LexKind::KwGoto
        ) {
            return self.start_jump_or_call_stmt(kind);
        }
        if kind == LexKind::KwIf {
            return self.start_if_stmt();
        }
        if kind == LexKind::KwFor {
            return parser_for::start_for_stmt(self.0);
        }
        if kind == LexKind::KwSwitch {
            return parser_switch::start_switch_stmt(self.0);
        }
        if kind == LexKind::KwSelect {
            return parser_switch::start_select_stmt(self.0);
        }
        if kind == LexKind::Ident && self.0.peek(1_usize).kind == LexKind::Colon {
            let lbl_tok = self.0.bump();
            let colon = self.0.bump();
            let labeled = self
                .0
                .alloc_node(Node::LabeledStatement, lbl_tok.start, colon.end);
            let lbl = self
                .0
                .alloc_node(Node::LabelName, lbl_tok.start, lbl_tok.end);
            let mut last = NONE_NODE;
            self.0.append_child(labeled, &mut last, lbl, Role::Label);
            self.0.set_end(labeled, colon.end);
            if matches!(
                self.0.cur().kind,
                LexKind::Rbrace | LexKind::KwCase | LexKind::KwDefault | LexKind::Eof
            ) {
                self.0.values.push(labeled);
                return Ok(());
            }
            self.0
                .frames
                .push(ParseFrame::Stmt(StmtFrame::FinishLabeled {
                    labeled,
                    label_node: lbl,
                }));
            self.0.frames.push(ParseFrame::Stmt(StmtFrame::ParseStmt));
            return Ok(());
        }
        self.start_simple_stmt();
        Ok(())
    }

    /// Parse `return`, `go`, `defer`, `fallthrough`, `break`, `continue`, or `goto`.
    fn start_jump_or_call_stmt(&mut self, kind: LexKind) -> Result<(), ByteSpan> {
        let kw = self.0.bump();
        if kind == LexKind::KwReturn {
            let stmt = self.0.alloc_node(Node::ReturnStatement, kw.start, kw.end);
            if matches!(
                self.0.cur().kind,
                LexKind::Semi
                    | LexKind::AsiSemi
                    | LexKind::Rbrace
                    | LexKind::KwCase
                    | LexKind::KwDefault
                    | LexKind::Eof
            ) {
                self.0.values.push(stmt);
                return Ok(());
            }
            self.0
                .frames
                .push(ParseFrame::Stmt(StmtFrame::FinishSingleChild { stmt }));
            self.0.frames.push(ParseFrame::Expr(ExprFrame::ParseList));
            return Ok(());
        }
        if kind == LexKind::KwGo || kind == LexKind::KwDefer {
            let node_kind = if kind == LexKind::KwGo {
                Node::GoStatement
            } else {
                Node::DeferStatement
            };
            let stmt = self.0.alloc_node(node_kind, kw.start, kw.end);
            self.0
                .frames
                .push(ParseFrame::Stmt(StmtFrame::FinishSingleChild { stmt }));
            self.0
                .frames
                .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }
        if kind == LexKind::KwFallthrough {
            let stmt = self
                .0
                .alloc_node(Node::FallthroughStatement, kw.start, kw.end);
            self.0.values.push(stmt);
            return Ok(());
        }
        if kind == LexKind::KwBreak || kind == LexKind::KwContinue {
            let node_kind = if kind == LexKind::KwBreak {
                Node::BreakStatement
            } else {
                Node::ContinueStatement
            };
            let stmt = self.0.alloc_node(node_kind, kw.start, kw.end);
            if self.0.cur().kind == LexKind::Ident {
                let lbl = self.0.bump();
                let name = self.0.alloc_node(Node::LabelName, lbl.start, lbl.end);
                let mut last = NONE_NODE;
                self.0.append_child(stmt, &mut last, name, Role::None);
            }
            self.0.values.push(stmt);
            return Ok(());
        }
        let lbl = self.0.expect(LexKind::Ident)?;
        let stmt = self.0.alloc_node(Node::GotoStatement, kw.start, lbl.end);
        let name = self.0.alloc_node(Node::LabelName, lbl.start, lbl.end);
        let mut last = NONE_NODE;
        self.0.append_child(stmt, &mut last, name, Role::None);
        self.0.values.push(stmt);
        Ok(())
    }

    /// Start parsing a simple statement (`expr`, `inc`, `dec`, `send`, `assign`, `short_var`).
    fn start_simple_stmt(&mut self) {
        self.0
            .frames
            .push(ParseFrame::Stmt(StmtFrame::SimpleAfterFirst {
                lhs_list: NONE_NODE,
                lhs_last: NONE_NODE,
            }));
        self.0
            .frames
            .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
    }

    /// Start RHS `ExpressionList` for `AssignmentStatement` or `ShortVarDeclaration`.
    fn finish_assign_or_define(
        &mut self,
        mut lhs_list: u32,
        mut lhs_last: u32,
        expr: u32,
        stmt_kind: Node,
        op_tok: Token,
    ) {
        let (expr_start, expr_end) = self
            .0
            .draft
            .get(schemas::u32_to_usize(expr))
            .map_or((0_u32, 0_u32), |node| (node.start, node.end));
        self.0.pos = self.0.pos.saturating_add(1_usize);
        if lhs_list == NONE_NODE {
            lhs_list = self
                .0
                .alloc_node(Node::ExpressionList, expr_start, expr_end);
        }
        self.0
            .append_child(lhs_list, &mut lhs_last, expr, Role::None);
        let list_start = self
            .0
            .draft
            .get(schemas::u32_to_usize(lhs_list))
            .map_or(expr_start, |node| node.start);
        let stmt = self.0.alloc_node(stmt_kind, list_start, expr_end);
        self.0.set_op(stmt, op_tok);
        let mut last = NONE_NODE;
        self.0.append_child(stmt, &mut last, lhs_list, Role::Left);
        self.0
            .frames
            .push(ParseFrame::Stmt(StmtFrame::FinishAssign {
                stmt,
                lhs: lhs_list,
            }));
        self.0.frames.push(ParseFrame::Expr(ExprFrame::ParseList));
    }

    /// Start parsing `if [init;] cond { ... } [else ...]`.
    fn start_if_stmt(&mut self) -> Result<(), ByteSpan> {
        let kw = self.0.expect(LexKind::KwIf)?;
        let if_node = self.0.alloc_node(Node::IfStatement, kw.start, kw.end);
        let saved_xnest = self.0.xnest;
        self.0.xnest = -1_i32;
        if self.0.cur().kind == LexKind::Semi {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            self.0.frames.push(ParseFrame::Stmt(StmtFrame::IfAfterCond {
                if_node,
                last_child: NONE_NODE,
                saved_xnest,
            }));
            self.0
                .frames
                .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }
        self.0
            .frames
            .push(ParseFrame::Stmt(StmtFrame::IfAfterFirst {
                if_node,
                saved_xnest,
            }));
        self.0
            .frames
            .push(ParseFrame::Stmt(StmtFrame::ParseSimpleStmt));
        Ok(())
    }

    /// Decide whether `if`'s first simple statement is `initializer;` or `condition`.
    fn step_if_after_first(&mut self, if_node: u32, saved_xnest: i32) -> Result<(), ByteSpan> {
        let first = self.0.pop_val()?;
        let mut last = NONE_NODE;
        if self.0.cur().kind == LexKind::Semi {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            self.0
                .append_child(if_node, &mut last, first, Role::Initializer);
            self.0.frames.push(ParseFrame::Stmt(StmtFrame::IfAfterCond {
                if_node,
                last_child: last,
                saved_xnest,
            }));
            self.0
                .frames
                .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }
        let cond = unwrap_expr_stmt(self.0, first)?;
        self.0
            .append_child(if_node, &mut last, cond, Role::Condition);
        self.0.xnest = saved_xnest;
        self.0
            .frames
            .push(ParseFrame::Stmt(StmtFrame::IfAfterConsequence {
                if_node,
                last_child: last,
            }));
        self.0.frames.push(ParseFrame::Stmt(StmtFrame::ParseBlock));
        Ok(())
    }
}
