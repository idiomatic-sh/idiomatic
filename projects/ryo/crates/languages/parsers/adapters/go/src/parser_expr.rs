//! Iterative Pratt Go 1.24 expression list, prefix, unary, binary, and selector/assertion parsing.

use crate::constants::{
    GO_ERR_EXPR, GO_ERR_EXPR_FRAME, GO_ERR_POSTFIX_OPERAND, GO_ERR_TYPE_ASSERT_OUTSIDE_SWITCH,
    GO_IDENT_FALSE, GO_IDENT_IOTA, GO_IDENT_NIL, GO_IDENT_TRUE,
};
use crate::parser_frames::{
    GoCallableBodyRule, GoDeclFrame, GoParamFrame, GoParseFrame, GoTypeFrame,
};
use crate::parser_lookahead;
use crate::parser_postfix;
use crate::parser_state::GoParserState;
use crate::parser_stmt_frames::{GoExprFrame, GoPostfixFrame, GoSwitchGuardCtx};
use crate::parser_types;
use crate::schema::{ExprNest, GoDraftNodeId, GoPrec, GoSyntaxMsg, GoTokPos};
use crate::syntax::{Field, LexFlag, NodeKind};
use crate::tokens::{LexKind, Operator, Token};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::{NodeIndex, SOURCE_OFFSET_ZERO};

/// Binary operator precedence (1..=5) and vocabulary [`Token`] for Go expressions.
#[derive(Clone, Copy)]
enum GoBinaryOp {
    /// Not a binary operator.
    None,
    /// Binary operator with Go precedence level `1..=5` and vocabulary token.
    Op {
        /// Precedence level (`1` = `||`, `2` = `&&`, `3` = cmp, `4` = add, `5` = mul).
        prec: GoPrec,
        /// Vocabulary operator token.
        tok: Token,
    },
}

/// Classify `kind` as a Go binary operator with its precedence level.
#[inline]
fn classify_binary_op(kind: LexKind) -> GoBinaryOp {
    if kind == LexKind::Lor {
        GoBinaryOp::Op {
            prec: GoPrec(1_u8),
            tok: Token::Lor,
        }
    } else if kind == LexKind::Land {
        GoBinaryOp::Op {
            prec: GoPrec(2_u8),
            tok: Token::Land,
        }
    } else if kind == LexKind::Eql {
        GoBinaryOp::Op {
            prec: GoPrec(3_u8),
            tok: Token::Eql,
        }
    } else if kind == LexKind::Neq {
        GoBinaryOp::Op {
            prec: GoPrec(3_u8),
            tok: Token::Neq,
        }
    } else if kind == LexKind::Lss {
        GoBinaryOp::Op {
            prec: GoPrec(3_u8),
            tok: Token::Lss,
        }
    } else if kind == LexKind::Leq {
        GoBinaryOp::Op {
            prec: GoPrec(3_u8),
            tok: Token::Leq,
        }
    } else if kind == LexKind::Gtr {
        GoBinaryOp::Op {
            prec: GoPrec(3_u8),
            tok: Token::Gtr,
        }
    } else if kind == LexKind::Geq {
        GoBinaryOp::Op {
            prec: GoPrec(3_u8),
            tok: Token::Geq,
        }
    } else {
        classify_arith_binary_op(kind)
    }
}

