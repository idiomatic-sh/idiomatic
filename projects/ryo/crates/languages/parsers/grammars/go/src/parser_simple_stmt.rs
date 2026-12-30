//! Shared simple-statement, expression-statement unwrapping, and statement-list stop steps.

use crate::constants::{GO_ERR_ASSIGN_OP, GO_ERR_COND_EXPR, GO_ERR_EXPR_STMT};
use crate::parser_frames::GoParseFrame;
use crate::parser_state::GoParserState;
use crate::parser_stmt_frames::{GoExprFrame, GoStmtFrame, GoStmtListStop};
use crate::schema::{GoDraftNodeId, GoPrec, GoSyntaxMsg};
use crate::syntax::{GoField, GoFlag, GoNodeKind};
use crate::tokens::{GoLexKind, GoOperator, GoTokenKind};
use ryo_parser::{NodeIndex, ParseError, SiblingLink};

/// Whether `kind` is an assignment or compound-assignment operator (`=`, `+=`, `-=`, etc.).
#[inline]
fn assign_op_token(kind: GoLexKind) -> GoOperator {
    if kind == GoLexKind::Assign {
        GoOperator::Token(GoTokenKind::Assign)
    } else if kind == GoLexKind::AddAssign {
        GoOperator::Token(GoTokenKind::AddAssign)
    } else if kind == GoLexKind::SubAssign {
        GoOperator::Token(GoTokenKind::SubAssign)
    } else if kind == GoLexKind::MulAssign {
        GoOperator::Token(GoTokenKind::MulAssign)
    } else if kind == GoLexKind::QuoAssign {
        GoOperator::Token(GoTokenKind::QuoAssign)
    } else if kind == GoLexKind::RemAssign {
        GoOperator::Token(GoTokenKind::RemAssign)
    } else if kind == GoLexKind::AndAssign {
        GoOperator::Token(GoTokenKind::AndAssign)
    } else if kind == GoLexKind::OrAssign {
        GoOperator::Token(GoTokenKind::OrAssign)
    } else if kind == GoLexKind::XorAssign {
        GoOperator::Token(GoTokenKind::XorAssign)
    } else if kind == GoLexKind::ShlAssign {
        GoOperator::Token(GoTokenKind::ShlAssign)
    } else if kind == GoLexKind::ShrAssign {
        GoOperator::Token(GoTokenKind::ShrAssign)
    } else if kind == GoLexKind::AndNotAssign {
        GoOperator::Token(GoTokenKind::AndNotAssign)
    } else {
        GoOperator::None
    }
}

/// Unwrap an `ExpressionStatement` into its inner expression node, or error if not an expression statement.
pub(crate) fn unwrap_expr_stmt(
    parser: &mut GoParserState<'_, '_>,
    stmt: GoDraftNodeId,
) -> Result<GoDraftNodeId, ParseError> {
    let Ok(stmt_idx) = NodeIndex::try_from(stmt.0) else {
        return Err(parser.err_here(GoSyntaxMsg(GO_ERR_EXPR_STMT)));
    };
    let Ok(&node) = parser.draft.get(stmt_idx) else {
        return Err(parser.err_here(GoSyntaxMsg(GO_ERR_EXPR_STMT)));
    };
    if node.kind() == GoNodeKind::ExpressionStatement
        && let Ok(SiblingLink::Node(inner)) = parser.draft.detach_first_child(stmt_idx)
    {
        Ok(GoDraftNodeId(u32::from(inner)))
    } else {
        Err(parser.err_here(GoSyntaxMsg(GO_ERR_COND_EXPR)))
    }
}

/// Whether `kind` stops the active `StatementList`.
#[inline]
pub(crate) fn is_stmt_list_stop(kind: GoLexKind, stop: GoStmtListStop) -> GoFlag {
    let matched = match stop {
        GoStmtListStop::Rbrace => matches!(kind, GoLexKind::Rbrace | GoLexKind::Eof),
        GoStmtListStop::CaseOrRbrace => matches!(
            kind,
            GoLexKind::KwCase | GoLexKind::KwDefault | GoLexKind::Rbrace | GoLexKind::Eof
        ),
    };
    if matched { GoFlag::Yes } else { GoFlag::No }
}

