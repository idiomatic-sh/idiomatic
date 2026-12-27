//! Iterative Pratt Go 1.24 expression list, prefix, unary, binary, and selector/assertion parsing.

use super::super::constants::NONE_NODE;
use super::super::schemas;
use super::super::types::{DecodedNodeKind, LexKind, OpLookup};
use super::parser::GoParser;
use super::parser_frames::{
    CallableBodyRule, DeclFrame, ExprFrame, ParamFrame, ParseFrame, PostfixFrame, SwitchGuardCtx,
    TypeFrame,
};
use super::{parser_lookahead, parser_postfix, parser_types};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSpan, Flag};

/// Binary operator precedence (1..=5) and vocabulary [`Token`] for Go expressions.
#[derive(Clone, Copy)]
enum BinaryOp {
    /// Not a binary operator.
    None,
    /// Binary operator with Go precedence level `1..=5` and vocabulary token.
    Op {
        /// Precedence level (`1` = `||`, `2` = `&&`, `3` = cmp, `4` = add, `5` = mul).
        prec: u8,
        /// Vocabulary operator token.
        tok: Token,
    },
}

/// Classify `kind` as a Go binary operator with its precedence level.
#[inline]
fn classify_binary_op(kind: LexKind) -> BinaryOp {
    if kind == LexKind::Lor {
        BinaryOp::Op {
            prec: 1_u8,
            tok: Token::Lor,
        }
    } else if kind == LexKind::Land {
        BinaryOp::Op {
            prec: 2_u8,
            tok: Token::Land,
        }
    } else if kind == LexKind::Eql {
        BinaryOp::Op {
            prec: 3_u8,
            tok: Token::Eql,
        }
    } else if kind == LexKind::Neq {
        BinaryOp::Op {
            prec: 3_u8,
            tok: Token::Neq,
        }
    } else if kind == LexKind::Lss {
        BinaryOp::Op {
            prec: 3_u8,
            tok: Token::Lss,
        }
    } else if kind == LexKind::Leq {
        BinaryOp::Op {
            prec: 3_u8,
            tok: Token::Leq,
        }
    } else if kind == LexKind::Gtr {
        BinaryOp::Op {
            prec: 3_u8,
            tok: Token::Gtr,
        }
    } else if kind == LexKind::Geq {
        BinaryOp::Op {
            prec: 3_u8,
            tok: Token::Geq,
        }
    } else {
        classify_arith_binary_op(kind)
    }
}

/// Classify arithmetic and bitwise Go binary operators (precedence 4 and 5).
#[inline]
fn classify_arith_binary_op(kind: LexKind) -> BinaryOp {
    if kind == LexKind::Add {
        BinaryOp::Op {
            prec: 4_u8,
            tok: Token::Add,
        }
    } else if kind == LexKind::Sub {
        BinaryOp::Op {
            prec: 4_u8,
            tok: Token::Sub,
        }
    } else if kind == LexKind::Or {
        BinaryOp::Op {
            prec: 4_u8,
            tok: Token::Or,
        }
    } else if kind == LexKind::Xor {
        BinaryOp::Op {
            prec: 4_u8,
            tok: Token::Xor,
        }
    } else if kind == LexKind::Mul {
        BinaryOp::Op {
            prec: 5_u8,
            tok: Token::Mul,
        }
    } else if kind == LexKind::Quo {
        BinaryOp::Op {
            prec: 5_u8,
            tok: Token::Quo,
        }
    } else if kind == LexKind::Rem {
        BinaryOp::Op {
            prec: 5_u8,
            tok: Token::Rem,
        }
    } else if kind == LexKind::Shl {
        BinaryOp::Op {
            prec: 5_u8,
            tok: Token::Shl,
        }
    } else if kind == LexKind::Shr {
        BinaryOp::Op {
            prec: 5_u8,
            tok: Token::Shr,
        }
    } else if kind == LexKind::And {
        BinaryOp::Op {
            prec: 5_u8,
            tok: Token::And,
        }
    } else if kind == LexKind::AndNot {
        BinaryOp::Op {
            prec: 5_u8,
            tok: Token::AndNot,
        }
    } else {
        BinaryOp::None
    }
}

/// Classify `kind` as a Go unary prefix operator (`+`, `-`, `!`, `^`, `*`, `&`, `<-`).
#[inline]
fn classify_unary_op(kind: LexKind) -> OpLookup {
    if kind == LexKind::Add {
        OpLookup::Present(Token::Add)
    } else if kind == LexKind::Sub {
        OpLookup::Present(Token::Sub)
    } else if kind == LexKind::Not {
        OpLookup::Present(Token::Not)
    } else if kind == LexKind::Xor {
        OpLookup::Present(Token::Xor)
    } else if kind == LexKind::Mul {
        OpLookup::Present(Token::Mul)
    } else if kind == LexKind::And {
        OpLookup::Present(Token::And)
    } else if kind == LexKind::Arrow {
        OpLookup::Present(Token::Arrow)
    } else {
        OpLookup::Absent
    }
}

