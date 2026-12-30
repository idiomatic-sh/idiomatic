//! Iterative Go 1.24 call, conversion, index, slice, and generic-instantiation postfix steps.

use crate::constants::{
    GO_BUILTIN_MAKE, GO_BUILTIN_NEW, GO_ERR_ARG_CLOSE, GO_ERR_GENERIC_COMPLIT_TYPE,
    GO_ERR_SLICE_MID_INDEX, GO_ERR_TYPE_INST_CLOSE,
};
use crate::parser_frames::{GoBracketForm, GoParamFrame, GoParseFrame, GoTypeFrame};
use crate::parser_lit;
use crate::parser_lookahead;
use crate::parser_state::{self, GoParserState};
use crate::parser_stmt_frames::{GoExprFrame, GoPostfixFrame};
use crate::schema::{ExprNest, GoDraftNodeId, GoPrec, GoSyntaxMsg};
use crate::syntax::{GoField, GoFlag, GoNodeKind};
use crate::tokens::GoLexKind;
use ryo_parser::{ParseError, SourceOffset};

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
        GoPostfixFrame::CallAfterTypeArgs { func } => step_call_after_type_args(parser, func),
        GoPostfixFrame::CallArgNext {
            call,
            call_last,
            args,
            args_last,
            saved_xnest,
        } => {
            step_call_arg_next(parser, call, call_last, args, args_last, saved_xnest);
            Ok(())
        }
        GoPostfixFrame::CallArgAfter {
            call,
            call_last,
            args,
            args_last,
            saved_xnest,
        } => step_call_arg_after(parser, call, call_last, args, args_last, saved_xnest),
        GoPostfixFrame::FinishTypeConversion { ty, saved_xnest } => {
            step_finish_type_conversion(parser, ty, saved_xnest)
        }
        GoPostfixFrame::FinishIndex {
            operand,
            saved_xnest,
        } => step_finish_index(parser, operand, saved_xnest),
        GoPostfixFrame::SliceAfterStart {
            slice,
            last_child,
            saved_xnest,
        } => {
            let start_expr = parser.pop_val()?;
            let next_last = parser.append_child(slice, last_child, start_expr, GoField::Start);
            parser.expect_kind(GoLexKind::Colon)?;
            step_slice_after_first_colon(parser, slice, next_last, saved_xnest)
        }
        GoPostfixFrame::SliceAfterEnd {
            slice,
            last_child,
            saved_xnest,
        } => step_slice_after_end(parser, slice, last_child, saved_xnest),
        GoPostfixFrame::SliceAfterCap {
            slice,
            last_child,
            saved_xnest,
        } => step_slice_after_cap(parser, slice, last_child, saved_xnest),
        GoPostfixFrame::TypeInstNext {
            inst,
            last_child,
            saved_xnest,
        } => {
            step_type_inst_next(parser, inst, last_child, saved_xnest);
            Ok(())
        }
        GoPostfixFrame::TypeInstAfter {
            inst,
            last_child,
            saved_xnest,
        } => step_type_inst_after(parser, inst, last_child, saved_xnest),
        GoPostfixFrame::GenericAfterArgs { base } => step_generic_after_args(parser, base),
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
    operand: GoDraftNodeId,
    op_start: SourceOffset,
) -> Result<(), ParseError> {
    match parser_lookahead::classify_bracket(parser, operand) {
        GoBracketForm::Slice => {
            parser.advance();
            let saved_xnest = parser.xnest;
            parser.xnest = ExprNest(parser.xnest.0.saturating_add(1_i32));
            let slice = parser.alloc_node(GoNodeKind::SliceExpression, op_start, op_start);
            let last = parser.append_child(slice, GoDraftNodeId::NONE, operand, GoField::Operand);
            if parser.cur().kind == GoLexKind::Colon {
                parser.advance();
                return step_slice_after_first_colon(parser, slice, last, saved_xnest);
            }
            parser
                .frames
                .push(GoParseFrame::Postfix(GoPostfixFrame::SliceAfterStart {
                    slice,
                    last_child: last,
                    saved_xnest,
                }));
            parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
                min_prec: GoPrec::MIN,
            }));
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
                return Err(parser.err_here(GoSyntaxMsg(GO_ERR_GENERIC_COMPLIT_TYPE)));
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
            parser.advance();
            let saved_xnest = parser.xnest;
            parser.xnest = ExprNest(parser.xnest.0.saturating_add(1_i32));
            let inst =
                parser.alloc_node(GoNodeKind::TypeInstantiationExpression, op_start, op_start);
            let last = parser.append_child(inst, GoDraftNodeId::NONE, operand, GoField::Type);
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
            parser.advance();
            let saved_xnest = parser.xnest;
            parser.xnest = ExprNest(parser.xnest.0.saturating_add(1_i32));
            parser
                .frames
                .push(GoParseFrame::Postfix(GoPostfixFrame::FinishIndex {
                    operand,
                    saved_xnest,
                }));
            parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
                min_prec: GoPrec::MIN,
            }));
            Ok(())
        }
    }
}

