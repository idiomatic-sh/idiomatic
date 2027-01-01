//! Shared simple-statement, expression-statement unwrapping, and statement-list stop steps.

use crate::constants::{GO_ERR_ASSIGN_OP, GO_ERR_COND_EXPR, GO_ERR_EXPR_STMT};
use crate::parser_frames::GoParseFrame;
use crate::parser_state::GoParserState;
use crate::parser_stmt_frames::{GoExprFrame, GoStmtFrame, GoStmtListStop};
use crate::schema::{GoDraftNodeId, GoPrec, GoSyntaxMsg};
use crate::syntax::{Field, LexFlag, NodeKind};
use crate::tokens::{LexKind, Operator, Token};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::NodeIndex;
use ryo_parser::tree::types::SiblingLink;

/// Whether `kind` is an assignment or compound-assignment operator (`=`, `+=`, `-=`, etc.).
#[inline]
fn assign_op_token(kind: LexKind) -> Operator {
    if kind == LexKind::Assign {
        Operator::Token(Token::Assign)
    } else if kind == LexKind::AddAssign {
        Operator::Token(Token::AddAssign)
    } else if kind == LexKind::SubAssign {
        Operator::Token(Token::SubAssign)
    } else if kind == LexKind::MulAssign {
        Operator::Token(Token::MulAssign)
    } else if kind == LexKind::QuoAssign {
        Operator::Token(Token::QuoAssign)
    } else if kind == LexKind::RemAssign {
        Operator::Token(Token::RemAssign)
    } else if kind == LexKind::AndAssign {
        Operator::Token(Token::AndAssign)
    } else if kind == LexKind::OrAssign {
        Operator::Token(Token::OrAssign)
    } else if kind == LexKind::XorAssign {
        Operator::Token(Token::XorAssign)
    } else if kind == LexKind::ShlAssign {
        Operator::Token(Token::ShlAssign)
    } else if kind == LexKind::ShrAssign {
        Operator::Token(Token::ShrAssign)
    } else if kind == LexKind::AndNotAssign {
        Operator::Token(Token::AndNotAssign)
    } else {
        Operator::None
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
    if node.kind() == NodeKind::ExpressionStatement
        && let Ok(SiblingLink::Node(inner)) = parser.draft.detach_first_child(stmt_idx)
    {
        Ok(GoDraftNodeId(u32::from(inner)))
    } else {
        Err(parser.err_here(GoSyntaxMsg(GO_ERR_COND_EXPR)))
    }
}

/// Whether `kind` stops the active `StatementList`.
#[inline]
pub(crate) fn is_stmt_list_stop(kind: LexKind, stop: GoStmtListStop) -> LexFlag {
    let matched = match stop {
        GoStmtListStop::Rbrace => matches!(kind, LexKind::Rbrace | LexKind::Eof),
        GoStmtListStop::CaseOrRbrace => matches!(
            kind,
            LexKind::KwCase | LexKind::KwDefault | LexKind::Rbrace | LexKind::Eof
        ),
    };
    if matched { LexFlag::Yes } else { LexFlag::No }
}

/// Start RHS `ExpressionList` for `AssignmentStatement` or `ShortVarDeclaration`.
pub(super) fn finish_assign_or_define(
    parser: &mut GoParserState<'_, '_>,
    mut lhs_list: GoDraftNodeId,
    lhs_last: GoDraftNodeId,
    expr: GoDraftNodeId,
    stmt_kind: NodeKind,
    op_tok: Token,
) {
    let span = parser.draft_span(expr);
    parser.advance();
    if lhs_list == GoDraftNodeId::NONE {
        lhs_list = parser.alloc_node(NodeKind::ExpressionList, span.start, span.end);
    }
    parser.append_final_child(lhs_list, lhs_last, expr, Field::None);
    let list_start = parser.draft_start_or(lhs_list, span.start);
    let stmt = parser.alloc_node(stmt_kind, list_start, span.end);
    parser.set_op(stmt, op_tok);
    parser.append_final_child(stmt, GoDraftNodeId::NONE, lhs_list, Field::Left);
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

    if parser.cur().kind == LexKind::Comma {
        parser.advance();
        if lhs_list == GoDraftNodeId::NONE {
            lhs_list = parser.alloc_node(NodeKind::ExpressionList, span.start, span.end);
        }
        lhs_last = parser.append_child(lhs_list, lhs_last, expr, Field::None);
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
        if next == LexKind::Inc || next == LexKind::Dec {
            let op_tok = parser.bump();
            let (node_kind, tok_kind) = if next == LexKind::Inc {
                (NodeKind::IncStatement, Token::Inc)
            } else {
                (NodeKind::DecStatement, Token::Dec)
            };
            let stmt = parser.alloc_node(node_kind, span.start, op_tok.end);
            parser.set_op(stmt, tok_kind);
            parser.append_final_child(stmt, GoDraftNodeId::NONE, expr, Field::None);
            parser.set_end(stmt, op_tok.end);
            parser.values.push(stmt);
            return Ok(());
        }
        if next == LexKind::Arrow {
            parser.advance();
            let send = parser.alloc_node(NodeKind::SendStatement, span.start, span.end);
            parser.set_op(send, Token::Arrow);
            parser.append_final_child(send, GoDraftNodeId::NONE, expr, Field::Channel);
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

    if parser.cur().kind == LexKind::Define {
        finish_assign_or_define(
            parser,
            lhs_list,
            lhs_last,
            expr,
            NodeKind::ShortVarDeclaration,
            Token::Define,
        );
        return Ok(());
    }
    if let Operator::Token(op_tok) = assign_op_token(parser.cur().kind) {
        finish_assign_or_define(
            parser,
            lhs_list,
            lhs_last,
            expr,
            NodeKind::AssignmentStatement,
            op_tok,
        );
        return Ok(());
    }
    if lhs_list != GoDraftNodeId::NONE {
        return Err(parser.err_here(GoSyntaxMsg(GO_ERR_ASSIGN_OP)));
    }
    let expr_stmt = parser.alloc_node(NodeKind::ExpressionStatement, span.start, span.end);
    parser.append_final_child(expr_stmt, GoDraftNodeId::NONE, expr, Field::None);
    parser.values.push(expr_stmt);
    Ok(())
}
