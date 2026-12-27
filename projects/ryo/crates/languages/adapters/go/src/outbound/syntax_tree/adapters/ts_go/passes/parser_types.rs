//! Iterative Go 1.24 core type parsing steps (pointers, slices, arrays, maps, chans, structs, interfaces).

use super::super::constants::NONE_NODE;
use super::super::schemas;
use super::super::types::LexKind;
use super::parser::GoParser;
use super::parser_frames::{
    CallableBodyRule, DeclFrame, ExprFrame, ParamFrame, ParseFrame, TypeFrame,
};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSpan, Flag};

/// Whether `kind` can begin a Go `_simple_type`.
#[inline]
pub(super) const fn starts_simple_type(kind: LexKind) -> Flag {
    if matches!(
        kind,
        LexKind::Ident
            | LexKind::Mul
            | LexKind::Lbrack
            | LexKind::KwMap
            | LexKind::KwStruct
            | LexKind::KwInterface
            | LexKind::KwFunc
            | LexKind::KwChan
            | LexKind::Arrow
            | LexKind::Tilde
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether `kind` can begin a Go `_type` (including parenthesized `(T)`).
#[inline]
pub(super) const fn starts_type(kind: LexKind) -> Flag {
    if matches!(kind, LexKind::Lparen) {
        Flag::Raised
    } else {
        starts_simple_type(kind)
    }
}

/// Classify whether a struct `FieldDeclaration` starting at `parser.pos` is an embedded field.
fn is_embedded_struct_field(parser: &GoParser<'_, '_>) -> Flag {
    let first = parser.cur().kind;
    if first == LexKind::Mul {
        return Flag::Raised;
    }
    if first != LexKind::Ident {
        return Flag::Lowered;
    }
    let next = parser.peek(1_usize).kind;
    if next == LexKind::Comma {
        return Flag::Lowered;
    }
    if matches!(
        next,
        LexKind::Semi
            | LexKind::AsiSemi
            | LexKind::Rbrace
            | LexKind::StringLit
            | LexKind::RawStringLit
            | LexKind::Period
    ) {
        return Flag::Raised;
    }
    if next == LexKind::Lbrack {
        let close = parser.find_matching_delim(parser.pos.saturating_add(1_usize));
        let after = parser
            .tokens
            .get(close.saturating_add(1_usize))
            .map_or(LexKind::Eof, |tok| tok.kind);
        return if matches!(
            after,
            LexKind::Semi
                | LexKind::AsiSemi
                | LexKind::Rbrace
                | LexKind::StringLit
                | LexKind::RawStringLit
        ) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
    }
    Flag::Lowered
}

/// Dispatch one core type [`TypeFrame`] step.
pub(super) fn step(parser: &mut GoParser<'_, '_>, frame: TypeFrame) -> Result<(), ByteSpan> {
    match frame {
        TypeFrame::ParseType => TypePass(parser).start_full_type(),
        TypeFrame::ParseSimpleType => TypePass(parser).start_simple_type(),
        TypeFrame::FinishPointer { start } => {
            let inner = parser.pop_val()?;
            let ptr = parser.alloc_node(Node::PointerType, start, start);
            let mut last = NONE_NODE;
            parser.append_child(ptr, &mut last, inner, Role::None);
            parser.values.push(ptr);
            Ok(())
        }
        TypeFrame::FinishNegated { start } => {
            let inner = parser.pop_val()?;
            let neg = parser.alloc_node(Node::NegatedType, start, start);
            let mut last = NONE_NODE;
            parser.append_child(neg, &mut last, inner, Role::None);
            parser.values.push(neg);
            Ok(())
        }
        TypeFrame::FinishParen { start, saved_xnest } => {
            let inner = parser.pop_val()?;
            parser.xnest = saved_xnest;
            let rp = parser.expect(LexKind::Rparen)?;
            let paren = parser.alloc_node(Node::ParenthesizedType, start, rp.end);
            let mut last = NONE_NODE;
            parser.append_child(paren, &mut last, inner, Role::None);
            parser.set_end(paren, rp.end);
            parser.values.push(paren);
            Ok(())
        }
        TypeFrame::ArrayAfterLen { arr, saved_xnest } => {
            let len_expr = parser.pop_val()?;
            parser.xnest = saved_xnest;
            parser.expect_kind(LexKind::Rbrack)?;
            let mut last = NONE_NODE;
            parser.append_child(arr, &mut last, len_expr, Role::Length);
            parser.frames.push(ParseFrame::Type(TypeFrame::FinishElem {
                node: arr,
                last_child: last,
            }));
            parser.frames.push(ParseFrame::Type(TypeFrame::ParseType));
            Ok(())
        }
        TypeFrame::FinishElem {
            node,
            mut last_child,
        } => {
            let elem = parser.pop_val()?;
            parser.append_child(node, &mut last_child, elem, Role::Element);
            parser.values.push(node);
            Ok(())
        }
        TypeFrame::MapAfterKey { map, saved_xnest } => {
            let key = parser.pop_val()?;
            parser.xnest = saved_xnest;
            parser.expect_kind(LexKind::Rbrack)?;
            let mut last = NONE_NODE;
            parser.append_child(map, &mut last, key, Role::Key);
            parser.frames.push(ParseFrame::Type(TypeFrame::FinishValue {
                node: map,
                last_child: last,
            }));
            parser.frames.push(ParseFrame::Type(TypeFrame::ParseType));
            Ok(())
        }
        TypeFrame::FinishValue {
            node,
            mut last_child,
        } => {
            let val = parser.pop_val()?;
            parser.append_child(node, &mut last_child, val, Role::Value);
            parser.values.push(node);
            Ok(())
        }
        TypeFrame::FinishGeneric { generic, mut base } => {
            let args = parser.pop_val()?;
            parser.append_child(generic, &mut base, args, Role::TypeArguments);
            parser.values.push(generic);
            Ok(())
        }
        TypeFrame::StructFieldNext { .. }
        | TypeFrame::StructFieldFinish { .. }
        | TypeFrame::InterfaceElemNext { .. }
        | TypeFrame::InterfaceElemAfter { .. } => TypePass(parser).step_member_frame(frame),
    }
}

/// Parse `[]T`, `[...]T`, or `[len]T` starting at `[`.
pub(super) fn start_slice_or_array_type(parser: &mut GoParser<'_, '_>) -> Result<(), ByteSpan> {
    let lb = parser.expect(LexKind::Lbrack)?;
    if parser.cur().kind == LexKind::Rbrack {
        parser.pos = parser.pos.saturating_add(1_usize);
        let slice = parser.alloc_node(Node::SliceType, lb.start, lb.end);
        parser.frames.push(ParseFrame::Type(TypeFrame::FinishElem {
            node: slice,
            last_child: NONE_NODE,
        }));
        parser.frames.push(ParseFrame::Type(TypeFrame::ParseType));
        return Ok(());
    }
    if parser.cur().kind == LexKind::Ellipsis {
        parser.pos = parser.pos.saturating_add(1_usize);
        parser.expect_kind(LexKind::Rbrack)?;
        let arr = parser.alloc_node(Node::ImplicitLengthArrayType, lb.start, lb.end);
        parser.frames.push(ParseFrame::Type(TypeFrame::FinishElem {
            node: arr,
            last_child: NONE_NODE,
        }));
        parser.frames.push(ParseFrame::Type(TypeFrame::ParseType));
        return Ok(());
    }
    let arr = parser.alloc_node(Node::ArrayType, lb.start, lb.end);
    let saved_xnest = parser.xnest;
    parser.xnest = parser.xnest.saturating_add(1_i32);
    parser
        .frames
        .push(ParseFrame::Type(TypeFrame::ArrayAfterLen {
            arr,
            saved_xnest,
        }));
    parser
        .frames
        .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
    Ok(())
}

/// Parse `struct { ... }`.
pub(super) fn start_struct_type(parser: &mut GoParser<'_, '_>) -> Result<(), ByteSpan> {
    let kw = parser.expect(LexKind::KwStruct)?;
    let lb = parser.expect(LexKind::Lbrace)?;
    let struct_node = parser.alloc_node(Node::StructType, kw.start, lb.end);
    let list = parser.alloc_node(Node::FieldDeclarationList, lb.start, lb.end);
    let mut struct_last = NONE_NODE;
    parser.append_child(struct_node, &mut struct_last, list, Role::None);
    parser
        .frames
        .push(ParseFrame::Type(TypeFrame::StructFieldNext {
            list,
            last_child: NONE_NODE,
            struct_node,
        }));
    Ok(())
}

/// Parse `interface { ... }`.
pub(super) fn start_interface_type(parser: &mut GoParser<'_, '_>) -> Result<(), ByteSpan> {
    let kw = parser.expect(LexKind::KwInterface)?;
    let lb = parser.expect(LexKind::Lbrace)?;
    let iface = parser.alloc_node(Node::InterfaceType, kw.start, lb.end);
    parser
        .frames
        .push(ParseFrame::Type(TypeFrame::InterfaceElemNext {
            iface,
            last_child: NONE_NODE,
        }));
    Ok(())
}

/// Stateful pass wrapper for `parser_types.rs` methods over [`GoParser`].
struct TypePass<'a, 'src, 'buf>(&'a mut GoParser<'src, 'buf>);

impl TypePass<'_, '_, '_> {
    /// Dispatch struct-field and interface-element [`TypeFrame`] steps.
    fn step_member_frame(&mut self, frame: TypeFrame) -> Result<(), ByteSpan> {
        match frame {
            TypeFrame::StructFieldNext {
                list,
                last_child,
                struct_node,
            } => self.step_struct_field_next(list, last_child, struct_node),
            TypeFrame::StructFieldFinish {
                decl,
                mut last_child,
                list,
                mut list_last,
                struct_node,
            } => {
                let ty = self.0.pop_val()?;
                self.0.append_child(decl, &mut last_child, ty, Role::Type);
                if matches!(
                    self.0.cur().kind,
                    LexKind::StringLit | LexKind::RawStringLit
                ) {
                    let tag_tok = self.0.bump();
                    let tag_node = self.0.emit_string_literal(tag_tok);
                    self.0
                        .append_child(decl, &mut last_child, tag_node, Role::Tag);
                }
                self.0.append_child(list, &mut list_last, decl, Role::None);
                if self.0.cur().kind != LexKind::Rbrace && self.0.eat_semi() == Flag::Lowered {
                    return Err(self.0.err_here());
                }
                self.0
                    .frames
                    .push(ParseFrame::Type(TypeFrame::StructFieldNext {
                        list,
                        last_child: list_last,
                        struct_node,
                    }));
                Ok(())
            }
            TypeFrame::InterfaceElemNext { iface, last_child } => {
                self.step_interface_elem_next(iface, last_child);
                Ok(())
            }
            TypeFrame::InterfaceElemAfter {
                iface,
                mut last_child,
            } => {
                let elem = self.0.pop_val()?;
                self.0
                    .append_child(iface, &mut last_child, elem, Role::None);
                if self.0.cur().kind != LexKind::Rbrace && self.0.eat_semi() == Flag::Lowered {
                    return Err(self.0.err_here());
                }
                self.0
                    .frames
                    .push(ParseFrame::Type(TypeFrame::InterfaceElemNext {
                        iface,
                        last_child,
                    }));
                Ok(())
            }
            TypeFrame::ParseType
            | TypeFrame::ParseSimpleType
            | TypeFrame::FinishPointer { .. }
            | TypeFrame::FinishNegated { .. }
            | TypeFrame::FinishParen { .. }
            | TypeFrame::ArrayAfterLen { .. }
            | TypeFrame::FinishElem { .. }
            | TypeFrame::MapAfterKey { .. }
            | TypeFrame::FinishValue { .. }
            | TypeFrame::FinishGeneric { .. } => Err(self.0.err_here()),
        }
    }

    /// Parse a full Go `_type` (allowing leading `(` parenthesized types).
    fn start_full_type(&mut self) -> Result<(), ByteSpan> {
        if self.0.cur().kind == LexKind::Lparen {
            let lp = self.0.bump();
            let saved_xnest = self.0.xnest;
            self.0.xnest = self.0.xnest.saturating_add(1_i32);
            self.0.frames.push(ParseFrame::Type(TypeFrame::FinishParen {
                start: lp.start,
                saved_xnest,
            }));
            self.0.frames.push(ParseFrame::Type(TypeFrame::ParseType));
            return Ok(());
        }
        self.start_simple_type()
    }

    /// Parse a Go `_simple_type` (all Go types other than top-level parenthesized types).
    fn start_simple_type(&mut self) -> Result<(), ByteSpan> {
        let kind = self.0.cur().kind;
        if kind == LexKind::Ident {
            self.start_named_or_generic_type()
        } else if kind == LexKind::Mul {
            let star = self.0.bump();
            self.0
                .frames
                .push(ParseFrame::Type(TypeFrame::FinishPointer {
                    start: star.start,
                }));
            self.0.frames.push(ParseFrame::Type(TypeFrame::ParseType));
            Ok(())
        } else if kind == LexKind::Tilde {
            let tilde = self.0.bump();
            self.0
                .frames
                .push(ParseFrame::Type(TypeFrame::FinishNegated {
                    start: tilde.start,
                }));
            self.0.frames.push(ParseFrame::Type(TypeFrame::ParseType));
            Ok(())
        } else if kind == LexKind::Lbrack {
            start_slice_or_array_type(self.0)
        } else if kind == LexKind::KwMap {
            let kw = self.0.bump();
            self.0.expect_kind(LexKind::Lbrack)?;
            let map = self.0.alloc_node(Node::MapType, kw.start, kw.end);
            let saved_xnest = self.0.xnest;
            self.0.xnest = self.0.xnest.saturating_add(1_i32);
            self.0.frames.push(ParseFrame::Type(TypeFrame::MapAfterKey {
                map,
                saved_xnest,
            }));
            self.0.frames.push(ParseFrame::Type(TypeFrame::ParseType));
            Ok(())
        } else if kind == LexKind::KwChan {
            let kw = self.0.bump();
            let ch_node = self.0.alloc_node(Node::ChannelType, kw.start, kw.end);
            if self.0.cur().kind == LexKind::Arrow {
                self.0.pos = self.0.pos.saturating_add(1_usize);
                self.0.set_op(ch_node, Token::Arrow);
            }
            self.0.frames.push(ParseFrame::Type(TypeFrame::FinishValue {
                node: ch_node,
                last_child: NONE_NODE,
            }));
            self.0.frames.push(ParseFrame::Type(TypeFrame::ParseType));
            Ok(())
        } else if kind == LexKind::Arrow {
            let arrow = self.0.bump();
            self.0.expect_kind(LexKind::KwChan)?;
            let ch_node = self.0.alloc_node(Node::ChannelType, arrow.start, arrow.end);
            self.0.set_op(ch_node, Token::Arrow);
            self.0.frames.push(ParseFrame::Type(TypeFrame::FinishValue {
                node: ch_node,
                last_child: NONE_NODE,
            }));
            self.0.frames.push(ParseFrame::Type(TypeFrame::ParseType));
            Ok(())
        } else if kind == LexKind::KwStruct {
            start_struct_type(self.0)
        } else if kind == LexKind::KwInterface {
            start_interface_type(self.0)
        } else if kind == LexKind::KwFunc {
            let kw = self.0.bump();
            let fty = self.0.alloc_node(Node::FunctionType, kw.start, kw.end);
            self.0
                .frames
                .push(ParseFrame::Decl(DeclFrame::CallableAfterParams {
                    callable: fty,
                    last_child: NONE_NODE,
                    body_rule: CallableBodyRule::Forbidden,
                }));
            self.0
                .frames
                .push(ParseFrame::Param(ParamFrame::ParseParamList));
            Ok(())
        } else {
            Err(self.0.err_here())
        }
    }

    /// Parse `TypeIdentifier`, `QualifiedType` (`pkg.T`), or `GenericType` (`T[A]`, `pkg.T[A]`).
    fn start_named_or_generic_type(&mut self) -> Result<(), ByteSpan> {
        let first = self.0.expect(LexKind::Ident)?;
        let base = if self.0.cur().kind == LexKind::Period {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            let member = self.0.expect(LexKind::Ident)?;
            let qt = self
                .0
                .alloc_node(Node::QualifiedType, first.start, member.end);
            let pkg = self
                .0
                .alloc_node(Node::PackageIdentifier, first.start, first.end);
            let ty = self
                .0
                .alloc_node(Node::TypeIdentifier, member.start, member.end);
            let mut last = NONE_NODE;
            self.0.append_child(qt, &mut last, pkg, Role::Package);
            self.0.append_child(qt, &mut last, ty, Role::Name);
            qt
        } else {
            self.0
                .alloc_node(Node::TypeIdentifier, first.start, first.end)
        };
        if self.0.cur().kind == LexKind::Lbrack {
            let base_start = self
                .0
                .draft
                .get(schemas::u32_to_usize(base))
                .map_or(first.start, |node| node.start);
            let generic = self.0.alloc_node(Node::GenericType, base_start, base_start);
            let mut last = NONE_NODE;
            self.0.append_child(generic, &mut last, base, Role::Type);
            self.0
                .frames
                .push(ParseFrame::Type(TypeFrame::FinishGeneric { generic, base }));
            self.0
                .frames
                .push(ParseFrame::Param(ParamFrame::ParseTypeArgs));
            return Ok(());
        }
        self.0.values.push(base);
        Ok(())
    }

    /// Parse next `FieldDeclaration` inside `FieldDeclarationList`.
    fn step_struct_field_next(
        &mut self,
        list: u32,
        last_child: u32,
        struct_node: u32,
    ) -> Result<(), ByteSpan> {
        self.0.skip_asi_semis();
        while self.0.cur().kind == LexKind::Semi {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            self.0.skip_asi_semis();
        }
        if self.0.cur().kind == LexKind::Rbrace {
            let rb = self.0.bump();
            self.0.set_end(list, rb.end);
            self.0.set_end(struct_node, rb.end);
            self.0.values.push(struct_node);
            return Ok(());
        }
        let start = self.0.cur().start;
        let decl = self.0.alloc_node(Node::FieldDeclaration, start, start);
        if is_embedded_struct_field(self.0) == Flag::Raised {
            if self.0.cur().kind == LexKind::Mul {
                self.0.pos = self.0.pos.saturating_add(1_usize);
            }
            self.0
                .frames
                .push(ParseFrame::Type(TypeFrame::StructFieldFinish {
                    decl,
                    last_child: NONE_NODE,
                    list,
                    list_last: last_child,
                    struct_node,
                }));
            return self.start_named_or_generic_type();
        }
        let mut decl_last = NONE_NODE;
        let first = self.0.expect(LexKind::Ident)?;
        let first_id = self
            .0
            .alloc_node(Node::FieldIdentifier, first.start, first.end);
        self.0
            .append_child(decl, &mut decl_last, first_id, Role::Name);
        while self.0.cur().kind == LexKind::Comma {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            let next = self.0.expect(LexKind::Ident)?;
            let next_id = self
                .0
                .alloc_node(Node::FieldIdentifier, next.start, next.end);
            self.0
                .append_child(decl, &mut decl_last, next_id, Role::Name);
        }
        self.0
            .frames
            .push(ParseFrame::Type(TypeFrame::StructFieldFinish {
                decl,
                last_child: decl_last,
                list,
                list_last: last_child,
                struct_node,
            }));
        self.0.frames.push(ParseFrame::Type(TypeFrame::ParseType));
        Ok(())
    }

    /// Parse next `MethodElem` or `TypeElem` inside `InterfaceType`.
    fn step_interface_elem_next(&mut self, iface: u32, last_child: u32) {
        self.0.skip_asi_semis();
        while self.0.cur().kind == LexKind::Semi {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            self.0.skip_asi_semis();
        }
        if self.0.cur().kind == LexKind::Rbrace {
            let rb = self.0.bump();
            self.0.set_end(iface, rb.end);
            self.0.values.push(iface);
            return;
        }
        self.0
            .frames
            .push(ParseFrame::Type(TypeFrame::InterfaceElemAfter {
                iface,
                last_child,
            }));
        if self.0.cur().kind == LexKind::Ident && self.0.peek(1_usize).kind == LexKind::Lparen {
            let name_tok = self.0.bump();
            let method = self
                .0
                .alloc_node(Node::MethodElem, name_tok.start, name_tok.end);
            let name = self
                .0
                .alloc_node(Node::FieldIdentifier, name_tok.start, name_tok.end);
            let mut last = NONE_NODE;
            self.0.append_child(method, &mut last, name, Role::Name);
            self.0
                .frames
                .push(ParseFrame::Decl(DeclFrame::CallableAfterParams {
                    callable: method,
                    last_child: last,
                    body_rule: CallableBodyRule::Forbidden,
                }));
            self.0
                .frames
                .push(ParseFrame::Param(ParamFrame::ParseParamList));
            return;
        }
        self.0
            .frames
            .push(ParseFrame::Param(ParamFrame::ParseTypeElem {
                kind: Node::TypeElem,
            }));
    }
}
