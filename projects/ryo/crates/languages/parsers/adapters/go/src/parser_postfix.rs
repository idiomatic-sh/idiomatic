//! Iterative Go 1.24 call, conversion, index, slice, and generic-instantiation postfix steps.

use crate::parser_frames::{
    GoBracketForm, GoExprFrame, GoParamFrame, GoParseFrame, GoPostfixFrame, GoTypeFrame,
};
use crate::parser_lit;
use crate::parser_lookahead;
use crate::parser_state::{GoParserState, draft_idx};
use crate::syntax::{GoField, GoFlag, GoNodeKind};
use crate::tokens::GoLexKind;
use ryo_parser::{NO_NODE, ParseError};

/// Whether `kind` is a pure Go type node that converts via `TypeConversionExpression` on `(...)`.
#[inline]
const fn is_pure_type_node(kind: GoNodeKind) -> GoFlag {
    if matches!(
        kind,
        GoNodeKind::SliceType
            | GoNodeKind::ArrayType
            | GoNodeKind::ImplicitLengthArrayType
            | GoNodeKind::MapType
            | GoNodeKind::StructType
            | GoNodeKind::InterfaceType
            | GoNodeKind::ChannelType
            | GoNodeKind::FunctionType
            | GoNodeKind::ParenthesizedType
            | GoNodeKind::PointerType
            | GoNodeKind::GenericType
            | GoNodeKind::QualifiedType
            | GoNodeKind::TypeIdentifier
    ) {
        GoFlag::Yes
    } else {
        GoFlag::No
    }
}

/// Dispatch one [`GoPostfixFrame`] step across focused sub-handlers.
pub(crate) fn step(
    parser: &mut GoParserState<'_, '_>,
    frame: GoPostfixFrame,
) -> Result<(), ParseError> {
    match frame {
        GoPostfixFrame::CallAfterTypeArgs { func } => parser.step_call_after_type_args(func),
        GoPostfixFrame::CallArgNext {
            call,
            call_last,
            args,
            args_last,
            saved_xnest,
        } => {
            parser.step_call_arg_next(call, call_last, args, args_last, saved_xnest);
            Ok(())
        }
        GoPostfixFrame::CallArgAfter {
            call,
            call_last,
            args,
            args_last,
            saved_xnest,
        } => parser.step_call_arg_after(call, call_last, args, args_last, saved_xnest),
        GoPostfixFrame::FinishTypeConversion { ty, saved_xnest } => {
            parser.step_finish_type_conversion(ty, saved_xnest)
        }
        GoPostfixFrame::FinishIndex {
            operand,
            saved_xnest,
        } => parser.step_finish_index(operand, saved_xnest),
        GoPostfixFrame::SliceAfterStart {
            slice,
            last_child,
            saved_xnest,
        } => {
            let start_expr = parser.pop_val()?;
            let next_last = parser.append_child(slice, last_child, start_expr, GoField::Start);
            parser.expect_kind(GoLexKind::Colon)?;
            parser.step_slice_after_first_colon(slice, next_last, saved_xnest)
        }
        GoPostfixFrame::SliceAfterEnd {
            slice,
            last_child,
            saved_xnest,
        } => parser.step_slice_after_end(slice, last_child, saved_xnest),
        GoPostfixFrame::SliceAfterCap {
            slice,
            last_child,
            saved_xnest,
        } => parser.step_slice_after_cap(slice, last_child, saved_xnest),
        GoPostfixFrame::TypeInstNext {
            inst,
            last_child,
            saved_xnest,
        } => {
            parser.step_type_inst_next(inst, last_child, saved_xnest);
            Ok(())
        }
        GoPostfixFrame::TypeInstAfter {
            inst,
            last_child,
            saved_xnest,
        } => parser.step_type_inst_after(inst, last_child, saved_xnest),
        GoPostfixFrame::GenericAfterArgs { base } => parser.step_generic_after_args(base),
        GoPostfixFrame::FinishCompositeLit { .. }
        | GoPostfixFrame::ParseLiteralValue
        | GoPostfixFrame::LitValNext { .. }
        | GoPostfixFrame::LitValAfterFirst { .. }
        | GoPostfixFrame::LitValAfterKeyedVal { .. } => parser_lit::step_literal(parser, frame),
    }
}