/// Dispatch one core Pratt expression [`ExprFrame`] step.
pub(super) fn step(parser: &mut GoParser<'_, '_>, frame: ExprFrame) -> Result<(), ByteSpan> {
    match frame {
        ExprFrame::ParseList => {
            let start = parser.cur().start;
            let list = parser.alloc_node(Node::ExpressionList, start, start);
            parser
                .frames
                .push(ParseFrame::Expr(ExprFrame::ListAfterItem {
                    list,
                    last_child: NONE_NODE,
                }));
            parser
                .frames
                .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
            Ok(())
        }
        ExprFrame::ListAfterItem {
            list,
            mut last_child,
        } => {
            let item = parser.pop_val()?;
            parser.append_child(list, &mut last_child, item, Role::None);
            if parser.cur().kind == LexKind::Comma {
                parser.pos = parser.pos.saturating_add(1_usize);
                parser
                    .frames
                    .push(ParseFrame::Expr(ExprFrame::ListAfterItem {
                        list,
                        last_child,
                    }));
                parser
                    .frames
                    .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
            } else {
                parser.values.push(list);
            }
            Ok(())
        }
        ExprFrame::Parse { min_prec } => {
            parser
                .frames
                .push(ParseFrame::Expr(ExprFrame::Infix { min_prec }));
            parser.frames.push(ParseFrame::Expr(ExprFrame::ParsePrefix));
            Ok(())
        }
        ExprFrame::ParsePrefix => ExprPass(parser).start_prefix(),
        ExprFrame::Infix { min_prec } => {
            if let BinaryOp::Op { prec, tok } = classify_binary_op(parser.cur().kind)
                && prec >= min_prec
            {
                let lhs = parser.pop_val()?;
                parser.pos = parser.pos.saturating_add(1_usize);
                parser
                    .frames
                    .push(ParseFrame::Expr(ExprFrame::Infix { min_prec }));
                parser
                    .frames
                    .push(ParseFrame::Expr(ExprFrame::FinishBinary {
                        lhs,
                        op_raw: schemas::encode_op(tok),
                    }));
                parser.frames.push(ParseFrame::Expr(ExprFrame::Parse {
                    min_prec: prec.saturating_add(1_u8),
                }));
            }
            Ok(())
        }
        ExprFrame::FinishBinary { .. }
        | ExprFrame::FinishUnary { .. }
        | ExprFrame::Postfix
        | ExprFrame::FinishParen { .. }
        | ExprFrame::FinishTypeAssertion { .. } => ExprPass(parser).step_finish_or_postfix(frame),
    }
}

/// Stateful pass wrapper for `parser_expr.rs` methods over [`GoParser`].
struct ExprPass<'a, 'src, 'buf>(&'a mut GoParser<'src, 'buf>);

