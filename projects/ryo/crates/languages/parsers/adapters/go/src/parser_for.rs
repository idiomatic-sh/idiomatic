//! Iterative Go 1.24 `for`, `for_clause`, and `range_clause` loop parsing steps.

use crate::parser_frames::{GoExprFrame, GoForFrame, GoParseFrame, GoStmtFrame};
use crate::parser_state::GoParserState;
use crate::parser_stmt;
use crate::syntax::{GoField, GoNodeKind};
use crate::tokens::{GoLexKind, GoTokenKind};
use ryo_parser::{NO_NODE, ParseError};

/// Dispatch one `for`-loop [`GoForFrame`] step.
pub(crate) fn step(
    parser: &mut GoParserState<'_, '_>,
    frame: GoForFrame,
) -> Result<(), ParseError> {
    match frame {
        GoForFrame::AfterFirstExpr {
            for_node,
            lhs_list,
            lhs_last,
            saved_xnest,
        } => parser.step_for_after_first_expr(for_node, lhs_list, lhs_last, saved_xnest),
        GoForFrame::AfterSimple {
            for_node,
            saved_xnest,
        } => parser.step_for_after_simple(for_node, saved_xnest),
        GoForFrame::AfterRangeRhs {
            for_node,
            range_node,
            range_last,
            saved_xnest,
        } => {
            let rhs = parser.pop_val()?;
            parser.append_final_child(range_node, range_last, rhs, GoField::Right);
            let for_last = parser.append_child(for_node, NO_NODE, range_node, GoField::None);
            parser.xnest = saved_xnest;
            parser
                .frames
                .push(GoParseFrame::For(GoForFrame::FinishBody {
                    for_node,
                    last_child: for_last,
                }));
            parser
                .frames
                .push(GoParseFrame::Stmt(GoStmtFrame::ParseBlock));
            Ok(())
        }
        GoForFrame::ClauseAfterCond {
            for_node,
            clause,
            clause_last,
            saved_xnest,
        } => {
            let cond = parser.pop_val()?;
            let next_last = parser.append_child(clause, clause_last, cond, GoField::Condition);
            let semi = parser.expect(GoLexKind::Semi)?;
            parser.set_end(clause, u32::from(semi.end));
            parser.step_for_clause_update(for_node, clause, next_last, saved_xnest);
            Ok(())
        }
        GoForFrame::ClauseAfterUpdate {
            for_node,
            clause,
            clause_last,
            saved_xnest,
        } => {
            let upd = parser.pop_val()?;
            parser.append_final_child(clause, clause_last, upd, GoField::Update);
            let for_last = parser.append_child(for_node, NO_NODE, clause, GoField::None);
            parser.xnest = saved_xnest;
            parser
                .frames
                .push(GoParseFrame::For(GoForFrame::FinishBody {
                    for_node,
                    last_child: for_last,
                }));
            parser
                .frames
                .push(GoParseFrame::Stmt(GoStmtFrame::ParseBlock));
            Ok(())
        }
        GoForFrame::FinishBody {
            for_node,
            last_child,
        } => {
            let body = parser.pop_val()?;
            parser.append_final_child(for_node, last_child, body, GoField::Body);
            parser.values.push(for_node);
            Ok(())
        }
    }
}