/// Dispatch `[` in expression postfix position (slice, index, type args, or type instantiation).
pub(crate) fn step_postfix_bracket(
    parser: &mut GoParserState<'_, '_>,
    operand: u32,
    op_start: u32,
) -> Result<(), ParseError> {
    match parser_lookahead::classify_bracket(parser, operand) {
        GoBracketForm::Slice => {
            parser.pos = parser.pos.saturating_add(1_usize);
            let saved_xnest = parser.xnest;
            parser.xnest = parser.xnest.saturating_add(1_i32);
            let slice = parser.alloc_node(GoNodeKind::SliceExpression, op_start, op_start);
            let last = parser.append_child(slice, NO_NODE, operand, GoField::Operand);
            if parser.cur().kind == GoLexKind::Colon {
                parser.pos = parser.pos.saturating_add(1_usize);
                return parser.step_slice_after_first_colon(slice, last, saved_xnest);
            }
            parser
                .frames
                .push(GoParseFrame::Postfix(GoPostfixFrame::SliceAfterStart {
                    slice,
                    last_child: last,
                    saved_xnest,
                }));
            parser
                .frames
                .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
            Ok(())
        }
        GoBracketForm::TypeArgsForCall => {
            parser
                .frames
                .push(GoParseFrame::Postfix(GoPostfixFrame::CallAfterTypeArgs {
                    func: operand,
                }));
            parser
                .frames
                .push(GoParseFrame::Param(GoParamFrame::ParseTypeArgs));
            Ok(())
        }
        GoBracketForm::TypeArgsForComposite => {
            if parser_lookahead::convert_expr_to_type_node(parser, operand) == GoFlag::No {
                return Err(parser.err_here("expected type before generic composite literal"));
            }
            parser
                .frames
                .push(GoParseFrame::Postfix(GoPostfixFrame::GenericAfterArgs {
                    base: operand,
                }));
            parser
                .frames
                .push(GoParseFrame::Param(GoParamFrame::ParseTypeArgs));
            Ok(())
        }
        GoBracketForm::TypeInstantiation => {
            if parser_lookahead::convert_expr_to_type_node(parser, operand) == GoFlag::No {
                // Leave non-ident expression as-is under `type`.
            }
            parser.pos = parser.pos.saturating_add(1_usize);
            let saved_xnest = parser.xnest;
            parser.xnest = parser.xnest.saturating_add(1_i32);
            let inst =
                parser.alloc_node(GoNodeKind::TypeInstantiationExpression, op_start, op_start);
            let last = parser.append_child(inst, NO_NODE, operand, GoField::Type);
            parser
                .frames
                .push(GoParseFrame::Postfix(GoPostfixFrame::TypeInstNext {
                    inst,
                    last_child: last,
                    saved_xnest,
                }));
            Ok(())
        }
        GoBracketForm::Index => {
            parser.pos = parser.pos.saturating_add(1_usize);
            let saved_xnest = parser.xnest;
            parser.xnest = parser.xnest.saturating_add(1_i32);
            parser
                .frames
                .push(GoParseFrame::Postfix(GoPostfixFrame::FinishIndex {
                    operand,
                    saved_xnest,
                }));
            parser
                .frames
                .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
            Ok(())
        }
    }
}

