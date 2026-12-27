//! Iterative Go 1.24 `for`, `for_clause`, and `range_clause` loop parsing steps.

use super::super::constants::NONE_NODE;
use super::super::schemas;
use super::super::types::LexKind;
use super::parser::GoParser;
use super::parser_frames::{ExprFrame, ForFrame, ParseFrame, StmtFrame};
use super::parser_stmt;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::ByteSpan;

/// Dispatch one `for`-loop [`ForFrame`] step.
pub(super) fn step(parser: &mut GoParser<'_, '_>, frame: ForFrame) -> Result<(), ByteSpan> {
    match frame {
        ForFrame::AfterFirstExpr {
            for_node,
            lhs_list,
            lhs_last,
            saved_xnest,
        } => ForPass(parser).step_for_after_first_expr(for_node, lhs_list, lhs_last, saved_xnest),
        ForFrame::AfterSimple {
            for_node,
            saved_xnest,
        } => ForPass(parser).step_for_after_simple(for_node, saved_xnest),
        ForFrame::AfterRangeRhs {
            for_node,
            range_node,
            mut range_last,
            saved_xnest,
        } => {
            let rhs = parser.pop_val()?;
            parser.append_child(range_node, &mut range_last, rhs, Role::Right);
            let mut for_last = NONE_NODE;
            parser.append_child(for_node, &mut for_last, range_node, Role::None);
            parser.xnest = saved_xnest;
            parser.frames.push(ParseFrame::For(ForFrame::FinishBody {
                for_node,
                last_child: for_last,
            }));
            parser.frames.push(ParseFrame::Stmt(StmtFrame::ParseBlock));
            Ok(())
        }
        ForFrame::ClauseAfterCond {
            for_node,
            clause,
            mut clause_last,
            saved_xnest,
        } => {
            let cond = parser.pop_val()?;
            parser.append_child(clause, &mut clause_last, cond, Role::Condition);
            let semi = parser.expect(LexKind::Semi)?;
            parser.set_end(clause, semi.end);
            ForPass(parser).step_for_clause_update(for_node, clause, clause_last, saved_xnest);
            Ok(())
        }
        ForFrame::ClauseAfterUpdate {
            for_node,
            clause,
            mut clause_last,
            saved_xnest,
        } => {
            let upd = parser.pop_val()?;
            parser.append_child(clause, &mut clause_last, upd, Role::Update);
            let mut for_last = NONE_NODE;
            parser.append_child(for_node, &mut for_last, clause, Role::None);
            parser.xnest = saved_xnest;
            parser.frames.push(ParseFrame::For(ForFrame::FinishBody {
                for_node,
                last_child: for_last,
            }));
            parser.frames.push(ParseFrame::Stmt(StmtFrame::ParseBlock));
            Ok(())
        }
        ForFrame::FinishBody {
            for_node,
            mut last_child,
        } => {
            let body = parser.pop_val()?;
            parser.append_child(for_node, &mut last_child, body, Role::Body);
            parser.values.push(for_node);
            Ok(())
        }
    }
}

/// Start parsing `for [cond | for_clause | range_clause] { ... }`.
pub(super) fn start_for_stmt(parser: &mut GoParser<'_, '_>) -> Result<(), ByteSpan> {
    let kw = parser.expect(LexKind::KwFor)?;
    let for_node = parser.alloc_node(Node::ForStatement, kw.start, kw.end);
    if parser.cur().kind == LexKind::Lbrace {
        parser.frames.push(ParseFrame::For(ForFrame::FinishBody {
            for_node,
            last_child: NONE_NODE,
        }));
        parser.frames.push(ParseFrame::Stmt(StmtFrame::ParseBlock));
        return Ok(());
    }
    let saved_xnest = parser.xnest;
    parser.xnest = -1_i32;
    if parser.cur().kind == LexKind::KwRange {
        let rkw = parser.bump();
        let range_node = parser.alloc_node(Node::RangeClause, rkw.start, rkw.end);
        parser.frames.push(ParseFrame::For(ForFrame::AfterRangeRhs {
            for_node,
            range_node,
            range_last: NONE_NODE,
            saved_xnest,
        }));
        parser
            .frames
            .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
        return Ok(());
    }
    if parser.cur().kind == LexKind::Semi {
        let semi = parser.bump();
        let clause = parser.alloc_node(Node::ForClause, semi.start, semi.end);
        ForPass(parser).step_for_clause_cond(for_node, clause, NONE_NODE, saved_xnest);
        return Ok(());
    }
    parser
        .frames
        .push(ParseFrame::For(ForFrame::AfterFirstExpr {
            for_node,
            lhs_list: NONE_NODE,
            lhs_last: NONE_NODE,
            saved_xnest,
        }));
    parser
        .frames
        .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
    Ok(())
}

/// Stateful pass wrapper for `parser_for.rs` methods over [`GoParser`].
struct ForPass<'a, 'src, 'buf>(&'a mut GoParser<'src, 'buf>);