/// Start parsing `for [cond | for_clause | range_clause] { ... }`.
pub(crate) fn start_for_stmt(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let kw = parser.expect(GoLexKind::KwFor)?;
    let for_node = parser.alloc_node(
        GoNodeKind::ForStatement,
        u32::from(kw.start),
        u32::from(kw.end),
    );
    if parser.cur().kind == GoLexKind::Lbrace {
        parser
            .frames
            .push(GoParseFrame::For(GoForFrame::FinishBody {
                for_node,
                last_child: NO_NODE,
            }));
        parser
            .frames
            .push(GoParseFrame::Stmt(GoStmtFrame::ParseBlock));
        return Ok(());
    }
    let saved_xnest = parser.xnest;
    parser.xnest = -1_i32;
    if parser.cur().kind == GoLexKind::KwRange {
        let rkw = parser.bump();
        let range_node = parser.alloc_node(
            GoNodeKind::RangeClause,
            u32::from(rkw.start),
            u32::from(rkw.end),
        );
        parser
            .frames
            .push(GoParseFrame::For(GoForFrame::AfterRangeRhs {
                for_node,
                range_node,
                range_last: NO_NODE,
                saved_xnest,
            }));
        parser
            .frames
            .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
        return Ok(());
    }
    if parser.cur().kind == GoLexKind::Semi {
        let semi = parser.bump();
        let clause = parser.alloc_node(
            GoNodeKind::ForClause,
            u32::from(semi.start),
            u32::from(semi.end),
        );
        parser.step_for_clause_cond(for_node, clause, NO_NODE, saved_xnest);
        return Ok(());
    }
    parser
        .frames
        .push(GoParseFrame::For(GoForFrame::AfterFirstExpr {
            for_node,
            lhs_list: NO_NODE,
            lhs_last: NO_NODE,
            saved_xnest,
        }));
    parser
        .frames
        .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
    Ok(())
}

/// Internal `for`-loop step operations implemented directly on [`GoParserState`].
trait GoForStep {
    /// Continue `for` header after first expression, distinguishing `range` vs `for_clause` vs `cond`.
    fn step_for_after_first_expr(
        &mut self,
        for_node: u32,
        lhs_list: u32,
        lhs_last: u32,
        saved_xnest: i32,
    ) -> Result<(), ParseError>;
    /// Handle `for` after finishing initial simple statement (`;` -> `ForClause`, `{` -> cond loop).
    fn step_for_after_simple(&mut self, for_node: u32, saved_xnest: i32) -> Result<(), ParseError>;
    /// Parse optional `condition` inside `ForClause` followed by `;`.
    fn step_for_clause_cond(
        &mut self,
        for_node: u32,
        clause: u32,
        clause_last: u32,
        saved_xnest: i32,
    );
    /// Parse optional `update` simple statement inside `ForClause`, then `Block` body.
    fn step_for_clause_update(
        &mut self,
        for_node: u32,
        clause: u32,
        clause_last: u32,
        saved_xnest: i32,
    );
}

impl GoForStep for GoParserState<'_, '_> {
    fn step_for_after_first_expr(
        &mut self,
        for_node: u32,
        mut lhs_list: u32,
        mut lhs_last: u32,
        saved_xnest: i32,
    ) -> Result<(), ParseError> {
        let expr = self.pop_val()?;
        let (expr_start, expr_end) = self.draft_span(expr);

        if self.cur().kind == GoLexKind::Comma {
            self.pos = self.pos.saturating_add(1_usize);
            if lhs_list == NO_NODE {
                lhs_list = self.alloc_node(GoNodeKind::ExpressionList, expr_start, expr_end);
            }
            lhs_last = self.append_child(lhs_list, lhs_last, expr, GoField::None);
            self.frames
                .push(GoParseFrame::For(GoForFrame::AfterFirstExpr {
                    for_node,
                    lhs_list,
                    lhs_last,
                    saved_xnest,
                }));
            self.frames
                .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }

        if matches!(self.cur().kind, GoLexKind::Define | GoLexKind::Assign)
            && self.peek(1_usize).kind == GoLexKind::KwRange
        {
            let op_tok = if self.cur().kind == GoLexKind::Define {
                GoTokenKind::Define
            } else {
                GoTokenKind::Assign
            };
            self.pos = self.pos.saturating_add(2_usize);
            if lhs_list == NO_NODE {
                lhs_list = self.alloc_node(GoNodeKind::ExpressionList, expr_start, expr_end);
            }
            self.append_final_child(lhs_list, lhs_last, expr, GoField::None);
            let list_start = self.draft_start_or(lhs_list, expr_start);
            let range_node = self.alloc_node(GoNodeKind::RangeClause, list_start, expr_end);
            self.set_op(range_node, op_tok);
            let range_last = self.append_child(range_node, NO_NODE, lhs_list, GoField::Left);
            self.frames
                .push(GoParseFrame::For(GoForFrame::AfterRangeRhs {
                    for_node,
                    range_node,
                    range_last,
                    saved_xnest,
                }));
            self.frames
                .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }

        self.values.push(expr);
        self.frames.push(GoParseFrame::For(GoForFrame::AfterSimple {
            for_node,
            saved_xnest,
        }));
        parser_stmt::step_simple_stmt_after_first(self, lhs_list, lhs_last)
    }