/// Dispatch `(` in expression postfix position (type conversion, `make`/`new`, or normal call).
pub(crate) fn step_postfix_call(
    parser: &mut GoParserState<'_, '_>,
    operand: u32,
    op_start: u32,
    op_kind: GoNodeKind,
) -> Result<(), ParseError> {
    let lp = parser.expect(GoLexKind::Lparen)?;
    let lp_start = u32::from(lp.start);
    let lp_end = u32::from(lp.end);
    let saved_xnest = parser.xnest;
    parser.xnest = parser.xnest.saturating_add(1_i32);

    if is_pure_type_node(op_kind) == GoFlag::Yes {
        parser.frames.push(GoParseFrame::Postfix(
            GoPostfixFrame::FinishTypeConversion {
                ty: operand,
                saved_xnest,
            },
        ));
        parser
            .frames
            .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
        return Ok(());
    }

    let call = parser.alloc_node(GoNodeKind::CallExpression, op_start, lp_end);
    let call_last = parser.append_child(call, NO_NODE, operand, GoField::Function);
    let args = parser.alloc_node(GoNodeKind::ArgumentList, lp_start, lp_end);

    if op_kind == GoNodeKind::Identifier
        && parser.cur().kind != GoLexKind::Rparen
        && let (ident_start, ident_end) = parser.draft_span(operand)
        && let Some(name) = parser
            .source
            .get(draft_idx(ident_start)..draft_idx(ident_end))
        && matches!(name, "make" | "new")
        && parser_lookahead::first_arg_is_type(parser) == GoFlag::Yes
    {
        parser
            .frames
            .push(GoParseFrame::Postfix(GoPostfixFrame::CallArgAfter {
                call,
                call_last,
                args,
                args_last: NO_NODE,
                saved_xnest,
            }));
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::ParseType));
        return Ok(());
    }

    parser
        .frames
        .push(GoParseFrame::Postfix(GoPostfixFrame::CallArgNext {
            call,
            call_last,
            args,
            args_last: NO_NODE,
            saved_xnest,
        }));
    Ok(())
}

/// Internal postfix step operations implemented directly on [`GoParserState`].
trait GoPostfixStep {
    /// Begin `ArgumentList` for a generic call expression `f[T](...)`.
    fn step_call_after_type_args(&mut self, func: u32) -> Result<(), ParseError>;
    /// Parse next argument inside `ArgumentList`.
    fn step_call_arg_next(
        &mut self,
        call: u32,
        call_last: u32,
        args: u32,
        args_last: u32,
        saved_xnest: i32,
    );
    /// Attach one call argument (wrapping `...` in `VariadicArgument`) and continue `ArgumentList`.
    fn step_call_arg_after(
        &mut self,
        call: u32,
        call_last: u32,
        args: u32,
        args_last: u32,
        saved_xnest: i32,
    ) -> Result<(), ParseError>;
    /// Finish `TypeConversionExpression` (`T(x)` or `T(x,)`).
    fn step_finish_type_conversion(&mut self, ty: u32, saved_xnest: i32) -> Result<(), ParseError>;
    /// Finish `IndexExpression` (`a[i]`).
    fn step_finish_index(&mut self, operand: u32, saved_xnest: i32) -> Result<(), ParseError>;
    /// Finish 3-index `SliceExpression` after `capacity`.
    fn step_slice_after_cap(
        &mut self,
        slice: u32,
        last_child: u32,
        saved_xnest: i32,
    ) -> Result<(), ParseError>;
    /// Continue `SliceExpression` after optional `end` expression.
    fn step_slice_after_end(
        &mut self,
        slice: u32,
        last_child: u32,
        saved_xnest: i32,
    ) -> Result<(), ParseError>;
    /// Parse next `_type` inside `TypeInstantiationExpression`.
    fn step_type_inst_next(&mut self, inst: u32, last_child: u32, saved_xnest: i32);
    /// Attach one `_type` onto `TypeInstantiationExpression`.
    fn step_type_inst_after(
        &mut self,
        inst: u32,
        last_child: u32,
        saved_xnest: i32,
    ) -> Result<(), ParseError>;
    /// Finish `GenericType` in expression position before `{...}`.
    fn step_generic_after_args(&mut self, base: u32) -> Result<(), ParseError>;
    /// Continue `SliceExpression` immediately after the first `:`.
    fn step_slice_after_first_colon(
        &mut self,
        slice: u32,
        last_child: u32,
        saved_xnest: i32,
    ) -> Result<(), ParseError>;
}