/// Dispatch `(` in expression postfix position (type conversion, `make`/`new`, or normal call).
pub(crate) fn step_postfix_call(
    parser: &mut GoParserState<'_, '_>,
    operand: GoDraftNodeId,
    op_start: SourceOffset,
    op_kind: GoNodeKind,
) -> Result<(), ParseError> {
    let lp = parser.expect(GoLexKind::Lparen)?;
    let saved_xnest = parser.xnest;
    parser.xnest = ExprNest(parser.xnest.0.saturating_add(1_i32));

    if is_pure_type_node(op_kind) == GoFlag::Yes {
        parser.frames.push(GoParseFrame::Postfix(
            GoPostfixFrame::FinishTypeConversion {
                ty: operand,
                saved_xnest,
            },
        ));
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
            min_prec: GoPrec::MIN,
        }));
        return Ok(());
    }

    let call = parser.alloc_node(GoNodeKind::CallExpression, op_start, lp.end);
    let call_last = parser.append_child(call, GoDraftNodeId::NONE, operand, GoField::Function);
    let args = parser.alloc_node(GoNodeKind::ArgumentList, lp.start, lp.end);

    if op_kind == GoNodeKind::Identifier && parser.cur().kind != GoLexKind::Rparen {
        let ident_span = parser.draft_span(operand);
        let start_b = parser_state::offset_to_byte_pos(ident_span.start).0;
        let end_b = parser_state::offset_to_byte_pos(ident_span.end).0;
        if let Some(name) = parser.source.0.get(start_b..end_b)
            && matches!(name, GO_BUILTIN_MAKE | GO_BUILTIN_NEW)
            && parser_lookahead::first_arg_is_type(parser) == GoFlag::Yes
        {
            parser
                .frames
                .push(GoParseFrame::Postfix(GoPostfixFrame::CallArgAfter {
                    call,
                    call_last,
                    args,
                    args_last: GoDraftNodeId::NONE,
                    saved_xnest,
                }));
            parser
                .frames
                .push(GoParseFrame::Type(GoTypeFrame::ParseType));
            return Ok(());
        }
    }

    parser
        .frames
        .push(GoParseFrame::Postfix(GoPostfixFrame::CallArgNext {
            call,
            call_last,
            args,
            args_last: GoDraftNodeId::NONE,
            saved_xnest,
        }));
    Ok(())
}

/// Begin `ArgumentList` for a generic call expression `f[T](...)`.
pub(super) fn step_call_after_type_args(
    parser: &mut GoParserState<'_, '_>,
    func: GoDraftNodeId,
) -> Result<(), ParseError> {
    let targs = parser.pop_val()?;
    let lp = parser.expect(GoLexKind::Lparen)?;
    let start = parser.draft_start_or(func, lp.start);
    let call = parser.alloc_node(GoNodeKind::CallExpression, start, lp.end);
    let after_fn = parser.append_child(call, GoDraftNodeId::NONE, func, GoField::Function);
    let call_last = parser.append_child(call, after_fn, targs, GoField::TypeArguments);
    let args = parser.alloc_node(GoNodeKind::ArgumentList, lp.start, lp.end);
    let saved_xnest = parser.xnest;
    parser.xnest = ExprNest(parser.xnest.0.saturating_add(1_i32));
    parser
        .frames
        .push(GoParseFrame::Postfix(GoPostfixFrame::CallArgNext {
            call,
            call_last,
            args,
            args_last: GoDraftNodeId::NONE,
            saved_xnest,
        }));
    Ok(())
}