/// Classify arithmetic and bitwise Go binary operators (precedence 4 and 5).
#[inline]
fn classify_arith_binary_op(kind: LexKind) -> GoBinaryOp {
    if kind == LexKind::Add {
        GoBinaryOp::Op {
            prec: GoPrec(4_u8),
            tok: Token::Add,
        }
    } else if kind == LexKind::Sub {
        GoBinaryOp::Op {
            prec: GoPrec(4_u8),
            tok: Token::Sub,
        }
    } else if kind == LexKind::Or {
        GoBinaryOp::Op {
            prec: GoPrec(4_u8),
            tok: Token::Or,
        }
    } else if kind == LexKind::Xor {
        GoBinaryOp::Op {
            prec: GoPrec(4_u8),
            tok: Token::Xor,
        }
    } else if kind == LexKind::Mul {
        GoBinaryOp::Op {
            prec: GoPrec(5_u8),
            tok: Token::Mul,
        }
    } else if kind == LexKind::Quo {
        GoBinaryOp::Op {
            prec: GoPrec(5_u8),
            tok: Token::Quo,
        }
    } else if kind == LexKind::Rem {
        GoBinaryOp::Op {
            prec: GoPrec(5_u8),
            tok: Token::Rem,
        }
    } else if kind == LexKind::Shl {
        GoBinaryOp::Op {
            prec: GoPrec(5_u8),
            tok: Token::Shl,
        }
    } else if kind == LexKind::Shr {
        GoBinaryOp::Op {
            prec: GoPrec(5_u8),
            tok: Token::Shr,
        }
    } else if kind == LexKind::And {
        GoBinaryOp::Op {
            prec: GoPrec(5_u8),
            tok: Token::And,
        }
    } else if kind == LexKind::AndNot {
        GoBinaryOp::Op {
            prec: GoPrec(5_u8),
            tok: Token::AndNot,
        }
    } else {
        GoBinaryOp::None
    }
}

/// Classify `kind` as a Go unary prefix operator (`+`, `-`, `!`, `^`, `*`, `&`, `<-`).
#[inline]
fn classify_unary_op(kind: LexKind) -> Operator {
    if kind == LexKind::Add {
        Operator::Token(Token::Add)
    } else if kind == LexKind::Sub {
        Operator::Token(Token::Sub)
    } else if kind == LexKind::Not {
        Operator::Token(Token::Not)
    } else if kind == LexKind::Xor {
        Operator::Token(Token::Xor)
    } else if kind == LexKind::Mul {
        Operator::Token(Token::Mul)
    } else if kind == LexKind::And {
        Operator::Token(Token::And)
    } else if kind == LexKind::Arrow {
        Operator::Token(Token::Arrow)
    } else {
        Operator::None
    }
}

/// Dispatch one core Pratt expression [`GoExprFrame`] step.
pub(crate) fn step(
    parser: &mut GoParserState<'_, '_>,
    frame: GoExprFrame,
) -> Result<(), ParseError> {
    match frame {
        GoExprFrame::ParseList => {
            let start = parser.cur().start;
            let list = parser.alloc_node(NodeKind::ExpressionList, start, start);
            parser
                .frames
                .push(GoParseFrame::Expr(GoExprFrame::ListAfterItem {
                    list,
                    last_child: GoDraftNodeId::NONE,
                }));
            parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
                min_prec: GoPrec::MIN,
            }));
            Ok(())
        }
        GoExprFrame::ListAfterItem { list, last_child } => {
            let item = parser.pop_val()?;
            let next_last = parser.append_child(list, last_child, item, Field::None);
            if parser.cur().kind == LexKind::Comma {
                parser.advance();
                parser
                    .frames
                    .push(GoParseFrame::Expr(GoExprFrame::ListAfterItem {
                        list,
                        last_child: next_last,
                    }));
                parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
                    min_prec: GoPrec::MIN,
                }));
            } else {
                parser.values.push(list);
            }
            Ok(())
        }
        GoExprFrame::Parse { min_prec } => {
            parser
                .frames
                .push(GoParseFrame::Expr(GoExprFrame::Infix { min_prec }));
            parser
                .frames
                .push(GoParseFrame::Expr(GoExprFrame::ParsePrefix));
            Ok(())
        }
        GoExprFrame::ParsePrefix => start_prefix(parser),
        GoExprFrame::Infix { min_prec } => {
            if let GoBinaryOp::Op { prec, tok } = classify_binary_op(parser.cur().kind)
                && prec.0 >= min_prec.0
            {
                let lhs = parser.pop_val()?;
                parser.advance();
                parser
                    .frames
                    .push(GoParseFrame::Expr(GoExprFrame::Infix { min_prec }));
                parser
                    .frames
                    .push(GoParseFrame::Expr(GoExprFrame::FinishBinary {
                        lhs,
                        op: Operator::Token(tok),
                    }));
                parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
                    min_prec: GoPrec(prec.0.saturating_add(1_u8)),
                }));
            }
            Ok(())
        }
        GoExprFrame::FinishBinary { .. }
        | GoExprFrame::FinishUnary { .. }
        | GoExprFrame::Postfix
        | GoExprFrame::FinishParen { .. }
        | GoExprFrame::FinishTypeAssertion { .. } => step_finish_or_postfix(parser, frame),
    }
}