impl GoPostfixStep for GoParserState<'_, '_> {
    fn step_call_after_type_args(&mut self, func: u32) -> Result<(), ParseError> {
        let targs = self.pop_val()?;
        let lp = self.expect(GoLexKind::Lparen)?;
        let lp_start = u32::from(lp.start);
        let lp_end = u32::from(lp.end);
        let start = self.draft_start_or(func, lp_start);
        let call = self.alloc_node(GoNodeKind::CallExpression, start, lp_end);
        let after_fn = self.append_child(call, NO_NODE, func, GoField::Function);
        let call_last = self.append_child(call, after_fn, targs, GoField::TypeArguments);
        let args = self.alloc_node(GoNodeKind::ArgumentList, lp_start, lp_end);
        let saved_xnest = self.xnest;
        self.xnest = self.xnest.saturating_add(1_i32);
        self.frames
            .push(GoParseFrame::Postfix(GoPostfixFrame::CallArgNext {
                call,
                call_last,
                args,
                args_last: NO_NODE,
                saved_xnest,
            }));
        Ok(())
    }

    fn step_call_arg_next(
        &mut self,
        call: u32,
        call_last: u32,
        args: u32,
        args_last: u32,
        saved_xnest: i32,
    ) {
        if self.cur().kind == GoLexKind::Rparen {
            let rp = self.bump();
            let rp_end = u32::from(rp.end);
            self.xnest = saved_xnest;
            self.set_end(args, rp_end);
            self.append_final_child(call, call_last, args, GoField::Arguments);
            self.set_end(call, rp_end);
            self.values.push(call);
            self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
            return;
        }
        self.frames
            .push(GoParseFrame::Postfix(GoPostfixFrame::CallArgAfter {
                call,
                call_last,
                args,
                args_last,
                saved_xnest,
            }));
        self.frames
            .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
    }

    fn step_call_arg_after(
        &mut self,
        call: u32,
        call_last: u32,
        args: u32,
        args_last: u32,
        saved_xnest: i32,
    ) -> Result<(), ParseError> {
        let mut item = self.pop_val()?;
        if self.cur().kind == GoLexKind::Ellipsis {
            let ell = self.bump();
            let ell_end = u32::from(ell.end);
            let start = self.draft_start_or(item, u32::from(ell.start));
            let vararg = self.alloc_node(GoNodeKind::VariadicArgument, start, ell_end);
            self.append_final_child(vararg, NO_NODE, item, GoField::None);
            self.set_end(vararg, ell_end);
            item = vararg;
        }
        let next_args_last = self.append_child(args, args_last, item, GoField::None);
        if self.cur().kind == GoLexKind::Comma {
            self.pos = self.pos.saturating_add(1_usize);
        } else if self.cur().kind != GoLexKind::Rparen {
            return Err(self.err_here("expected comma or closing parenthesis in argument list"));
        } else {
            // Closing `)` follows directly.
        }
        self.frames
            .push(GoParseFrame::Postfix(GoPostfixFrame::CallArgNext {
                call,
                call_last,
                args,
                args_last: next_args_last,
                saved_xnest,
            }));
        Ok(())
    }

    fn step_finish_type_conversion(&mut self, ty: u32, saved_xnest: i32) -> Result<(), ParseError> {
        let operand = self.pop_val()?;
        if self.cur().kind == GoLexKind::Comma {
            self.pos = self.pos.saturating_add(1_usize);
        }
        self.xnest = saved_xnest;
        let rp = self.expect(GoLexKind::Rparen)?;
        let rp_end = u32::from(rp.end);
        let start = self.draft_start_or(ty, 0_u32);
        let conv = self.alloc_node(GoNodeKind::TypeConversionExpression, start, rp_end);
        let after_ty = self.append_child(conv, NO_NODE, ty, GoField::Type);
        self.append_final_child(conv, after_ty, operand, GoField::Operand);
        self.set_end(conv, rp_end);
        self.values.push(conv);
        self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
        Ok(())
    }

    fn step_finish_index(&mut self, operand: u32, saved_xnest: i32) -> Result<(), ParseError> {
        let index = self.pop_val()?;
        self.xnest = saved_xnest;
        let rb = self.expect(GoLexKind::Rbrack)?;
        let rb_end = u32::from(rb.end);
        let start = self.draft_start_or(operand, 0_u32);
        let node = self.alloc_node(GoNodeKind::IndexExpression, start, rb_end);
        let after_op = self.append_child(node, NO_NODE, operand, GoField::Operand);
        self.append_final_child(node, after_op, index, GoField::Index);
        self.set_end(node, rb_end);
        self.values.push(node);
        self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
        Ok(())
    }