/// Start RHS `ExpressionList` for `AssignmentStatement` or `ShortVarDeclaration`.
pub(super) fn finish_assign_or_define(
    parser: &mut GoParserState<'_, '_>,
    mut lhs_list: GoDraftNodeId,
    lhs_last: GoDraftNodeId,
    expr: GoDraftNodeId,
    stmt_kind: GoNodeKind,
    op_tok: GoTokenKind,
) {
    let span = parser.draft_span(expr);
    parser.advance();
    if lhs_list == GoDraftNodeId::NONE {
        lhs_list = parser.alloc_node(GoNodeKind::ExpressionList, span.start, span.end);
    }
    parser.append_final_child(lhs_list, lhs_last, expr, GoField::None);
    let list_start = parser.draft_start_or(lhs_list, span.start);
    let stmt = parser.alloc_node(stmt_kind, list_start, span.end);
    parser.set_op(stmt, op_tok);
    parser.append_final_child(stmt, GoDraftNodeId::NONE, lhs_list, GoField::Left);
    parser
        .frames
        .push(GoParseFrame::Stmt(GoStmtFrame::FinishAssign {
            stmt,
            lhs: lhs_list,
        }));
    parser
        .frames
        .push(GoParseFrame::Expr(GoExprFrame::ParseList));
}

/// Finish simple statement after an expression (handling `,`, `++`, `--`, `<-`, `:=`, `=`/`op=`).
pub(crate) fn step_simple_stmt_after_first(
    parser: &mut GoParserState<'_, '_>,
    mut lhs_list: GoDraftNodeId,
    mut lhs_last: GoDraftNodeId,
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
            .push(GoParseFrame::Stmt(GoStmtFrame::SimpleAfterFirst {
                lhs_list,
                lhs_last,
            }));
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
            min_prec: GoPrec::MIN,
        }));
        return Ok(());
    }

    if lhs_list == GoDraftNodeId::NONE {
        let next = parser.cur().kind;
        if next == GoLexKind::Inc || next == GoLexKind::Dec {
            let op_tok = parser.bump();
            let (node_kind, tok_kind) = if next == GoLexKind::Inc {
                (GoNodeKind::IncStatement, GoTokenKind::Inc)
            } else {
                (GoNodeKind::DecStatement, GoTokenKind::Dec)
            };
            let stmt = parser.alloc_node(node_kind, span.start, op_tok.end);
            parser.set_op(stmt, tok_kind);
            parser.append_final_child(stmt, GoDraftNodeId::NONE, expr, GoField::None);
            parser.set_end(stmt, op_tok.end);
            parser.values.push(stmt);
            return Ok(());
        }
        if next == GoLexKind::Arrow {
            parser.advance();
            let send = parser.alloc_node(GoNodeKind::SendStatement, span.start, span.end);
            parser.set_op(send, GoTokenKind::Arrow);
            parser.append_final_child(send, GoDraftNodeId::NONE, expr, GoField::Channel);
            parser
                .frames
                .push(GoParseFrame::Stmt(GoStmtFrame::FinishSend {
                    send,
                    channel: expr,
                }));
            parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
                min_prec: GoPrec::MIN,
            }));
            return Ok(());
        }
    }

    if parser.cur().kind == GoLexKind::Define {
        finish_assign_or_define(
            parser,
            lhs_list,
            lhs_last,
            expr,
            GoNodeKind::ShortVarDeclaration,
            GoTokenKind::Define,
        );
        return Ok(());
    }
    if let GoOperator::Token(op_tok) = assign_op_token(parser.cur().kind) {
        finish_assign_or_define(
            parser,
            lhs_list,
            lhs_last,
            expr,
            GoNodeKind::AssignmentStatement,
            op_tok,
        );
        return Ok(());
    }
    if lhs_list != GoDraftNodeId::NONE {
        return Err(parser.err_here(GoSyntaxMsg(GO_ERR_ASSIGN_OP)));
    }
    let expr_stmt = parser.alloc_node(GoNodeKind::ExpressionStatement, span.start, span.end);
    parser.append_final_child(expr_stmt, GoDraftNodeId::NONE, expr, GoField::None);
    parser.values.push(expr_stmt);
    Ok(())
}
