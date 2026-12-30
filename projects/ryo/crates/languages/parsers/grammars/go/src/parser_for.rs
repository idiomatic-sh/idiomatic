//! Iterative Go 1.24 `for`, `for_clause`, and `range_clause` loop parsing steps.

use crate::parser_frames::GoParseFrame;
use crate::parser_simple_stmt;
use crate::parser_state::GoParserState;
use crate::parser_stmt_frames::{GoExprFrame, GoForFrame, GoStmtFrame};
use crate::schema::{ExprNest, GoDraftNodeId, GoPrec, GoTokPos};
use crate::syntax::{GoField, GoNodeKind};
use crate::tokens::{GoLexKind, GoTokenKind};
use ryo_parser::ParseError;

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
        } => step_for_after_first_expr(parser, for_node, lhs_list, lhs_last, saved_xnest),
        GoForFrame::AfterSimple {
            for_node,
            saved_xnest,
        } => step_for_after_simple(parser, for_node, saved_xnest),
        GoForFrame::AfterRangeRhs {
            for_node,
            range_node,
            range_last,
            saved_xnest,
        } => {
            let rhs = parser.pop_val()?;
            parser.append_final_child(range_node, range_last, rhs, GoField::Right);
            let for_last =
                parser.append_child(for_node, GoDraftNodeId::NONE, range_node, GoField::None);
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
            parser.set_end(clause, semi.end);
            step_for_clause_update(parser, for_node, clause, next_last, saved_xnest);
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
            let for_last =
                parser.append_child(for_node, GoDraftNodeId::NONE, clause, GoField::None);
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
    let for_node = parser.alloc_node(GoNodeKind::ForStatement, kw.start, kw.end);
    if parser.cur().kind == GoLexKind::Lbrace {
        parser
            .frames
            .push(GoParseFrame::For(GoForFrame::FinishBody {
                for_node,
                last_child: GoDraftNodeId::NONE,
            }));
        parser
            .frames
            .push(GoParseFrame::Stmt(GoStmtFrame::ParseBlock));
        return Ok(());
    }
    let saved_xnest = parser.xnest;
    parser.xnest = ExprNest::HEADER;
    if parser.cur().kind == GoLexKind::KwRange {
        let rkw = parser.bump();
        let range_node = parser.alloc_node(GoNodeKind::RangeClause, rkw.start, rkw.end);
        parser
            .frames
            .push(GoParseFrame::For(GoForFrame::AfterRangeRhs {
                for_node,
                range_node,
                range_last: GoDraftNodeId::NONE,
                saved_xnest,
            }));
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
            min_prec: GoPrec::MIN,
        }));
        return Ok(());
    }
    if parser.cur().kind == GoLexKind::Semi {
        let semi = parser.bump();
        let clause = parser.alloc_node(GoNodeKind::ForClause, semi.start, semi.end);
        step_for_clause_cond(parser, for_node, clause, GoDraftNodeId::NONE, saved_xnest);
        return Ok(());
    }
    parser
        .frames
        .push(GoParseFrame::For(GoForFrame::AfterFirstExpr {
            for_node,
            lhs_list: GoDraftNodeId::NONE,
            lhs_last: GoDraftNodeId::NONE,
            saved_xnest,
        }));
    parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
        min_prec: GoPrec::MIN,
    }));
    Ok(())
}