    fn step_slice_after_cap(
        &mut self,
        slice: u32,
        last_child: u32,
        saved_xnest: i32,
    ) -> Result<(), ParseError> {
        let cap = self.pop_val()?;
        self.append_final_child(slice, last_child, cap, GoField::Capacity);
        self.xnest = saved_xnest;
        let rb = self.expect(GoLexKind::Rbrack)?;
        self.set_end(slice, u32::from(rb.end));
        self.values.push(slice);
        self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
        Ok(())
    }

    fn step_slice_after_end(
        &mut self,
        slice: u32,
        last_child: u32,
        saved_xnest: i32,
    ) -> Result<(), ParseError> {
        let end_expr = self.pop_val()?;
        let next_last = self.append_child(slice, last_child, end_expr, GoField::End);
        if self.cur().kind == GoLexKind::Colon {
            self.pos = self.pos.saturating_add(1_usize);
            self.frames
                .push(GoParseFrame::Postfix(GoPostfixFrame::SliceAfterCap {
                    slice,
                    last_child: next_last,
                    saved_xnest,
                }));
            self.frames
                .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }
        self.xnest = saved_xnest;
        let rb = self.expect(GoLexKind::Rbrack)?;
        self.set_end(slice, u32::from(rb.end));
        self.values.push(slice);
        self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
        Ok(())
    }

    fn step_type_inst_next(&mut self, inst: u32, last_child: u32, saved_xnest: i32) {
        if self.cur().kind == GoLexKind::Rbrack {
            let rb = self.bump();
            self.xnest = saved_xnest;
            self.set_end(inst, u32::from(rb.end));
            self.values.push(inst);
            self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
            return;
        }
        self.frames
            .push(GoParseFrame::Postfix(GoPostfixFrame::TypeInstAfter {
                inst,
                last_child,
                saved_xnest,
            }));
        self.frames.push(GoParseFrame::Type(GoTypeFrame::ParseType));
    }

    fn step_type_inst_after(
        &mut self,
        inst: u32,
        last_child: u32,
        saved_xnest: i32,
    ) -> Result<(), ParseError> {
        let ty = self.pop_val()?;
        let next_last = self.append_child(inst, last_child, ty, GoField::None);
        if self.cur().kind == GoLexKind::Comma {
            self.pos = self.pos.saturating_add(1_usize);
        } else if self.cur().kind != GoLexKind::Rbrack {
            return Err(
                self.err_here("expected comma or closing bracket in type instantiation expression")
            );
        } else {
            // Closing `]` follows directly.
        }
        self.frames
            .push(GoParseFrame::Postfix(GoPostfixFrame::TypeInstNext {
                inst,
                last_child: next_last,
                saved_xnest,
            }));
        Ok(())
    }

    fn step_generic_after_args(&mut self, base: u32) -> Result<(), ParseError> {
        let args = self.pop_val()?;
        let start = self.draft_start_or(base, 0_u32);
        let generic = self.alloc_node(GoNodeKind::GenericType, start, start);
        let after_base = self.append_child(generic, NO_NODE, base, GoField::Type);
        self.append_final_child(generic, after_base, args, GoField::TypeArguments);
        self.values.push(generic);
        self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
        Ok(())
    }

    fn step_slice_after_first_colon(
        &mut self,
        slice: u32,
        last_child: u32,
        saved_xnest: i32,
    ) -> Result<(), ParseError> {
        if self.cur().kind == GoLexKind::Rbrack {
            let rb = self.bump();
            self.xnest = saved_xnest;
            self.set_end(slice, u32::from(rb.end));
            self.values.push(slice);
            self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
            return Ok(());
        }
        if self.cur().kind == GoLexKind::Colon {
            return Err(self.err_here("missing middle index in 3-index slice expression"));
        }
        self.frames
            .push(GoParseFrame::Postfix(GoPostfixFrame::SliceAfterEnd {
                slice,
                last_child,
                saved_xnest,
            }));
        self.frames
            .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
        Ok(())
    }
}