/// Dispatch binary/unary finish, postfix, parenthesized-expression, and type-assertion frames.
pub(super) fn step_finish_or_postfix(
    parser: &mut GoParserState<'_, '_>,
    frame: GoExprFrame,
) -> Result<(), ParseError> {
    match frame {
        GoExprFrame::FinishBinary { lhs, op } => {
            let rhs = parser.pop_val()?;
            let start = parser.draft_start_or(lhs, SOURCE_OFFSET_ZERO);
            let end = parser.draft_end_or(rhs, start);
            let bin = parser.alloc_node(NodeKind::BinaryExpression, start, end);
            parser.set_operator(bin, op);
            let after_lhs = parser.append_child(bin, GoDraftNodeId::NONE, lhs, Field::Left);
            parser.append_final_child(bin, after_lhs, rhs, Field::Right);
            parser.values.push(bin);
            Ok(())
        }
        GoExprFrame::FinishUnary { start, op } => {
            let operand = parser.pop_val()?;
            let end = parser.draft_end_or(operand, start);
            let unary = parser.alloc_node(NodeKind::UnaryExpression, start, end);
            parser.set_operator(unary, op);
            parser.append_final_child(unary, GoDraftNodeId::NONE, operand, Field::Operand);
            parser.values.push(unary);
            Ok(())
        }
        GoExprFrame::Postfix => step_postfix(parser),
        GoExprFrame::FinishParen { start, saved_xnest } => {
            let inner = parser.pop_val()?;
            parser.xnest = saved_xnest;
            let rp = parser.expect(LexKind::Rparen)?;
            let paren = parser.alloc_node(NodeKind::ParenthesizedExpression, start, rp.end);
            parser.append_final_child(paren, GoDraftNodeId::NONE, inner, Field::None);
            parser.set_end(paren, rp.end);
            parser.values.push(paren);
            parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
            Ok(())
        }
        GoExprFrame::FinishTypeAssertion {
            operand,
            saved_xnest,
        } => {
            let ty = parser.pop_val()?;
            parser.xnest = saved_xnest;
            let rp = parser.expect(LexKind::Rparen)?;
            let start = parser.draft_start_or(operand, SOURCE_OFFSET_ZERO);
            let assertion = parser.alloc_node(NodeKind::TypeAssertionExpression, start, rp.end);
            let after_op =
                parser.append_child(assertion, GoDraftNodeId::NONE, operand, Field::Operand);
            parser.append_final_child(assertion, after_op, ty, Field::Type);
            parser.set_end(assertion, rp.end);
            parser.values.push(assertion);
            parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
            Ok(())
        }
        GoExprFrame::ParseList
        | GoExprFrame::ListAfterItem { .. }
        | GoExprFrame::Parse { .. }
        | GoExprFrame::ParsePrefix
        | GoExprFrame::Infix { .. } => Err(parser.err_here(GoSyntaxMsg(GO_ERR_EXPR_FRAME))),
    }
}

