//! Iterative Pratt Go 1.24 expression list, prefix, unary, binary, and selector/assertion parsing.

use crate::parser_frames::{
    GoCallableBodyRule, GoDeclFrame, GoExprFrame, GoParamFrame, GoParseFrame, GoPostfixFrame,
    GoSwitchGuardCtx, GoTypeFrame,
};
use crate::parser_lookahead;
use crate::parser_postfix;
use crate::parser_state::GoParserState;
use crate::parser_types;
use crate::syntax::{GoField, GoFlag, GoNodeKind};
use crate::tokens::{GoLexKind, GoOperator, GoTokenKind};
use ryo_parser::{NO_NODE, NodeIndex, ParseError};

/// Binary operator precedence (1..=5) and vocabulary [`GoTokenKind`] for Go expressions.
#[derive(Clone, Copy)]
enum GoBinaryOp {
    /// Not a binary operator.
    None,
    /// Binary operator with Go precedence level `1..=5` and vocabulary token.
    Op {
        /// Precedence level (`1` = `||`, `2` = `&&`, `3` = cmp, `4` = add, `5` = mul).
        prec: u8,
        /// Vocabulary operator token.
        tok: GoTokenKind,
    },
}

/// Classify `kind` as a Go binary operator with its precedence level.
#[inline]
fn classify_binary_op(kind: GoLexKind) -> GoBinaryOp {
    if kind == GoLexKind::Lor {
        GoBinaryOp::Op {
            prec: 1_u8,
            tok: GoTokenKind::Lor,
        }
    } else if kind == GoLexKind::Land {
        GoBinaryOp::Op {
            prec: 2_u8,
            tok: GoTokenKind::Land,
        }
    } else if kind == GoLexKind::Eql {
        GoBinaryOp::Op {
            prec: 3_u8,
            tok: GoTokenKind::Eql,
        }
    } else if kind == GoLexKind::Neq {
        GoBinaryOp::Op {
            prec: 3_u8,
            tok: GoTokenKind::Neq,
        }
    } else if kind == GoLexKind::Lss {
        GoBinaryOp::Op {
            prec: 3_u8,
            tok: GoTokenKind::Lss,
        }
    } else if kind == GoLexKind::Leq {
        GoBinaryOp::Op {
            prec: 3_u8,
            tok: GoTokenKind::Leq,
        }
    } else if kind == GoLexKind::Gtr {
        GoBinaryOp::Op {
            prec: 3_u8,
            tok: GoTokenKind::Gtr,
        }
    } else if kind == GoLexKind::Geq {
        GoBinaryOp::Op {
            prec: 3_u8,
            tok: GoTokenKind::Geq,
        }
    } else {
        classify_arith_binary_op(kind)
    }
}

/// Classify arithmetic and bitwise Go binary operators (precedence 4 and 5).
#[inline]
fn classify_arith_binary_op(kind: GoLexKind) -> GoBinaryOp {
    if kind == GoLexKind::Add {
        GoBinaryOp::Op {
            prec: 4_u8,
            tok: GoTokenKind::Add,
        }
    } else if kind == GoLexKind::Sub {
        GoBinaryOp::Op {
            prec: 4_u8,
            tok: GoTokenKind::Sub,
        }
    } else if kind == GoLexKind::Or {
        GoBinaryOp::Op {
            prec: 4_u8,
            tok: GoTokenKind::Or,
        }
    } else if kind == GoLexKind::Xor {
        GoBinaryOp::Op {
            prec: 4_u8,
            tok: GoTokenKind::Xor,
        }
    } else if kind == GoLexKind::Mul {
        GoBinaryOp::Op {
            prec: 5_u8,
            tok: GoTokenKind::Mul,
        }
    } else if kind == GoLexKind::Quo {
        GoBinaryOp::Op {
            prec: 5_u8,
            tok: GoTokenKind::Quo,
        }
    } else if kind == GoLexKind::Rem {
        GoBinaryOp::Op {
            prec: 5_u8,
            tok: GoTokenKind::Rem,
        }
    } else if kind == GoLexKind::Shl {
        GoBinaryOp::Op {
            prec: 5_u8,
            tok: GoTokenKind::Shl,
        }
    } else if kind == GoLexKind::Shr {
        GoBinaryOp::Op {
            prec: 5_u8,
            tok: GoTokenKind::Shr,
        }
    } else if kind == GoLexKind::And {
        GoBinaryOp::Op {
            prec: 5_u8,
            tok: GoTokenKind::And,
        }
    } else if kind == GoLexKind::AndNot {
        GoBinaryOp::Op {
            prec: 5_u8,
            tok: GoTokenKind::AndNot,
        }
    } else {
        GoBinaryOp::None
    }
}