/// Parse next argument inside `ArgumentList`.
pub(super) fn step_call_arg_next(
    parser: &mut GoParserState<'_, '_>,
    call: GoDraftNodeId,
    call_last: GoDraftNodeId,
    args: GoDraftNodeId,
    args_last: GoDraftNodeId,
    saved_xnest: ExprNest,
) {
    if parser.cur().kind == GoLexKind::Rparen {
        let rp = parser.bump();
        parser.xnest = saved_xnest;
        parser.set_end(args, rp.end);
        parser.append_final_child(call, call_last, args, GoField::Arguments);
        parser.set_end(call, rp.end);
        parser.values.push(call);
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
        return;
    }
    parser
        .frames
        .push(GoParseFrame::Postfix(GoPostfixFrame::CallArgAfter {
            call,
            call_last,
            args,
            args_last,
            saved_xnest,
        }));
    parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
        min_prec: GoPrec::MIN,
    }));
}

/// Attach one call argument (wrapping `...` in `VariadicArgument`) and continue `ArgumentList`.
pub(super) fn step_call_arg_after(
    parser: &mut GoParserState<'_, '_>,
    call: GoDraftNodeId,
    call_last: GoDraftNodeId,
    args: GoDraftNodeId,
    args_last: GoDraftNodeId,
    saved_xnest: ExprNest,
) -> Result<(), ParseError> {
    let mut item = parser.pop_val()?;
    if parser.cur().kind == GoLexKind::Ellipsis {
        let ell = parser.bump();
        let start = parser.draft_start_or(item, ell.start);
        let vararg = parser.alloc_node(GoNodeKind::VariadicArgument, start, ell.end);
        parser.append_final_child(vararg, GoDraftNodeId::NONE, item, GoField::None);
        parser.set_end(vararg, ell.end);
        item = vararg;
    }
    let next_args_last = parser.append_child(args, args_last, item, GoField::None);
    if parser.cur().kind == GoLexKind::Comma {
        parser.advance();
    } else if parser.cur().kind != GoLexKind::Rparen {
        return Err(parser.err_here(GoSyntaxMsg(GO_ERR_ARG_CLOSE)));
    } else {
        // Closing `)` follows directly.
    }
    parser
        .frames
        .push(GoParseFrame::Postfix(GoPostfixFrame::CallArgNext {
            call,
            call_last,
            args,
            args_last: next_args_last,
            saved_xnest,
        }));
    Ok(())
}

/// Finish `TypeConversionExpression` (`T(x)` or `T(x,)`).
pub(super) fn step_finish_type_conversion(
    parser: &mut GoParserState<'_, '_>,
    ty: GoDraftNodeId,
    saved_xnest: ExprNest,
) -> Result<(), ParseError> {
    let operand = parser.pop_val()?;
    if parser.cur().kind == GoLexKind::Comma {
        parser.advance();
    }
    parser.xnest = saved_xnest;
    let rp = parser.expect(GoLexKind::Rparen)?;
    let start = parser.draft_start_or(ty, SourceOffset::ZERO);
    let conv = parser.alloc_node(GoNodeKind::TypeConversionExpression, start, rp.end);
    let after_ty = parser.append_child(conv, GoDraftNodeId::NONE, ty, GoField::Type);
    parser.append_final_child(conv, after_ty, operand, GoField::Operand);
    parser.set_end(conv, rp.end);
    parser.values.push(conv);
    parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
    Ok(())
}

/// Finish `IndexExpression` (`a[i]`).
pub(super) fn step_finish_index(
    parser: &mut GoParserState<'_, '_>,
    operand: GoDraftNodeId,
    saved_xnest: ExprNest,
) -> Result<(), ParseError> {
    let index = parser.pop_val()?;
    parser.xnest = saved_xnest;
    let rb = parser.expect(GoLexKind::Rbrack)?;
    let start = parser.draft_start_or(operand, SourceOffset::ZERO);
    let node = parser.alloc_node(GoNodeKind::IndexExpression, start, rb.end);
    let after_op = parser.append_child(node, GoDraftNodeId::NONE, operand, GoField::Operand);
    parser.append_final_child(node, after_op, index, GoField::Index);
    parser.set_end(node, rb.end);
    parser.values.push(node);
    parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
    Ok(())
}

/// Finish 3-index `SliceExpression` after `capacity`.
pub(super) fn step_slice_after_cap(
    parser: &mut GoParserState<'_, '_>,
    slice: GoDraftNodeId,
    last_child: GoDraftNodeId,
    saved_xnest: ExprNest,
) -> Result<(), ParseError> {
    let cap = parser.pop_val()?;
    parser.append_final_child(slice, last_child, cap, GoField::Capacity);
    parser.xnest = saved_xnest;
    let rb = parser.expect(GoLexKind::Rbrack)?;
    parser.set_end(slice, rb.end);
    parser.values.push(slice);
    parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
    Ok(())
}