/// Parse a unary prefix operator or primary expression atom.
pub(super) fn start_prefix(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let tok = parser.cur();
    if tok.kind == LexKind::Arrow && parser.peek(GoTokPos(1_usize)).kind == LexKind::KwChan {
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::ParseSimpleType));
        return Ok(());
    }
    let unary_op = classify_unary_op(tok.kind);
    if unary_op != Operator::None {
        parser.advance();
        parser
            .frames
            .push(GoParseFrame::Expr(GoExprFrame::FinishUnary {
                start: tok.start,
                op: unary_op,
            }));
        parser
            .frames
            .push(GoParseFrame::Expr(GoExprFrame::ParsePrefix));
        return Ok(());
    }
    if tok.kind == LexKind::Ident {
        parser.advance();
        let kind = match parser.tok_text(tok).0 {
            GO_IDENT_NIL => NodeKind::Nil,
            GO_IDENT_TRUE => NodeKind::True,
            GO_IDENT_FALSE => NodeKind::False,
            GO_IDENT_IOTA => NodeKind::Iota,
            _ => NodeKind::Identifier,
        };
        let node = parser.alloc_node(kind, tok.start, tok.end);
        parser.values.push(node);
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
        return Ok(());
    }
    if matches!(
        tok.kind,
        LexKind::IntLit | LexKind::FloatLit | LexKind::ImagLit | LexKind::RuneLit
    ) {
        parser.advance();
        let kind = if tok.kind == LexKind::IntLit {
            NodeKind::IntLiteral
        } else if tok.kind == LexKind::FloatLit {
            NodeKind::FloatLiteral
        } else if tok.kind == LexKind::ImagLit {
            NodeKind::ImaginaryLiteral
        } else {
            NodeKind::RuneLiteral
        };
        let node = parser.alloc_node(kind, tok.start, tok.end);
        parser.values.push(node);
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
        return Ok(());
    }
    if matches!(tok.kind, LexKind::StringLit | LexKind::RawStringLit) {
        parser.advance();
        let node = parser.emit_string_literal(tok);
        parser.values.push(node);
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
        return Ok(());
    }
    start_compound_prefix(parser)
}

/// Parse compound prefix expressions (`(...)`, `func`, `[...]T`, `struct`, `interface`, `map`, `chan`).
pub(super) fn start_compound_prefix(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let kind = parser.cur().kind;
    if kind == LexKind::Lparen {
        if parser_lookahead::is_paren_pure_type_conversion(parser) == LexFlag::Yes {
            parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
            parser
                .frames
                .push(GoParseFrame::Type(GoTypeFrame::ParseType));
            return Ok(());
        }
        let lp = parser.bump();
        let saved_xnest = parser.xnest;
        parser.xnest = ExprNest(parser.xnest.0.saturating_add(1_i32));
        parser
            .frames
            .push(GoParseFrame::Expr(GoExprFrame::FinishParen {
                start: lp.start,
                saved_xnest,
            }));
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
            min_prec: GoPrec::MIN,
        }));
        Ok(())
    } else if kind == LexKind::KwFunc {
        let has_body = parser_lookahead::func_after_idx_has_body(parser, parser.pos);
        let kw = parser.bump();
        let (node_kind, body_rule) = if has_body == LexFlag::Yes {
            (NodeKind::FuncLiteral, GoCallableBodyRule::Required)
        } else {
            (NodeKind::FunctionType, GoCallableBodyRule::Forbidden)
        };
        let node = parser.alloc_node(node_kind, kw.start, kw.end);
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
        parser
            .frames
            .push(GoParseFrame::Decl(GoDeclFrame::CallableAfterParams {
                callable: node,
                last_child: GoDraftNodeId::NONE,
                body_rule,
            }));
        parser
            .frames
            .push(GoParseFrame::Param(GoParamFrame::ParseParamList));
        Ok(())
    } else if kind == LexKind::Lbrack {
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
        parser_types::start_slice_or_array_type(parser)
    } else if kind == LexKind::KwStruct {
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
        parser_types::start_struct_type(parser)
    } else if kind == LexKind::KwInterface {
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
        parser_types::start_interface_type(parser)
    } else if matches!(kind, LexKind::KwMap | LexKind::KwChan) {
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::ParseSimpleType));
        Ok(())
    } else {
        Err(parser.err_here(GoSyntaxMsg(GO_ERR_EXPR)))
    }
}