/// Classify `kind` as a Go unary prefix operator (`+`, `-`, `!`, `^`, `*`, `&`, `<-`).
#[inline]
fn classify_unary_op(kind: GoLexKind) -> GoOperator {
    if kind == GoLexKind::Add {
        GoOperator::Token(GoTokenKind::Add)
    } else if kind == GoLexKind::Sub {
        GoOperator::Token(GoTokenKind::Sub)
    } else if kind == GoLexKind::Not {
        GoOperator::Token(GoTokenKind::Not)
    } else if kind == GoLexKind::Xor {
        GoOperator::Token(GoTokenKind::Xor)
    } else if kind == GoLexKind::Mul {
        GoOperator::Token(GoTokenKind::Mul)
    } else if kind == GoLexKind::And {
        GoOperator::Token(GoTokenKind::And)
    } else if kind == GoLexKind::Arrow {
        GoOperator::Token(GoTokenKind::Arrow)
    } else {
        GoOperator::None
    }
}

/// Dispatch one core Pratt expression [`GoExprFrame`] step.
pub(crate) fn step(
    parser: &mut GoParserState<'_, '_>,
    frame: GoExprFrame,
) -> Result<(), ParseError> {
    match frame {
        GoExprFrame::ParseList => {
            let start = u32::from(parser.cur().start);
            let list = parser.alloc_node(GoNodeKind::ExpressionList, start, start);
            parser
                .frames
                .push(GoParseFrame::Expr(GoExprFrame::ListAfterItem {
                    list,
                    last_child: NO_NODE,
                }));
            parser
                .frames
                .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
            Ok(())
        }
        GoExprFrame::ListAfterItem { list, last_child } => {
            let item = parser.pop_val()?;
            let next_last = parser.append_child(list, last_child, item, GoField::None);
            if parser.cur().kind == GoLexKind::Comma {
                parser.pos = parser.pos.saturating_add(1_usize);
                parser
                    .frames
                    .push(GoParseFrame::Expr(GoExprFrame::ListAfterItem {
                        list,
                        last_child: next_last,
                    }));
                parser
                    .frames
                    .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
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
        GoExprFrame::ParsePrefix => parser.start_prefix(),
        GoExprFrame::Infix { min_prec } => {
            if let GoBinaryOp::Op { prec, tok } = classify_binary_op(parser.cur().kind)
                && prec >= min_prec
            {
                let lhs = parser.pop_val()?;
                parser.pos = parser.pos.saturating_add(1_usize);
                parser
                    .frames
                    .push(GoParseFrame::Expr(GoExprFrame::Infix { min_prec }));
                parser
                    .frames
                    .push(GoParseFrame::Expr(GoExprFrame::FinishBinary {
                        lhs,
                        op: GoOperator::Token(tok),
                    }));
                parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
                    min_prec: prec.saturating_add(1_u8),
                }));
            }
            Ok(())
        }
        GoExprFrame::FinishBinary { .. }
        | GoExprFrame::FinishUnary { .. }
        | GoExprFrame::Postfix
        | GoExprFrame::FinishParen { .. }
        | GoExprFrame::FinishTypeAssertion { .. } => parser.step_finish_or_postfix(frame),
    }
}