    fn step_for_after_simple(&mut self, for_node: u32, saved_xnest: i32) -> Result<(), ParseError> {
        let first = self.pop_val()?;
        if self.cur().kind == GoLexKind::Semi {
            let semi = self.bump();
            let start = self.draft_start_or(first, u32::from(semi.start));
            let clause = self.alloc_node(GoNodeKind::ForClause, start, u32::from(semi.end));
            let clause_last = self.append_child(clause, NO_NODE, first, GoField::Initializer);
            self.set_end(clause, u32::from(semi.end));
            self.step_for_clause_cond(for_node, clause, clause_last, saved_xnest);
            return Ok(());
        }
        let cond = parser_stmt::unwrap_expr_stmt(self, first)?;
        let for_last = self.append_child(for_node, NO_NODE, cond, GoField::None);
        self.xnest = saved_xnest;
        self.frames.push(GoParseFrame::For(GoForFrame::FinishBody {
            for_node,
            last_child: for_last,
        }));
        self.frames
            .push(GoParseFrame::Stmt(GoStmtFrame::ParseBlock));
        Ok(())
    }

    fn step_for_clause_cond(
        &mut self,
        for_node: u32,
        clause: u32,
        clause_last: u32,
        saved_xnest: i32,
    ) {
        if self.cur().kind == GoLexKind::Semi {
            let semi = self.bump();
            self.set_end(clause, u32::from(semi.end));
            if self.cur().kind == GoLexKind::Lbrace {
                let for_last = self.append_child(for_node, NO_NODE, clause, GoField::None);
                self.xnest = saved_xnest;
                self.frames.push(GoParseFrame::For(GoForFrame::FinishBody {
                    for_node,
                    last_child: for_last,
                }));
                self.frames
                    .push(GoParseFrame::Stmt(GoStmtFrame::ParseBlock));
                return;
            }
            self.frames
                .push(GoParseFrame::For(GoForFrame::ClauseAfterUpdate {
                    for_node,
                    clause,
                    clause_last,
                    saved_xnest,
                }));
            self.frames
                .push(GoParseFrame::Stmt(GoStmtFrame::ParseSimpleStmt));
            return;
        }
        self.frames
            .push(GoParseFrame::For(GoForFrame::ClauseAfterCond {
                for_node,
                clause,
                clause_last,
                saved_xnest,
            }));
        self.frames
            .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
    }

    fn step_for_clause_update(
        &mut self,
        for_node: u32,
        clause: u32,
        clause_last: u32,
        saved_xnest: i32,
    ) {
        if self.cur().kind == GoLexKind::Lbrace {
            let for_last = self.append_child(for_node, NO_NODE, clause, GoField::None);
            self.xnest = saved_xnest;
            self.frames.push(GoParseFrame::For(GoForFrame::FinishBody {
                for_node,
                last_child: for_last,
            }));
            self.frames
                .push(GoParseFrame::Stmt(GoStmtFrame::ParseBlock));
            return;
        }
        self.frames
            .push(GoParseFrame::For(GoForFrame::ClauseAfterUpdate {
                for_node,
                clause,
                clause_last,
                saved_xnest,
            }));
        self.frames
            .push(GoParseFrame::Stmt(GoStmtFrame::ParseSimpleStmt));
    }
}