/// Continue `SliceExpression` after optional `end` expression.
pub(super) fn step_slice_after_end(
    parser: &mut GoParserState<'_, '_>,
    slice: GoDraftNodeId,
    last_child: GoDraftNodeId,
    saved_xnest: ExprNest,
) -> Result<(), ParseError> {
    let end_expr = parser.pop_val()?;
    let next_last = parser.append_child(slice, last_child, end_expr, GoField::End);
    if parser.cur().kind == GoLexKind::Colon {
        parser.advance();
        parser
            .frames
            .push(GoParseFrame::Postfix(GoPostfixFrame::SliceAfterCap {
                slice,
                last_child: next_last,
                saved_xnest,
            }));
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
            min_prec: GoPrec::MIN,
        }));
        return Ok(());
    }
    parser.xnest = saved_xnest;
    let rb = parser.expect(GoLexKind::Rbrack)?;
    parser.set_end(slice, rb.end);
    parser.values.push(slice);
    parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
    Ok(())
}

/// Parse next `_type` inside `TypeInstantiationExpression`.
pub(super) fn step_type_inst_next(
    parser: &mut GoParserState<'_, '_>,
    inst: GoDraftNodeId,
    last_child: GoDraftNodeId,
    saved_xnest: ExprNest,
) {
    if parser.cur().kind == GoLexKind::Rbrack {
        let rb = parser.bump();
        parser.xnest = saved_xnest;
        parser.set_end(inst, rb.end);
        parser.values.push(inst);
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
        return;
    }
    parser
        .frames
        .push(GoParseFrame::Postfix(GoPostfixFrame::TypeInstAfter {
            inst,
            last_child,
            saved_xnest,
        }));
    parser
        .frames
        .push(GoParseFrame::Type(GoTypeFrame::ParseType));
}

/// Attach one `_type` onto `TypeInstantiationExpression`.
pub(super) fn step_type_inst_after(
    parser: &mut GoParserState<'_, '_>,
    inst: GoDraftNodeId,
    last_child: GoDraftNodeId,
    saved_xnest: ExprNest,
) -> Result<(), ParseError> {
    let ty = parser.pop_val()?;
    let next_last = parser.append_child(inst, last_child, ty, GoField::None);
    if parser.cur().kind == GoLexKind::Comma {
        parser.advance();
    } else if parser.cur().kind != GoLexKind::Rbrack {
        return Err(parser.err_here(GoSyntaxMsg(GO_ERR_TYPE_INST_CLOSE)));
    } else {
        // Closing `]` follows directly.
    }
    parser
        .frames
        .push(GoParseFrame::Postfix(GoPostfixFrame::TypeInstNext {
            inst,
            last_child: next_last,
            saved_xnest,
        }));
    Ok(())
}

/// Finish `GenericType` in expression position before `{...}`.
pub(super) fn step_generic_after_args(
    parser: &mut GoParserState<'_, '_>,
    base: GoDraftNodeId,
) -> Result<(), ParseError> {
    let args = parser.pop_val()?;
    let start = parser.draft_start_or(base, SourceOffset::ZERO);
    let generic = parser.alloc_node(GoNodeKind::GenericType, start, start);
    let after_base = parser.append_child(generic, GoDraftNodeId::NONE, base, GoField::Type);
    parser.append_final_child(generic, after_base, args, GoField::TypeArguments);
    parser.values.push(generic);
    parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
    Ok(())
}

/// Continue `SliceExpression` immediately after the first `:`.
pub(super) fn step_slice_after_first_colon(
    parser: &mut GoParserState<'_, '_>,
    slice: GoDraftNodeId,
    last_child: GoDraftNodeId,
    saved_xnest: ExprNest,
) -> Result<(), ParseError> {
    if parser.cur().kind == GoLexKind::Rbrack {
        let rb = parser.bump();
        parser.xnest = saved_xnest;
        parser.set_end(slice, rb.end);
        parser.values.push(slice);
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
        return Ok(());
    }
    if parser.cur().kind == GoLexKind::Colon {
        return Err(parser.err_here(GoSyntaxMsg(GO_ERR_SLICE_MID_INDEX)));
    }
    parser
        .frames
        .push(GoParseFrame::Postfix(GoPostfixFrame::SliceAfterEnd {
            slice,
            last_child,
            saved_xnest,
        }));
    parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
        min_prec: GoPrec::MIN,
    }));
    Ok(())
}