impl ExprPass<'_, '_, '_> {
    /// Dispatch binary/unary finish, postfix, parenthesized-expression, and type-assertion frames.
    fn step_finish_or_postfix(&mut self, frame: ExprFrame) -> Result<(), ByteSpan> {
        match frame {
            ExprFrame::FinishBinary { lhs, op_raw } => {
                let rhs = self.0.pop_val()?;
                let start = self
                    .0
                    .draft
                    .get(schemas::u32_to_usize(lhs))
                    .map_or(0_u32, |node| node.start);
                let end = self
                    .0
                    .draft
                    .get(schemas::u32_to_usize(rhs))
                    .map_or(start, |node| node.end);
                let bin = self.0.alloc_node(Node::BinaryExpression, start, end);
                if let Some(slot) = self.0.draft.get_mut(schemas::u32_to_usize(bin)) {
                    slot.op_raw = op_raw;
                }
                let mut last = NONE_NODE;
                self.0.append_child(bin, &mut last, lhs, Role::Left);
                self.0.append_child(bin, &mut last, rhs, Role::Right);
                self.0.values.push(bin);
                Ok(())
            }
            ExprFrame::FinishUnary { start, op_raw } => {
                let operand = self.0.pop_val()?;
                let end = self
                    .0
                    .draft
                    .get(schemas::u32_to_usize(operand))
                    .map_or(start, |node| node.end);
                let unary = self.0.alloc_node(Node::UnaryExpression, start, end);
                if let Some(slot) = self.0.draft.get_mut(schemas::u32_to_usize(unary)) {
                    slot.op_raw = op_raw;
                }
                let mut last = NONE_NODE;
                self.0
                    .append_child(unary, &mut last, operand, Role::Operand);
                self.0.values.push(unary);
                Ok(())
            }
            ExprFrame::Postfix => self.step_postfix(),
            ExprFrame::FinishParen { start, saved_xnest } => {
                let inner = self.0.pop_val()?;
                self.0.xnest = saved_xnest;
                let rp = self.0.expect(LexKind::Rparen)?;
                let paren = self
                    .0
                    .alloc_node(Node::ParenthesizedExpression, start, rp.end);
                let mut last = NONE_NODE;
                self.0.append_child(paren, &mut last, inner, Role::None);
                self.0.set_end(paren, rp.end);
                self.0.values.push(paren);
                self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
                Ok(())
            }
            ExprFrame::FinishTypeAssertion {
                operand,
                saved_xnest,
            } => {
                let ty = self.0.pop_val()?;
                self.0.xnest = saved_xnest;
                let rp = self.0.expect(LexKind::Rparen)?;
                let start = self
                    .0
                    .draft
                    .get(schemas::u32_to_usize(operand))
                    .map_or(0_u32, |node| node.start);
                let assertion = self
                    .0
                    .alloc_node(Node::TypeAssertionExpression, start, rp.end);
                let mut last = NONE_NODE;
                self.0
                    .append_child(assertion, &mut last, operand, Role::Operand);
                self.0.append_child(assertion, &mut last, ty, Role::Type);
                self.0.set_end(assertion, rp.end);
                self.0.values.push(assertion);
                self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
                Ok(())
            }
            ExprFrame::ParseList
            | ExprFrame::ListAfterItem { .. }
            | ExprFrame::Parse { .. }
            | ExprFrame::ParsePrefix
            | ExprFrame::Infix { .. } => Err(self.0.err_here()),
        }
    }

    /// Parse a unary prefix operator or primary expression atom.
    fn start_prefix(&mut self) -> Result<(), ByteSpan> {
        let tok = self.0.cur();
        if tok.kind == LexKind::Arrow && self.0.peek(1_usize).kind == LexKind::KwChan {
            self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
            self.0
                .frames
                .push(ParseFrame::Type(TypeFrame::ParseSimpleType));
            return Ok(());
        }
        if let OpLookup::Present(op_tok) = classify_unary_op(tok.kind) {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            self.0.frames.push(ParseFrame::Expr(ExprFrame::FinishUnary {
                start: tok.start,
                op_raw: schemas::encode_op(op_tok),
            }));
            self.0.frames.push(ParseFrame::Expr(ExprFrame::ParsePrefix));
            return Ok(());
        }
        if tok.kind == LexKind::Ident {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            let kind = match self.0.tok_text(tok) {
                "nil" => Node::Nil,
                "true" => Node::True,
                "false" => Node::False,
                "iota" => Node::Iota,
                _ => Node::Identifier,
            };
            let node = self.0.alloc_node(kind, tok.start, tok.end);
            self.0.values.push(node);
            self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
            return Ok(());
        }
        if matches!(
            tok.kind,
            LexKind::IntLit | LexKind::FloatLit | LexKind::ImagLit | LexKind::RuneLit
        ) {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            let kind = if tok.kind == LexKind::IntLit {
                Node::IntLiteral
            } else if tok.kind == LexKind::FloatLit {
                Node::FloatLiteral
            } else if tok.kind == LexKind::ImagLit {
                Node::ImaginaryLiteral
            } else {
                Node::RuneLiteral
            };
            let node = self.0.alloc_node(kind, tok.start, tok.end);
            self.0.values.push(node);
            self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
            return Ok(());
        }
        if matches!(tok.kind, LexKind::StringLit | LexKind::RawStringLit) {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            let node = self.0.emit_string_literal(tok);
            self.0.values.push(node);
            self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
            return Ok(());
        }
        self.start_compound_prefix()
    }

    /// Parse compound prefix expressions (`(...)`, `func`, `[...]T`, `struct`, `interface`, `map`, `chan`).
    fn start_compound_prefix(&mut self) -> Result<(), ByteSpan> {
        let kind = self.0.cur().kind;
        if kind == LexKind::Lparen {
            if parser_lookahead::is_paren_pure_type_conversion(self.0) == Flag::Raised {
                self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
                self.0.frames.push(ParseFrame::Type(TypeFrame::ParseType));
                return Ok(());
            }
            let lp = self.0.bump();
            let saved_xnest = self.0.xnest;
            self.0.xnest = self.0.xnest.saturating_add(1_i32);
            self.0.frames.push(ParseFrame::Expr(ExprFrame::FinishParen {
                start: lp.start,
                saved_xnest,
            }));
            self.0
                .frames
                .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
            Ok(())
        } else if kind == LexKind::KwFunc {
            let has_body = parser_lookahead::func_after_idx_has_body(self.0, self.0.pos);
            let kw = self.0.bump();
            let (node_kind, body_rule) = if has_body == Flag::Raised {
                (Node::FuncLiteral, CallableBodyRule::Required)
            } else {
                (Node::FunctionType, CallableBodyRule::Forbidden)
            };
            let node = self.0.alloc_node(node_kind, kw.start, kw.end);
            self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
            self.0
                .frames
                .push(ParseFrame::Decl(DeclFrame::CallableAfterParams {
                    callable: node,
                    last_child: NONE_NODE,
                    body_rule,
                }));
            self.0
                .frames
                .push(ParseFrame::Param(ParamFrame::ParseParamList));
            Ok(())
        } else if kind == LexKind::Lbrack {
            self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
            parser_types::start_slice_or_array_type(self.0)
        } else if kind == LexKind::KwStruct {
            self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
            parser_types::start_struct_type(self.0)
        } else if kind == LexKind::KwInterface {
            self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
            parser_types::start_interface_type(self.0)
        } else if matches!(kind, LexKind::KwMap | LexKind::KwChan) {
            self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
            self.0
                .frames
                .push(ParseFrame::Type(TypeFrame::ParseSimpleType));
            Ok(())
        } else {
            Err(self.0.err_here())
        }
    }

    /// Process one postfix operator (`.`, `[`, `(`, `{`) on top of `self.0.values`.
    fn step_postfix(&mut self) -> Result<(), ByteSpan> {
        let operand = self.0.pop_val()?;
        let (op_start, op_kind) = self
            .0
            .draft
            .get(schemas::u32_to_usize(operand))
            .map_or((0_u32, DecodedNodeKind::Unknown), |node| {
                (node.start, schemas::decode_node(node.kind_raw))
            });

        let next_kind = self.0.cur().kind;
        if next_kind == LexKind::Period {
            if self.0.peek(1_usize).kind == LexKind::Lparen
                && self.0.peek(2_usize).kind == LexKind::KwType
                && self.0.peek(3_usize).kind == LexKind::Rparen
            {
                if self.0.guard_ctx == SwitchGuardCtx::TypeSwitchGuard {
                    self.0.values.push(operand);
                    return Ok(());
                }
                return Err(self.0.err_here());
            }
            self.0.pos = self.0.pos.saturating_add(1_usize);
            if self.0.cur().kind == LexKind::Lparen {
                self.0.pos = self.0.pos.saturating_add(1_usize);
                let saved_xnest = self.0.xnest;
                self.0.xnest = self.0.xnest.saturating_add(1_i32);
                self.0
                    .frames
                    .push(ParseFrame::Expr(ExprFrame::FinishTypeAssertion {
                        operand,
                        saved_xnest,
                    }));
                self.0.frames.push(ParseFrame::Type(TypeFrame::ParseType));
                return Ok(());
            }
            let fld_tok = self.0.expect(LexKind::Ident)?;
            let sel = self
                .0
                .alloc_node(Node::SelectorExpression, op_start, fld_tok.end);
            let fld = self
                .0
                .alloc_node(Node::FieldIdentifier, fld_tok.start, fld_tok.end);
            let mut last = NONE_NODE;
            self.0.append_child(sel, &mut last, operand, Role::Operand);
            self.0.append_child(sel, &mut last, fld, Role::Field);
            self.0.values.push(sel);
            self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
            Ok(())
        } else if next_kind == LexKind::Lbrack {
            parser_postfix::step_postfix_bracket(self.0, operand, op_start)
        } else if next_kind == LexKind::Lparen {
            parser_postfix::step_postfix_call(self.0, operand, op_start, op_kind)
        } else if next_kind == LexKind::Lbrace {
            let allow_complit = match op_kind {
                DecodedNodeKind::Known(
                    Node::MapType
                    | Node::SliceType
                    | Node::ArrayType
                    | Node::ImplicitLengthArrayType
                    | Node::StructType
                    | Node::GenericType,
                ) => Flag::Raised,
                DecodedNodeKind::Known(Node::Identifier | Node::SelectorExpression)
                    if self.0.xnest >= 0_i32 =>
                {
                    parser_lookahead::convert_expr_to_type_node(self.0, operand)
                }
                DecodedNodeKind::Known(_) | DecodedNodeKind::Unknown => Flag::Lowered,
            };
            if allow_complit == Flag::Lowered {
                self.0.values.push(operand);
                return Ok(());
            }
            self.0
                .frames
                .push(ParseFrame::Postfix(PostfixFrame::FinishCompositeLit {
                    ty: operand,
                }));
            self.0
                .frames
                .push(ParseFrame::Postfix(PostfixFrame::ParseLiteralValue));
            Ok(())
        } else {
            self.0.values.push(operand);
            Ok(())
        }
    }
}