/// Internal Pratt expression step operations implemented directly on [`GoParserState`].
trait GoExprStep {
    /// Dispatch binary/unary finish, postfix, parenthesized-expression, and type-assertion frames.
    fn step_finish_or_postfix(&mut self, frame: GoExprFrame) -> Result<(), ParseError>;
    /// Parse a unary prefix operator or primary expression atom.
    fn start_prefix(&mut self) -> Result<(), ParseError>;
    /// Parse compound prefix expressions (`(...)`, `func`, `[...]T`, `struct`, `interface`, `map`, `chan`).
    fn start_compound_prefix(&mut self) -> Result<(), ParseError>;
    /// Process one postfix operator (`.`, `[`, `(`, `{`) on top of `self.values`.
    fn step_postfix(&mut self) -> Result<(), ParseError>;
}

impl GoExprStep for GoParserState<'_, '_> {
    fn step_finish_or_postfix(&mut self, frame: GoExprFrame) -> Result<(), ParseError> {
        match frame {
            GoExprFrame::FinishBinary { lhs, op } => {
                let rhs = self.pop_val()?;
                let start = self.draft_start_or(lhs, 0_u32);
                let end = self.draft_end_or(rhs, start);
                let bin = self.alloc_node(GoNodeKind::BinaryExpression, start, end);
                self.set_operator(bin, op);
                let after_lhs = self.append_child(bin, NO_NODE, lhs, GoField::Left);
                self.append_final_child(bin, after_lhs, rhs, GoField::Right);
                self.values.push(bin);
                Ok(())
            }
            GoExprFrame::FinishUnary { start, op } => {
                let operand = self.pop_val()?;
                let end = self.draft_end_or(operand, start);
                let unary = self.alloc_node(GoNodeKind::UnaryExpression, start, end);
                self.set_operator(unary, op);
                self.append_final_child(unary, NO_NODE, operand, GoField::Operand);
                self.values.push(unary);
                Ok(())
            }
            GoExprFrame::Postfix => self.step_postfix(),
            GoExprFrame::FinishParen { start, saved_xnest } => {
                let inner = self.pop_val()?;
                self.xnest = saved_xnest;
                let rp = self.expect(GoLexKind::Rparen)?;
                let paren = self.alloc_node(
                    GoNodeKind::ParenthesizedExpression,
                    start,
                    u32::from(rp.end),
                );
                self.append_final_child(paren, NO_NODE, inner, GoField::None);
                self.set_end(paren, u32::from(rp.end));
                self.values.push(paren);
                self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
                Ok(())
            }
            GoExprFrame::FinishTypeAssertion {
                operand,
                saved_xnest,
            } => {
                let ty = self.pop_val()?;
                self.xnest = saved_xnest;
                let rp = self.expect(GoLexKind::Rparen)?;
                let start = self.draft_start_or(operand, 0_u32);
                let assertion = self.alloc_node(
                    GoNodeKind::TypeAssertionExpression,
                    start,
                    u32::from(rp.end),
                );
                let after_op = self.append_child(assertion, NO_NODE, operand, GoField::Operand);
                self.append_final_child(assertion, after_op, ty, GoField::Type);
                self.set_end(assertion, u32::from(rp.end));
                self.values.push(assertion);
                self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
                Ok(())
            }
            GoExprFrame::ParseList
            | GoExprFrame::ListAfterItem { .. }
            | GoExprFrame::Parse { .. }
            | GoExprFrame::ParsePrefix
            | GoExprFrame::Infix { .. } => Err(self.err_here("unexpected expression frame")),
        }
    }