impl ForPass<'_, '_, '_> {
    /// Continue `for` header after first expression, distinguishing `range` vs `for_clause` vs `cond`.
    fn step_for_after_first_expr(
        &mut self,
        for_node: u32,
        mut lhs_list: u32,
        mut lhs_last: u32,
        saved_xnest: i32,
    ) -> Result<(), ByteSpan> {
        let expr = self.0.pop_val()?;
        let (expr_start, expr_end) = self
            .0
            .draft
            .get(schemas::u32_to_usize(expr))
            .map_or((0_u32, 0_u32), |node| (node.start, node.end));

        if self.0.cur().kind == LexKind::Comma {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            if lhs_list == NONE_NODE {
                lhs_list = self
                    .0
                    .alloc_node(Node::ExpressionList, expr_start, expr_end);
            }
            self.0
                .append_child(lhs_list, &mut lhs_last, expr, Role::None);
            self.0
                .frames
                .push(ParseFrame::For(ForFrame::AfterFirstExpr {
                    for_node,
                    lhs_list,
                    lhs_last,
                    saved_xnest,
                }));
            self.0
                .frames
                .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }

        if matches!(self.0.cur().kind, LexKind::Define | LexKind::Assign)
            && self.0.peek(1_usize).kind == LexKind::KwRange
        {
            let op_tok = if self.0.cur().kind == LexKind::Define {
                Token::Define
            } else {
                Token::Assign
            };
            self.0.pos = self.0.pos.saturating_add(2_usize);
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
            let range_node = self.0.alloc_node(Node::RangeClause, list_start, expr_end);
            self.0.set_op(range_node, op_tok);
            let mut range_last = NONE_NODE;
            self.0
                .append_child(range_node, &mut range_last, lhs_list, Role::Left);
            self.0.frames.push(ParseFrame::For(ForFrame::AfterRangeRhs {
                for_node,
                range_node,
                range_last,
                saved_xnest,
            }));
            self.0
                .frames
                .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }

        self.0.values.push(expr);
        self.0.frames.push(ParseFrame::For(ForFrame::AfterSimple {
            for_node,
            saved_xnest,
        }));
        parser_stmt::step_simple_stmt_after_first(self.0, lhs_list, lhs_last)
    }

    /// Handle `for` after finishing initial simple statement (`;` -> `ForClause`, `{` -> cond loop).
    fn step_for_after_simple(&mut self, for_node: u32, saved_xnest: i32) -> Result<(), ByteSpan> {
        let first = self.0.pop_val()?;
        if self.0.cur().kind == LexKind::Semi {
            let semi = self.0.bump();
            let start = self
                .0
                .draft
                .get(schemas::u32_to_usize(first))
                .map_or(semi.start, |node| node.start);
            let clause = self.0.alloc_node(Node::ForClause, start, semi.end);
            let mut clause_last = NONE_NODE;
            self.0
                .append_child(clause, &mut clause_last, first, Role::Initializer);
            self.0.set_end(clause, semi.end);
            self.step_for_clause_cond(for_node, clause, clause_last, saved_xnest);
            return Ok(());
        }
        let cond = parser_stmt::unwrap_expr_stmt(self.0, first)?;
        let mut for_last = NONE_NODE;
        self.0
            .append_child(for_node, &mut for_last, cond, Role::None);
        self.0.xnest = saved_xnest;
        self.0.frames.push(ParseFrame::For(ForFrame::FinishBody {
            for_node,
            last_child: for_last,
        }));
        self.0.frames.push(ParseFrame::Stmt(StmtFrame::ParseBlock));
        Ok(())
    }

    /// Parse optional `condition` inside `ForClause` followed by `;`.
    fn step_for_clause_cond(
        &mut self,
        for_node: u32,
        clause: u32,
        clause_last: u32,
        saved_xnest: i32,
    ) {
        if self.0.cur().kind == LexKind::Semi {
            let semi = self.0.bump();
            self.0.set_end(clause, semi.end);
            if self.0.cur().kind == LexKind::Lbrace {
                let mut for_last = NONE_NODE;
                self.0
                    .append_child(for_node, &mut for_last, clause, Role::None);
                self.0.xnest = saved_xnest;
                self.0.frames.push(ParseFrame::For(ForFrame::FinishBody {
                    for_node,
                    last_child: for_last,
                }));
                self.0.frames.push(ParseFrame::Stmt(StmtFrame::ParseBlock));
                return;
            }
            self.0
                .frames
                .push(ParseFrame::For(ForFrame::ClauseAfterUpdate {
                    for_node,
                    clause,
                    clause_last,
                    saved_xnest,
                }));
            self.0
                .frames
                .push(ParseFrame::Stmt(StmtFrame::ParseSimpleStmt));
            return;
        }
        self.0
            .frames
            .push(ParseFrame::For(ForFrame::ClauseAfterCond {
                for_node,
                clause,
                clause_last,
                saved_xnest,
            }));
        self.0
            .frames
            .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
    }

    /// Parse optional `update` simple statement inside `ForClause`, then `Block` body.
    fn step_for_clause_update(
        &mut self,
        for_node: u32,
        clause: u32,
        clause_last: u32,
        saved_xnest: i32,
    ) {
        if self.0.cur().kind == LexKind::Lbrace {
            let mut for_last = NONE_NODE;
            self.0
                .append_child(for_node, &mut for_last, clause, Role::None);
            self.0.xnest = saved_xnest;
            self.0.frames.push(ParseFrame::For(ForFrame::FinishBody {
                for_node,
                last_child: for_last,
            }));
            self.0.frames.push(ParseFrame::Stmt(StmtFrame::ParseBlock));
            return;
        }
        self.0
            .frames
            .push(ParseFrame::For(ForFrame::ClauseAfterUpdate {
                for_node,
                clause,
                clause_last,
                saved_xnest,
            }));
        self.0
            .frames
            .push(ParseFrame::Stmt(StmtFrame::ParseSimpleStmt));
    }
}