/// Continue `for` header after first expression, distinguishing `range` vs `for_clause` vs `cond`.
pub(super) fn step_for_after_first_expr(
    parser: &mut GoParserState<'_, '_>,
    for_node: GoDraftNodeId,
    mut lhs_list: GoDraftNodeId,
    mut lhs_last: GoDraftNodeId,
    saved_xnest: ExprNest,
) -> Result<(), ParseError> {
    let expr = parser.pop_val()?;
    let span = parser.draft_span(expr);

    if parser.cur().kind == GoLexKind::Comma {
        parser.advance();
        if lhs_list == GoDraftNodeId::NONE {
            lhs_list = parser.alloc_node(GoNodeKind::ExpressionList, span.start, span.end);
        }
        lhs_last = parser.append_child(lhs_list, lhs_last, expr, GoField::None);
        parser
            .frames
            .push(GoParseFrame::For(GoForFrame::AfterFirstExpr {
                for_node,
                lhs_list,
                lhs_last,
                saved_xnest,
            }));
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
            min_prec: GoPrec::MIN,
        }));
        return Ok(());
    }

    if matches!(parser.cur().kind, GoLexKind::Define | GoLexKind::Assign)
        && parser.peek(GoTokPos(1_usize)).kind == GoLexKind::KwRange
    {
        let op_tok = if parser.cur().kind == GoLexKind::Define {
            GoTokenKind::Define
        } else {
            GoTokenKind::Assign
        };
        parser.pos = parser.pos.add_two();
        if lhs_list == GoDraftNodeId::NONE {
            lhs_list = parser.alloc_node(GoNodeKind::ExpressionList, span.start, span.end);
        }
        parser.append_final_child(lhs_list, lhs_last, expr, GoField::None);
        let list_start = parser.draft_start_or(lhs_list, span.start);
        let range_node = parser.alloc_node(GoNodeKind::RangeClause, list_start, span.end);
        parser.set_op(range_node, op_tok);
        let range_last =
            parser.append_child(range_node, GoDraftNodeId::NONE, lhs_list, GoField::Left);
        parser
            .frames
            .push(GoParseFrame::For(GoForFrame::AfterRangeRhs {
                for_node,
                range_node,
                range_last,
                saved_xnest,
            }));
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
            min_prec: GoPrec::MIN,
        }));
        return Ok(());
    }

    parser.values.push(expr);
    parser
        .frames
        .push(GoParseFrame::For(GoForFrame::AfterSimple {
            for_node,
            saved_xnest,
        }));
    parser_simple_stmt::step_simple_stmt_after_first(parser, lhs_list, lhs_last)
}

/// Handle `for` after finishing initial simple statement (`;` -> `ForClause`, `{` -> cond loop).
pub(super) fn step_for_after_simple(
    parser: &mut GoParserState<'_, '_>,
    for_node: GoDraftNodeId,
    saved_xnest: ExprNest,
) -> Result<(), ParseError> {
    let first = parser.pop_val()?;
    if parser.cur().kind == GoLexKind::Semi {
        let semi = parser.bump();
        let start = parser.draft_start_or(first, semi.start);
        let clause = parser.alloc_node(GoNodeKind::ForClause, start, semi.end);
        let clause_last =
            parser.append_child(clause, GoDraftNodeId::NONE, first, GoField::Initializer);
        parser.set_end(clause, semi.end);
        step_for_clause_cond(parser, for_node, clause, clause_last, saved_xnest);
        return Ok(());
    }
    let cond = parser_simple_stmt::unwrap_expr_stmt(parser, first)?;
    let for_last = parser.append_child(for_node, GoDraftNodeId::NONE, cond, GoField::None);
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

/// Parse optional `condition` inside `ForClause` followed by `;`.
pub(super) fn step_for_clause_cond(
    parser: &mut GoParserState<'_, '_>,
    for_node: GoDraftNodeId,
    clause: GoDraftNodeId,
    clause_last: GoDraftNodeId,
    saved_xnest: ExprNest,
) {
    if parser.cur().kind == GoLexKind::Semi {
        let semi = parser.bump();
        parser.set_end(clause, semi.end);
        if parser.cur().kind == GoLexKind::Lbrace {
            let for_last =
                parser.append_child(for_node, GoDraftNodeId::NONE, clause, GoField::None);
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
            return;
        }
        parser
            .frames
            .push(GoParseFrame::For(GoForFrame::ClauseAfterUpdate {
                for_node,
                clause,
                clause_last,
                saved_xnest,
            }));
        parser
            .frames
            .push(GoParseFrame::Stmt(GoStmtFrame::ParseSimpleStmt));
        return;
    }
    parser
        .frames
        .push(GoParseFrame::For(GoForFrame::ClauseAfterCond {
            for_node,
            clause,
            clause_last,
            saved_xnest,
        }));
    parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
        min_prec: GoPrec::MIN,
    }));
}

/// Parse optional `update` simple statement inside `ForClause`, then `Block` body.
pub(super) fn step_for_clause_update(
    parser: &mut GoParserState<'_, '_>,
    for_node: GoDraftNodeId,
    clause: GoDraftNodeId,
    clause_last: GoDraftNodeId,
    saved_xnest: ExprNest,
) {
    if parser.cur().kind == GoLexKind::Lbrace {
        let for_last = parser.append_child(for_node, GoDraftNodeId::NONE, clause, GoField::None);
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
        return;
    }
    parser
        .frames
        .push(GoParseFrame::For(GoForFrame::ClauseAfterUpdate {
            for_node,
            clause,
            clause_last,
            saved_xnest,
        }));
    parser
        .frames
        .push(GoParseFrame::Stmt(GoStmtFrame::ParseSimpleStmt));
}