    fn start_prefix(&mut self) -> Result<(), ParseError> {
        let tok = self.cur();
        if tok.kind == GoLexKind::Arrow && self.peek(1_usize).kind == GoLexKind::KwChan {
            self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
            self.frames
                .push(GoParseFrame::Type(GoTypeFrame::ParseSimpleType));
            return Ok(());
        }
        let unary_op = classify_unary_op(tok.kind);
        if unary_op != GoOperator::None {
            self.pos = self.pos.saturating_add(1_usize);
            self.frames
                .push(GoParseFrame::Expr(GoExprFrame::FinishUnary {
                    start: u32::from(tok.start),
                    op: unary_op,
                }));
            self.frames
                .push(GoParseFrame::Expr(GoExprFrame::ParsePrefix));
            return Ok(());
        }
        if tok.kind == GoLexKind::Ident {
            self.pos = self.pos.saturating_add(1_usize);
            let kind = match self.tok_text(tok) {
                "nil" => GoNodeKind::Nil,
                "true" => GoNodeKind::True,
                "false" => GoNodeKind::False,
                "iota" => GoNodeKind::Iota,
                _ => GoNodeKind::Identifier,
            };
            let node = self.alloc_node(kind, u32::from(tok.start), u32::from(tok.end));
            self.values.push(node);
            self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
            return Ok(());
        }
        if matches!(
            tok.kind,
            GoLexKind::IntLit | GoLexKind::FloatLit | GoLexKind::ImagLit | GoLexKind::RuneLit
        ) {
            self.pos = self.pos.saturating_add(1_usize);
            let kind = if tok.kind == GoLexKind::IntLit {
                GoNodeKind::IntLiteral
            } else if tok.kind == GoLexKind::FloatLit {
                GoNodeKind::FloatLiteral
            } else if tok.kind == GoLexKind::ImagLit {
                GoNodeKind::ImaginaryLiteral
            } else {
                GoNodeKind::RuneLiteral
            };
            let node = self.alloc_node(kind, u32::from(tok.start), u32::from(tok.end));
            self.values.push(node);
            self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
            return Ok(());
        }
        if matches!(tok.kind, GoLexKind::StringLit | GoLexKind::RawStringLit) {
            self.pos = self.pos.saturating_add(1_usize);
            let node = self.emit_string_literal(tok);
            self.values.push(node);
            self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
            return Ok(());
        }
        self.start_compound_prefix()
    }

    fn start_compound_prefix(&mut self) -> Result<(), ParseError> {
        let kind = self.cur().kind;
        if kind == GoLexKind::Lparen {
            if parser_lookahead::is_paren_pure_type_conversion(self) == GoFlag::Yes {
                self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
                self.frames.push(GoParseFrame::Type(GoTypeFrame::ParseType));
                return Ok(());
            }
            let lp = self.bump();
            let saved_xnest = self.xnest;
            self.xnest = self.xnest.saturating_add(1_i32);
            self.frames
                .push(GoParseFrame::Expr(GoExprFrame::FinishParen {
                    start: u32::from(lp.start),
                    saved_xnest,
                }));
            self.frames
                .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
            Ok(())
        } else if kind == GoLexKind::KwFunc {
            let has_body = parser_lookahead::func_after_idx_has_body(self, self.pos);
            let kw = self.bump();
            let (node_kind, body_rule) = if has_body == GoFlag::Yes {
                (GoNodeKind::FuncLiteral, GoCallableBodyRule::Required)
            } else {
                (GoNodeKind::FunctionType, GoCallableBodyRule::Forbidden)
            };
            let node = self.alloc_node(node_kind, u32::from(kw.start), u32::from(kw.end));
            self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
            self.frames
                .push(GoParseFrame::Decl(GoDeclFrame::CallableAfterParams {
                    callable: node,
                    last_child: NO_NODE,
                    body_rule,
                }));
            self.frames
                .push(GoParseFrame::Param(GoParamFrame::ParseParamList));
            Ok(())
        } else if kind == GoLexKind::Lbrack {
            self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
            parser_types::start_slice_or_array_type(self)
        } else if kind == GoLexKind::KwStruct {
            self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
            parser_types::start_struct_type(self)
        } else if kind == GoLexKind::KwInterface {
            self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
            parser_types::start_interface_type(self)
        } else if matches!(kind, GoLexKind::KwMap | GoLexKind::KwChan) {
            self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
            self.frames
                .push(GoParseFrame::Type(GoTypeFrame::ParseSimpleType));
            Ok(())
        } else {
            Err(self.err_here("expected expression"))
        }
    }

