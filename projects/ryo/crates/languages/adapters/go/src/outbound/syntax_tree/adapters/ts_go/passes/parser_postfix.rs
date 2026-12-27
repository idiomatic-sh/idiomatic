//! Iterative Go 1.24 call, conversion, index, slice, generic-instantiation, and composite-literal steps.

use super::super::constants::NONE_NODE;
use super::super::schemas;
use super::super::types::{DecodedNodeKind, LexKind};
use super::parser::GoParser;
use super::parser_frames::{
    BracketForm, ExprFrame, ParamFrame, ParseFrame, PostfixFrame, TypeFrame,
};
use super::parser_lookahead;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use ryo_language::{ByteSpan, Flag};

/// Whether `kind` is a pure Go type node that converts via `TypeConversionExpression` on `(...)`.
#[inline]
const fn is_pure_type_node(kind: Node) -> Flag {
    if matches!(
        kind,
        Node::SliceType
            | Node::ArrayType
            | Node::ImplicitLengthArrayType
            | Node::MapType
            | Node::StructType
            | Node::InterfaceType
            | Node::ChannelType
            | Node::FunctionType
            | Node::ParenthesizedType
            | Node::PointerType
            | Node::GenericType
            | Node::QualifiedType
            | Node::TypeIdentifier
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Dispatch one [`PostfixFrame`] step across focused sub-handlers.
pub(super) fn step(parser: &mut GoParser<'_, '_>, frame: PostfixFrame) -> Result<(), ByteSpan> {
    match frame {
        PostfixFrame::CallAfterTypeArgs { func } => {
            PostfixPass(parser).step_call_after_type_args(func)
        }
        PostfixFrame::CallArgNext {
            call,
            call_last,
            args,
            args_last,
            saved_xnest,
        } => {
            PostfixPass(parser).step_call_arg_next(call, call_last, args, args_last, saved_xnest);
            Ok(())
        }
        PostfixFrame::CallArgAfter {
            call,
            call_last,
            args,
            args_last,
            saved_xnest,
        } => PostfixPass(parser).step_call_arg_after(call, call_last, args, args_last, saved_xnest),
        PostfixFrame::FinishTypeConversion { ty, saved_xnest } => {
            PostfixPass(parser).step_finish_type_conversion(ty, saved_xnest)
        }
        PostfixFrame::FinishIndex {
            operand,
            saved_xnest,
        } => PostfixPass(parser).step_finish_index(operand, saved_xnest),
        PostfixFrame::SliceAfterStart {
            slice,
            mut last_child,
            saved_xnest,
        } => {
            let start_expr = parser.pop_val()?;
            parser.append_child(slice, &mut last_child, start_expr, Role::Start);
            parser.expect_kind(LexKind::Colon)?;
            PostfixPass(parser).step_slice_after_first_colon(slice, last_child, saved_xnest)
        }
        PostfixFrame::SliceAfterEnd {
            slice,
            last_child,
            saved_xnest,
        } => PostfixPass(parser).step_slice_after_end(slice, last_child, saved_xnest),
        PostfixFrame::SliceAfterCap {
            slice,
            last_child,
            saved_xnest,
        } => PostfixPass(parser).step_slice_after_cap(slice, last_child, saved_xnest),
        PostfixFrame::TypeInstNext {
            inst,
            last_child,
            saved_xnest,
        } => {
            PostfixPass(parser).step_type_inst_next(inst, last_child, saved_xnest);
            Ok(())
        }
        PostfixFrame::TypeInstAfter {
            inst,
            last_child,
            saved_xnest,
        } => PostfixPass(parser).step_type_inst_after(inst, last_child, saved_xnest),
        PostfixFrame::GenericAfterArgs { base } => {
            PostfixPass(parser).step_generic_after_args(base)
        }
        PostfixFrame::FinishCompositeLit { ty } => {
            PostfixPass(parser).step_finish_composite_lit(ty)
        }
        PostfixFrame::ParseLiteralValue => PostfixPass(parser).start_literal_value(),
        PostfixFrame::LitValNext {
            lit,
            last_child,
            saved_xnest,
        } => {
            PostfixPass(parser).step_lit_val_next(lit, last_child, saved_xnest);
            Ok(())
        }
        PostfixFrame::LitValAfterFirst {
            lit,
            last_child,
            saved_xnest,
        } => PostfixPass(parser).step_lit_val_after_first(lit, last_child, saved_xnest),
        PostfixFrame::LitValAfterKeyedVal {
            lit,
            last_child,
            keyed,
            key_elem,
            saved_xnest,
        } => PostfixPass(parser).step_lit_val_after_keyed_val(
            lit,
            last_child,
            keyed,
            key_elem,
            saved_xnest,
        ),
    }
}

/// Dispatch `[` in expression postfix position (slice, index, type args, or type instantiation).
pub(super) fn step_postfix_bracket(
    parser: &mut GoParser<'_, '_>,
    operand: u32,
    op_start: u32,
) -> Result<(), ByteSpan> {
    match parser_lookahead::classify_bracket(parser, operand) {
        BracketForm::Slice => {
            parser.pos = parser.pos.saturating_add(1_usize);
            let saved_xnest = parser.xnest;
            parser.xnest = parser.xnest.saturating_add(1_i32);
            let slice = parser.alloc_node(Node::SliceExpression, op_start, op_start);
            let mut last = NONE_NODE;
            parser.append_child(slice, &mut last, operand, Role::Operand);
            if parser.cur().kind == LexKind::Colon {
                parser.pos = parser.pos.saturating_add(1_usize);
                return PostfixPass(parser).step_slice_after_first_colon(slice, last, saved_xnest);
            }
            parser
                .frames
                .push(ParseFrame::Postfix(PostfixFrame::SliceAfterStart {
                    slice,
                    last_child: last,
                    saved_xnest,
                }));
            parser
                .frames
                .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
            Ok(())
        }
        BracketForm::TypeArgsForCall => {
            parser
                .frames
                .push(ParseFrame::Postfix(PostfixFrame::CallAfterTypeArgs {
                    func: operand,
                }));
            parser
                .frames
                .push(ParseFrame::Param(ParamFrame::ParseTypeArgs));
            Ok(())
        }
        BracketForm::TypeArgsForComposite => {
            if parser_lookahead::convert_expr_to_type_node(parser, operand) == Flag::Lowered {
                return Err(parser.err_here());
            }
            parser
                .frames
                .push(ParseFrame::Postfix(PostfixFrame::GenericAfterArgs {
                    base: operand,
                }));
            parser
                .frames
                .push(ParseFrame::Param(ParamFrame::ParseTypeArgs));
            Ok(())
        }
        BracketForm::TypeInstantiation => {
            if parser_lookahead::convert_expr_to_type_node(parser, operand) == Flag::Lowered {
                // Leave non-ident expression as-is under `type`.
            }
            parser.pos = parser.pos.saturating_add(1_usize);
            let saved_xnest = parser.xnest;
            parser.xnest = parser.xnest.saturating_add(1_i32);
            let inst = parser.alloc_node(Node::TypeInstantiationExpression, op_start, op_start);
            let mut last = NONE_NODE;
            parser.append_child(inst, &mut last, operand, Role::Type);
            parser
                .frames
                .push(ParseFrame::Postfix(PostfixFrame::TypeInstNext {
                    inst,
                    last_child: last,
                    saved_xnest,
                }));
            Ok(())
        }
        BracketForm::Index => {
            parser.pos = parser.pos.saturating_add(1_usize);
            let saved_xnest = parser.xnest;
            parser.xnest = parser.xnest.saturating_add(1_i32);
            parser
                .frames
                .push(ParseFrame::Postfix(PostfixFrame::FinishIndex {
                    operand,
                    saved_xnest,
                }));
            parser
                .frames
                .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
            Ok(())
        }
    }
}

/// Dispatch `(` in expression postfix position (type conversion, `make`/`new`, or normal call).
pub(super) fn step_postfix_call(
    parser: &mut GoParser<'_, '_>,
    operand: u32,
    op_start: u32,
    op_kind: DecodedNodeKind,
) -> Result<(), ByteSpan> {
    let lp = parser.expect(LexKind::Lparen)?;
    let saved_xnest = parser.xnest;
    parser.xnest = parser.xnest.saturating_add(1_i32);

    if let DecodedNodeKind::Known(kind) = op_kind
        && is_pure_type_node(kind) == Flag::Raised
    {
        parser
            .frames
            .push(ParseFrame::Postfix(PostfixFrame::FinishTypeConversion {
                ty: operand,
                saved_xnest,
            }));
        parser
            .frames
            .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
        return Ok(());
    }

    let call = parser.alloc_node(Node::CallExpression, op_start, lp.end);
    let mut call_last = NONE_NODE;
    parser.append_child(call, &mut call_last, operand, Role::Function);
    let args = parser.alloc_node(Node::ArgumentList, lp.start, lp.end);

    if op_kind == DecodedNodeKind::Known(Node::Identifier)
        && parser.cur().kind != LexKind::Rparen
        && let Some(&op_node) = parser.draft.get(schemas::u32_to_usize(operand))
        && let Some(name) = parser
            .source
            .get(schemas::u32_to_usize(op_node.start)..schemas::u32_to_usize(op_node.end))
        && matches!(name, "make" | "new")
        && parser_lookahead::first_arg_is_type(parser) == Flag::Raised
    {
        parser
            .frames
            .push(ParseFrame::Postfix(PostfixFrame::CallArgAfter {
                call,
                call_last,
                args,
                args_last: NONE_NODE,
                saved_xnest,
            }));
        parser.frames.push(ParseFrame::Type(TypeFrame::ParseType));
        return Ok(());
    }

    parser
        .frames
        .push(ParseFrame::Postfix(PostfixFrame::CallArgNext {
            call,
            call_last,
            args,
            args_last: NONE_NODE,
            saved_xnest,
        }));
    Ok(())
}

/// Stateful pass wrapper for `parser_postfix.rs` methods over [`GoParser`].
struct PostfixPass<'a, 'src, 'buf>(&'a mut GoParser<'src, 'buf>);

impl PostfixPass<'_, '_, '_> {
    /// Begin `ArgumentList` for a generic call expression `f[T](...)`.
    fn step_call_after_type_args(&mut self, func: u32) -> Result<(), ByteSpan> {
        let targs = self.0.pop_val()?;
        let lp = self.0.expect(LexKind::Lparen)?;
        let start = self
            .0
            .draft
            .get(schemas::u32_to_usize(func))
            .map_or(lp.start, |node| node.start);
        let call = self.0.alloc_node(Node::CallExpression, start, lp.end);
        let mut call_last = NONE_NODE;
        self.0
            .append_child(call, &mut call_last, func, Role::Function);
        self.0
            .append_child(call, &mut call_last, targs, Role::TypeArguments);
        let args = self.0.alloc_node(Node::ArgumentList, lp.start, lp.end);
        let saved_xnest = self.0.xnest;
        self.0.xnest = self.0.xnest.saturating_add(1_i32);
        self.0
            .frames
            .push(ParseFrame::Postfix(PostfixFrame::CallArgNext {
                call,
                call_last,
                args,
                args_last: NONE_NODE,
                saved_xnest,
            }));
        Ok(())
    }

    /// Parse next argument inside `ArgumentList`.
    fn step_call_arg_next(
        &mut self,
        call: u32,
        mut call_last: u32,
        args: u32,
        args_last: u32,
        saved_xnest: i32,
    ) {
        if self.0.cur().kind == LexKind::Rparen {
            let rp = self.0.bump();
            self.0.xnest = saved_xnest;
            self.0.set_end(args, rp.end);
            self.0
                .append_child(call, &mut call_last, args, Role::Arguments);
            self.0.set_end(call, rp.end);
            self.0.values.push(call);
            self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
            return;
        }
        self.0
            .frames
            .push(ParseFrame::Postfix(PostfixFrame::CallArgAfter {
                call,
                call_last,
                args,
                args_last,
                saved_xnest,
            }));
        self.0
            .frames
            .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
    }

    /// Attach one call argument (wrapping `...` in `VariadicArgument`) and continue `ArgumentList`.
    fn step_call_arg_after(
        &mut self,
        call: u32,
        call_last: u32,
        args: u32,
        mut args_last: u32,
        saved_xnest: i32,
    ) -> Result<(), ByteSpan> {
        let mut item = self.0.pop_val()?;
        if self.0.cur().kind == LexKind::Ellipsis {
            let ell = self.0.bump();
            let start = self
                .0
                .draft
                .get(schemas::u32_to_usize(item))
                .map_or(ell.start, |node| node.start);
            let vararg = self.0.alloc_node(Node::VariadicArgument, start, ell.end);
            let mut vlast = NONE_NODE;
            self.0.append_child(vararg, &mut vlast, item, Role::None);
            self.0.set_end(vararg, ell.end);
            item = vararg;
        }
        self.0.append_child(args, &mut args_last, item, Role::None);
        if self.0.cur().kind == LexKind::Comma {
            self.0.pos = self.0.pos.saturating_add(1_usize);
        } else if self.0.cur().kind != LexKind::Rparen {
            return Err(self.0.err_here());
        } else {
            // Closing `)` follows directly.
        }
        self.0
            .frames
            .push(ParseFrame::Postfix(PostfixFrame::CallArgNext {
                call,
                call_last,
                args,
                args_last,
                saved_xnest,
            }));
        Ok(())
    }

    /// Finish `TypeConversionExpression` (`T(x)` or `T(x,)`).
    fn step_finish_type_conversion(&mut self, ty: u32, saved_xnest: i32) -> Result<(), ByteSpan> {
        let operand = self.0.pop_val()?;
        if self.0.cur().kind == LexKind::Comma {
            self.0.pos = self.0.pos.saturating_add(1_usize);
        }
        self.0.xnest = saved_xnest;
        let rp = self.0.expect(LexKind::Rparen)?;
        let start = self
            .0
            .draft
            .get(schemas::u32_to_usize(ty))
            .map_or(0_u32, |node| node.start);
        let conv = self
            .0
            .alloc_node(Node::TypeConversionExpression, start, rp.end);
        let mut last = NONE_NODE;
        self.0.append_child(conv, &mut last, ty, Role::Type);
        self.0.append_child(conv, &mut last, operand, Role::Operand);
        self.0.set_end(conv, rp.end);
        self.0.values.push(conv);
        self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
        Ok(())
    }

    /// Finish `IndexExpression` (`a[i]`).
    fn step_finish_index(&mut self, operand: u32, saved_xnest: i32) -> Result<(), ByteSpan> {
        let index = self.0.pop_val()?;
        self.0.xnest = saved_xnest;
        let rb = self.0.expect(LexKind::Rbrack)?;
        let start = self
            .0
            .draft
            .get(schemas::u32_to_usize(operand))
            .map_or(0_u32, |node| node.start);
        let node = self.0.alloc_node(Node::IndexExpression, start, rb.end);
        let mut last = NONE_NODE;
        self.0.append_child(node, &mut last, operand, Role::Operand);
        self.0.append_child(node, &mut last, index, Role::Index);
        self.0.set_end(node, rb.end);
        self.0.values.push(node);
        self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
        Ok(())
    }

    /// Finish 3-index `SliceExpression` after `capacity`.
    fn step_slice_after_cap(
        &mut self,
        slice: u32,
        mut last_child: u32,
        saved_xnest: i32,
    ) -> Result<(), ByteSpan> {
        let cap = self.0.pop_val()?;
        self.0
            .append_child(slice, &mut last_child, cap, Role::Capacity);
        self.0.xnest = saved_xnest;
        let rb = self.0.expect(LexKind::Rbrack)?;
        self.0.set_end(slice, rb.end);
        self.0.values.push(slice);
        self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
        Ok(())
    }

    /// Continue `SliceExpression` after optional `end` expression.
    fn step_slice_after_end(
        &mut self,
        slice: u32,
        mut last_child: u32,
        saved_xnest: i32,
    ) -> Result<(), ByteSpan> {
        let end_expr = self.0.pop_val()?;
        self.0
            .append_child(slice, &mut last_child, end_expr, Role::End);
        if self.0.cur().kind == LexKind::Colon {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            self.0
                .frames
                .push(ParseFrame::Postfix(PostfixFrame::SliceAfterCap {
                    slice,
                    last_child,
                    saved_xnest,
                }));
            self.0
                .frames
                .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }
        self.0.xnest = saved_xnest;
        let rb = self.0.expect(LexKind::Rbrack)?;
        self.0.set_end(slice, rb.end);
        self.0.values.push(slice);
        self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
        Ok(())
    }

    /// Parse next `_type` inside `TypeInstantiationExpression`.
    fn step_type_inst_next(&mut self, inst: u32, last_child: u32, saved_xnest: i32) {
        if self.0.cur().kind == LexKind::Rbrack {
            let rb = self.0.bump();
            self.0.xnest = saved_xnest;
            self.0.set_end(inst, rb.end);
            self.0.values.push(inst);
            self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
            return;
        }
        self.0
            .frames
            .push(ParseFrame::Postfix(PostfixFrame::TypeInstAfter {
                inst,
                last_child,
                saved_xnest,
            }));
        self.0.frames.push(ParseFrame::Type(TypeFrame::ParseType));
    }

    /// Attach one `_type` onto `TypeInstantiationExpression`.
    fn step_type_inst_after(
        &mut self,
        inst: u32,
        mut last_child: u32,
        saved_xnest: i32,
    ) -> Result<(), ByteSpan> {
        let ty = self.0.pop_val()?;
        self.0.append_child(inst, &mut last_child, ty, Role::None);
        if self.0.cur().kind == LexKind::Comma {
            self.0.pos = self.0.pos.saturating_add(1_usize);
        } else if self.0.cur().kind != LexKind::Rbrack {
            return Err(self.0.err_here());
        } else {
            // Closing `]` follows directly.
        }
        self.0
            .frames
            .push(ParseFrame::Postfix(PostfixFrame::TypeInstNext {
                inst,
                last_child,
                saved_xnest,
            }));
        Ok(())
    }

    /// Finish `GenericType` in expression position before `{...}`.
    fn step_generic_after_args(&mut self, base: u32) -> Result<(), ByteSpan> {
        let args = self.0.pop_val()?;
        let start = self
            .0
            .draft
            .get(schemas::u32_to_usize(base))
            .map_or(0_u32, |node| node.start);
        let generic = self.0.alloc_node(Node::GenericType, start, start);
        let mut last = NONE_NODE;
        self.0.append_child(generic, &mut last, base, Role::Type);
        self.0
            .append_child(generic, &mut last, args, Role::TypeArguments);
        self.0.values.push(generic);
        self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
        Ok(())
    }

    /// Attach `LiteralValue` body onto `CompositeLiteral`.
    fn step_finish_composite_lit(&mut self, ty: u32) -> Result<(), ByteSpan> {
        let body = self.0.pop_val()?;
        let start = self
            .0
            .draft
            .get(schemas::u32_to_usize(ty))
            .map_or(0_u32, |node| node.start);
        let end = self
            .0
            .draft
            .get(schemas::u32_to_usize(body))
            .map_or(start, |node| node.end);
        let lit = self.0.alloc_node(Node::CompositeLiteral, start, end);
        let mut last = NONE_NODE;
        self.0.append_child(lit, &mut last, ty, Role::Type);
        self.0.append_child(lit, &mut last, body, Role::Body);
        self.0.values.push(lit);
        self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
        Ok(())
    }

    /// Start parsing `{ [elem, ...] }` `LiteralValue`.
    fn start_literal_value(&mut self) -> Result<(), ByteSpan> {
        let lb = self.0.expect(LexKind::Lbrace)?;
        let lit = self.0.alloc_node(Node::LiteralValue, lb.start, lb.end);
        let saved_xnest = self.0.xnest;
        self.0.xnest = self.0.xnest.saturating_add(1_i32);
        self.0
            .frames
            .push(ParseFrame::Postfix(PostfixFrame::LitValNext {
                lit,
                last_child: NONE_NODE,
                saved_xnest,
            }));
        Ok(())
    }

    /// Parse next element inside `LiteralValue`.
    fn step_lit_val_next(&mut self, lit: u32, last_child: u32, saved_xnest: i32) {
        if self.0.cur().kind == LexKind::Rbrace {
            let rb = self.0.bump();
            self.0.xnest = saved_xnest;
            self.0.set_end(lit, rb.end);
            self.0.values.push(lit);
            return;
        }
        self.0
            .frames
            .push(ParseFrame::Postfix(PostfixFrame::LitValAfterFirst {
                lit,
                last_child,
                saved_xnest,
            }));
        if self.0.cur().kind == LexKind::Lbrace {
            self.0
                .frames
                .push(ParseFrame::Postfix(PostfixFrame::ParseLiteralValue));
        } else {
            self.0
                .frames
                .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
        }
    }

    /// Wrap parsed item in `LiteralElement`, handle optional `: value`, and continue `LiteralValue`.
    fn step_lit_val_after_first(
        &mut self,
        lit: u32,
        mut last_child: u32,
        saved_xnest: i32,
    ) -> Result<(), ByteSpan> {
        let item = self.0.pop_val()?;
        let (item_start, item_end) = self
            .0
            .draft
            .get(schemas::u32_to_usize(item))
            .map_or((0_u32, 0_u32), |node| (node.start, node.end));
        let elem = self
            .0
            .alloc_node(Node::LiteralElement, item_start, item_end);
        let mut elast = NONE_NODE;
        self.0.append_child(elem, &mut elast, item, Role::None);
        if self.0.cur().kind == LexKind::Colon {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            let keyed = self.0.alloc_node(Node::KeyedElement, item_start, item_end);
            let mut klast = NONE_NODE;
            self.0.append_child(keyed, &mut klast, elem, Role::Key);
            self.0
                .frames
                .push(ParseFrame::Postfix(PostfixFrame::LitValAfterKeyedVal {
                    lit,
                    last_child,
                    keyed,
                    key_elem: elem,
                    saved_xnest,
                }));
            if self.0.cur().kind == LexKind::Lbrace {
                self.0
                    .frames
                    .push(ParseFrame::Postfix(PostfixFrame::ParseLiteralValue));
            } else {
                self.0
                    .frames
                    .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
            }
            return Ok(());
        }
        self.0.append_child(lit, &mut last_child, elem, Role::None);
        if self.0.cur().kind == LexKind::Comma {
            self.0.pos = self.0.pos.saturating_add(1_usize);
        } else if self.0.cur().kind != LexKind::Rbrace {
            return Err(self.0.err_here());
        } else {
            // Closing `}` follows directly.
        }
        self.0
            .frames
            .push(ParseFrame::Postfix(PostfixFrame::LitValNext {
                lit,
                last_child,
                saved_xnest,
            }));
        Ok(())
    }

    /// Finish `KeyedElement` after parsing value item.
    fn step_lit_val_after_keyed_val(
        &mut self,
        lit: u32,
        mut last_child: u32,
        keyed: u32,
        mut key_elem: u32,
        saved_xnest: i32,
    ) -> Result<(), ByteSpan> {
        let val_item = self.0.pop_val()?;
        let (val_start, val_end) = self
            .0
            .draft
            .get(schemas::u32_to_usize(val_item))
            .map_or((0_u32, 0_u32), |node| (node.start, node.end));
        let val_elem = self.0.alloc_node(Node::LiteralElement, val_start, val_end);
        let mut vlast = NONE_NODE;
        self.0
            .append_child(val_elem, &mut vlast, val_item, Role::None);
        self.0
            .append_child(keyed, &mut key_elem, val_elem, Role::Value);
        self.0.append_child(lit, &mut last_child, keyed, Role::None);
        if self.0.cur().kind == LexKind::Comma {
            self.0.pos = self.0.pos.saturating_add(1_usize);
        } else if self.0.cur().kind != LexKind::Rbrace {
            return Err(self.0.err_here());
        } else {
            // Closing `}` follows directly.
        }
        self.0
            .frames
            .push(ParseFrame::Postfix(PostfixFrame::LitValNext {
                lit,
                last_child,
                saved_xnest,
            }));
        Ok(())
    }

    /// Continue `SliceExpression` immediately after the first `:`.
    fn step_slice_after_first_colon(
        &mut self,
        slice: u32,
        last_child: u32,
        saved_xnest: i32,
    ) -> Result<(), ByteSpan> {
        if self.0.cur().kind == LexKind::Rbrack {
            let rb = self.0.bump();
            self.0.xnest = saved_xnest;
            self.0.set_end(slice, rb.end);
            self.0.values.push(slice);
            self.0.frames.push(ParseFrame::Expr(ExprFrame::Postfix));
            return Ok(());
        }
        if self.0.cur().kind == LexKind::Colon {
            return Err(self.0.err_here());
        }
        self.0
            .frames
            .push(ParseFrame::Postfix(PostfixFrame::SliceAfterEnd {
                slice,
                last_child,
                saved_xnest,
            }));
        self.0
            .frames
            .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
        Ok(())
    }
}