/// Process one postfix operator (`.`, `[`, `(`, `{`) on top of `parser.values`.
pub(super) fn step_postfix(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let operand = parser.pop_val()?;
    let Ok(op_idx) = NodeIndex::try_from(operand.0) else {
        return Err(parser.err_here(GoSyntaxMsg(GO_ERR_POSTFIX_OPERAND)));
    };
    let Ok(&op_node) = parser.draft.get(op_idx) else {
        return Err(parser.err_here(GoSyntaxMsg(GO_ERR_POSTFIX_OPERAND)));
    };
    let op_start = op_node.start();
    let op_kind = op_node.kind();

    let next_kind = parser.cur().kind;
    if next_kind == LexKind::Period {
        if parser.peek(GoTokPos(1_usize)).kind == LexKind::Lparen
            && parser.peek(GoTokPos(2_usize)).kind == LexKind::KwType
            && parser.peek(GoTokPos(3_usize)).kind == LexKind::Rparen
        {
            if parser.guard_ctx == GoSwitchGuardCtx::TypeSwitchGuard {
                parser.values.push(operand);
                return Ok(());
            }
            return Err(parser.err_here(GoSyntaxMsg(GO_ERR_TYPE_ASSERT_OUTSIDE_SWITCH)));
        }
        parser.advance();
        if parser.cur().kind == LexKind::Lparen {
            parser.advance();
            let saved_xnest = parser.xnest;
            parser.xnest = ExprNest(parser.xnest.0.saturating_add(1_i32));
            parser
                .frames
                .push(GoParseFrame::Expr(GoExprFrame::FinishTypeAssertion {
                    operand,
                    saved_xnest,
                }));
            parser
                .frames
                .push(GoParseFrame::Type(GoTypeFrame::ParseType));
            return Ok(());
        }
        let fld_tok = parser.expect(LexKind::Ident)?;
        let sel = parser.alloc_node(NodeKind::SelectorExpression, op_start, fld_tok.end);
        let fld = parser.alloc_node(NodeKind::FieldIdentifier, fld_tok.start, fld_tok.end);
        let after_op = parser.append_child(sel, GoDraftNodeId::NONE, operand, Field::Operand);
        parser.append_final_child(sel, after_op, fld, Field::Field);
        parser.values.push(sel);
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
        Ok(())
    } else if next_kind == LexKind::Lbrack {
        parser_postfix::step_postfix_bracket(parser, operand, op_start)
    } else if next_kind == LexKind::Lparen {
        parser_postfix::step_postfix_call(parser, operand, op_start, op_kind)
    } else if next_kind == LexKind::Lbrace {
        let allow_complit = if matches!(
            op_kind,
            NodeKind::MapType
                | NodeKind::SliceType
                | NodeKind::ArrayType
                | NodeKind::ImplicitLengthArrayType
                | NodeKind::StructType
                | NodeKind::GenericType
        ) {
            LexFlag::Yes
        } else if matches!(op_kind, NodeKind::Identifier | NodeKind::SelectorExpression)
            && parser.xnest.0 >= 0_i32
        {
            parser_lookahead::convert_expr_to_type_node(parser, operand)
        } else {
            LexFlag::No
        };
        if allow_complit == LexFlag::No {
            parser.values.push(operand);
            return Ok(());
        }
        parser
            .frames
            .push(GoParseFrame::Postfix(GoPostfixFrame::FinishCompositeLit {
                ty: operand,
            }));
        parser
            .frames
            .push(GoParseFrame::Postfix(GoPostfixFrame::ParseLiteralValue));
        Ok(())
    } else {
        parser.values.push(operand);
        Ok(())
    }
}