    fn step_postfix(&mut self) -> Result<(), ParseError> {
        let operand = self.pop_val()?;
        let Ok(op_idx) = NodeIndex::try_from(operand) else {
            return Err(self.err_here("missing postfix operand"));
        };
        let Ok(&op_node) = self.draft.get(op_idx) else {
            return Err(self.err_here("missing postfix operand"));
        };
        let op_start = u32::from(op_node.start());
        let op_kind = op_node.kind();

        let next_kind = self.cur().kind;
        if next_kind == GoLexKind::Period {
            if self.peek(1_usize).kind == GoLexKind::Lparen
                && self.peek(2_usize).kind == GoLexKind::KwType
                && self.peek(3_usize).kind == GoLexKind::Rparen
            {
                if self.guard_ctx == GoSwitchGuardCtx::TypeSwitchGuard {
                    self.values.push(operand);
                    return Ok(());
                }
                return Err(self.err_here("unexpected .(type) outside type switch guard"));
            }
            self.pos = self.pos.saturating_add(1_usize);
            if self.cur().kind == GoLexKind::Lparen {
                self.pos = self.pos.saturating_add(1_usize);
                let saved_xnest = self.xnest;
                self.xnest = self.xnest.saturating_add(1_i32);
                self.frames
                    .push(GoParseFrame::Expr(GoExprFrame::FinishTypeAssertion {
                        operand,
                        saved_xnest,
                    }));
                self.frames.push(GoParseFrame::Type(GoTypeFrame::ParseType));
                return Ok(());
            }
            let fld_tok = self.expect(GoLexKind::Ident)?;
            let sel = self.alloc_node(
                GoNodeKind::SelectorExpression,
                op_start,
                u32::from(fld_tok.end),
            );
            let fld = self.alloc_node(
                GoNodeKind::FieldIdentifier,
                u32::from(fld_tok.start),
                u32::from(fld_tok.end),
            );
            let after_op = self.append_child(sel, NO_NODE, operand, GoField::Operand);
            self.append_final_child(sel, after_op, fld, GoField::Field);
            self.values.push(sel);
            self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
            Ok(())
        } else if next_kind == GoLexKind::Lbrack {
            parser_postfix::step_postfix_bracket(self, operand, op_start)
        } else if next_kind == GoLexKind::Lparen {
            parser_postfix::step_postfix_call(self, operand, op_start, op_kind)
        } else if next_kind == GoLexKind::Lbrace {
            let allow_complit = if matches!(
                op_kind,
                GoNodeKind::MapType
                    | GoNodeKind::SliceType
                    | GoNodeKind::ArrayType
                    | GoNodeKind::ImplicitLengthArrayType
                    | GoNodeKind::StructType
                    | GoNodeKind::GenericType
            ) {
                GoFlag::Yes
            } else if matches!(
                op_kind,
                GoNodeKind::Identifier | GoNodeKind::SelectorExpression
            ) && self.xnest >= 0_i32
            {
                parser_lookahead::convert_expr_to_type_node(self, operand)
            } else {
                GoFlag::No
            };
            if allow_complit == GoFlag::No {
                self.values.push(operand);
                return Ok(());
            }
            self.frames
                .push(GoParseFrame::Postfix(GoPostfixFrame::FinishCompositeLit {
                    ty: operand,
                }));
            self.frames
                .push(GoParseFrame::Postfix(GoPostfixFrame::ParseLiteralValue));
            Ok(())
        } else {
            self.values.push(operand);
            Ok(())
        }
    }
}
