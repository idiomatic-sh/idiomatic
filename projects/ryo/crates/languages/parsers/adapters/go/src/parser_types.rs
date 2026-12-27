//! Iterative Go 1.24 core type parsing steps (pointers, slices, arrays, maps, chans, structs, interfaces).

use crate::parser_frames::{
    GoCallableBodyRule, GoDeclFrame, GoExprFrame, GoParamFrame, GoParseFrame, GoTypeFrame,
};
use crate::parser_state::GoParserState;
use crate::syntax::{GoField, GoFlag, GoNodeKind};
use crate::tokens::{GoLexKind, GoTokenKind};
use ryo_parser::{NO_NODE, ParseError};

/// Whether `kind` can begin a Go `_simple_type`.
#[inline]
pub(crate) const fn starts_simple_type(kind: GoLexKind) -> GoFlag {
    if matches!(
        kind,
        GoLexKind::Ident
            | GoLexKind::Mul
            | GoLexKind::Lbrack
            | GoLexKind::KwMap
            | GoLexKind::KwStruct
            | GoLexKind::KwInterface
            | GoLexKind::KwFunc
            | GoLexKind::KwChan
            | GoLexKind::Arrow
            | GoLexKind::Tilde
    ) {
        GoFlag::Yes
    } else {
        GoFlag::No
    }
}

/// Whether `kind` can begin a Go `_type` (including parenthesized `(T)`).
#[inline]
pub(crate) const fn starts_type(kind: GoLexKind) -> GoFlag {
    if matches!(kind, GoLexKind::Lparen) {
        GoFlag::Yes
    } else {
        starts_simple_type(kind)
    }
}

/// Classify whether a struct `FieldDeclaration` starting at `parser.pos` is an embedded field.
fn is_embedded_struct_field(parser: &GoParserState<'_, '_>) -> GoFlag {
    let first = parser.cur().kind;
    if first == GoLexKind::Mul {
        return GoFlag::Yes;
    }
    if first != GoLexKind::Ident {
        return GoFlag::No;
    }
    let next = parser.peek(1_usize).kind;
    if next == GoLexKind::Comma {
        return GoFlag::No;
    }
    if matches!(
        next,
        GoLexKind::Semi
            | GoLexKind::AsiSemi
            | GoLexKind::Rbrace
            | GoLexKind::StringLit
            | GoLexKind::RawStringLit
            | GoLexKind::Period
    ) {
        return GoFlag::Yes;
    }
    if next == GoLexKind::Lbrack {
        let close = parser.find_matching_delim(parser.pos.saturating_add(1_usize));
        let after = parser.token_kind_at(close.saturating_add(1_usize));
        return if matches!(
            after,
            GoLexKind::Semi
                | GoLexKind::AsiSemi
                | GoLexKind::Rbrace
                | GoLexKind::StringLit
                | GoLexKind::RawStringLit
        ) {
            GoFlag::Yes
        } else {
            GoFlag::No
        };
    }
    GoFlag::No
}

/// Dispatch one core type [`GoTypeFrame`] step.
pub(crate) fn step(
    parser: &mut GoParserState<'_, '_>,
    frame: GoTypeFrame,
) -> Result<(), ParseError> {
    match frame {
        GoTypeFrame::ParseType => parser.start_full_type(),
        GoTypeFrame::ParseSimpleType => parser.start_simple_type(),
        GoTypeFrame::FinishPointer { start } => {
            let inner = parser.pop_val()?;
            let ptr = parser.alloc_node(GoNodeKind::PointerType, start, start);
            parser.append_final_child(ptr, NO_NODE, inner, GoField::None);
            parser.values.push(ptr);
            Ok(())
        }
        GoTypeFrame::FinishNegated { start } => {
            let inner = parser.pop_val()?;
            let neg = parser.alloc_node(GoNodeKind::NegatedType, start, start);
            parser.append_final_child(neg, NO_NODE, inner, GoField::None);
            parser.values.push(neg);
            Ok(())
        }
        GoTypeFrame::FinishParen { start, saved_xnest } => {
            let inner = parser.pop_val()?;
            parser.xnest = saved_xnest;
            let rp = parser.expect(GoLexKind::Rparen)?;
            let paren = parser.alloc_node(GoNodeKind::ParenthesizedType, start, u32::from(rp.end));
            parser.append_final_child(paren, NO_NODE, inner, GoField::None);
            parser.set_end(paren, u32::from(rp.end));
            parser.values.push(paren);
            Ok(())
        }
        GoTypeFrame::ArrayAfterLen { arr, saved_xnest } => {
            let len_expr = parser.pop_val()?;
            parser.xnest = saved_xnest;
            parser.expect_kind(GoLexKind::Rbrack)?;
            let last = parser.append_child(arr, NO_NODE, len_expr, GoField::Length);
            parser
                .frames
                .push(GoParseFrame::Type(GoTypeFrame::FinishElem {
                    node: arr,
                    last_child: last,
                }));
            parser
                .frames
                .push(GoParseFrame::Type(GoTypeFrame::ParseType));
            Ok(())
        }
        GoTypeFrame::FinishElem { node, last_child } => {
            let elem = parser.pop_val()?;
            parser.append_final_child(node, last_child, elem, GoField::Element);
            parser.values.push(node);
            Ok(())
        }
        GoTypeFrame::MapAfterKey { map, saved_xnest } => {
            let key = parser.pop_val()?;
            parser.xnest = saved_xnest;
            parser.expect_kind(GoLexKind::Rbrack)?;
            let last = parser.append_child(map, NO_NODE, key, GoField::Key);
            parser
                .frames
                .push(GoParseFrame::Type(GoTypeFrame::FinishValue {
                    node: map,
                    last_child: last,
                }));
            parser
                .frames
                .push(GoParseFrame::Type(GoTypeFrame::ParseType));
            Ok(())
        }
        GoTypeFrame::FinishValue { node, last_child } => {
            let val = parser.pop_val()?;
            parser.append_final_child(node, last_child, val, GoField::Value);
            parser.values.push(node);
            Ok(())
        }
        GoTypeFrame::FinishGeneric { generic, base } => {
            let args = parser.pop_val()?;
            parser.append_final_child(generic, base, args, GoField::TypeArguments);
            parser.values.push(generic);
            Ok(())
        }
        GoTypeFrame::StructFieldNext { .. }
        | GoTypeFrame::StructFieldFinish { .. }
        | GoTypeFrame::InterfaceElemNext { .. }
        | GoTypeFrame::InterfaceElemAfter { .. } => parser.step_member_frame(frame),
    }
}

/// Parse `[]T`, `[...]T`, or `[len]T` starting at `[`.
pub(crate) fn start_slice_or_array_type(
    parser: &mut GoParserState<'_, '_>,
) -> Result<(), ParseError> {
    let lb = parser.expect(GoLexKind::Lbrack)?;
    let lb_start = u32::from(lb.start);
    let lb_end = u32::from(lb.end);
    if parser.cur().kind == GoLexKind::Rbrack {
        parser.pos = parser.pos.saturating_add(1_usize);
        let slice = parser.alloc_node(GoNodeKind::SliceType, lb_start, lb_end);
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::FinishElem {
                node: slice,
                last_child: NO_NODE,
            }));
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::ParseType));
        return Ok(());
    }
    if parser.cur().kind == GoLexKind::Ellipsis {
        parser.pos = parser.pos.saturating_add(1_usize);
        parser.expect_kind(GoLexKind::Rbrack)?;
        let arr = parser.alloc_node(GoNodeKind::ImplicitLengthArrayType, lb_start, lb_end);
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::FinishElem {
                node: arr,
                last_child: NO_NODE,
            }));
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::ParseType));
        return Ok(());
    }
    let arr = parser.alloc_node(GoNodeKind::ArrayType, lb_start, lb_end);
    let saved_xnest = parser.xnest;
    parser.xnest = parser.xnest.saturating_add(1_i32);
    parser
        .frames
        .push(GoParseFrame::Type(GoTypeFrame::ArrayAfterLen {
            arr,
            saved_xnest,
        }));
    parser
        .frames
        .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
    Ok(())
}

/// Parse `struct { ... }`.
pub(crate) fn start_struct_type(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let kw = parser.expect(GoLexKind::KwStruct)?;
    let lb = parser.expect(GoLexKind::Lbrace)?;
    let struct_node = parser.alloc_node(
        GoNodeKind::StructType,
        u32::from(kw.start),
        u32::from(lb.end),
    );
    let list = parser.alloc_node(
        GoNodeKind::FieldDeclarationList,
        u32::from(lb.start),
        u32::from(lb.end),
    );
    parser.append_final_child(struct_node, NO_NODE, list, GoField::None);
    parser
        .frames
        .push(GoParseFrame::Type(GoTypeFrame::StructFieldNext {
            list,
            last_child: NO_NODE,
            struct_node,
        }));
    Ok(())
}

/// Parse `interface { ... }`.
pub(crate) fn start_interface_type(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let kw = parser.expect(GoLexKind::KwInterface)?;
    let lb = parser.expect(GoLexKind::Lbrace)?;
    let iface = parser.alloc_node(
        GoNodeKind::InterfaceType,
        u32::from(kw.start),
        u32::from(lb.end),
    );
    parser
        .frames
        .push(GoParseFrame::Type(GoTypeFrame::InterfaceElemNext {
            iface,
            last_child: NO_NODE,
        }));
    Ok(())
}

/// Internal type-parsing step operations implemented directly on [`GoParserState`].
trait GoTypeStep {
    /// Dispatch struct-field and interface-element [`GoTypeFrame`] steps.
    fn step_member_frame(&mut self, frame: GoTypeFrame) -> Result<(), ParseError>;
    /// Parse a full Go `_type` (allowing leading `(` parenthesized types).
    fn start_full_type(&mut self) -> Result<(), ParseError>;
    /// Parse a Go `_simple_type` (all Go types other than top-level parenthesized types).
    fn start_simple_type(&mut self) -> Result<(), ParseError>;
    /// Parse `TypeIdentifier`, `QualifiedType` (`pkg.T`), or `GenericType` (`T[A]`, `pkg.T[A]`).
    fn start_named_or_generic_type(&mut self) -> Result<(), ParseError>;
    /// Parse next `FieldDeclaration` inside `FieldDeclarationList`.
    fn step_struct_field_next(
        &mut self,
        list: u32,
        last_child: u32,
        struct_node: u32,
    ) -> Result<(), ParseError>;
    /// Parse next `MethodElem` or `TypeElem` inside `InterfaceType`.
    fn step_interface_elem_next(&mut self, iface: u32, last_child: u32);
}

impl GoTypeStep for GoParserState<'_, '_> {
    fn step_member_frame(&mut self, frame: GoTypeFrame) -> Result<(), ParseError> {
        match frame {
            GoTypeFrame::StructFieldNext {
                list,
                last_child,
                struct_node,
            } => self.step_struct_field_next(list, last_child, struct_node),
            GoTypeFrame::StructFieldFinish {
                decl,
                last_child,
                list,
                list_last,
                struct_node,
            } => {
                let ty = self.pop_val()?;
                let decl_last = self.append_child(decl, last_child, ty, GoField::Type);
                if matches!(
                    self.cur().kind,
                    GoLexKind::StringLit | GoLexKind::RawStringLit
                ) {
                    let tag_tok = self.bump();
                    let tag_node = self.emit_string_literal(tag_tok);
                    self.append_final_child(decl, decl_last, tag_node, GoField::Tag);
                }
                let next_list_last = self.append_child(list, list_last, decl, GoField::None);
                if self.cur().kind != GoLexKind::Rbrace && self.eat_semi() == GoFlag::No {
                    return Err(self.err_here("expected semicolon after struct field"));
                }
                self.frames
                    .push(GoParseFrame::Type(GoTypeFrame::StructFieldNext {
                        list,
                        last_child: next_list_last,
                        struct_node,
                    }));
                Ok(())
            }
            GoTypeFrame::InterfaceElemNext { iface, last_child } => {
                self.step_interface_elem_next(iface, last_child);
                Ok(())
            }
            GoTypeFrame::InterfaceElemAfter { iface, last_child } => {
                let elem = self.pop_val()?;
                let next_last = self.append_child(iface, last_child, elem, GoField::None);
                if self.cur().kind != GoLexKind::Rbrace && self.eat_semi() == GoFlag::No {
                    return Err(self.err_here("expected semicolon after interface element"));
                }
                self.frames
                    .push(GoParseFrame::Type(GoTypeFrame::InterfaceElemNext {
                        iface,
                        last_child: next_last,
                    }));
                Ok(())
            }
            GoTypeFrame::ParseType
            | GoTypeFrame::ParseSimpleType
            | GoTypeFrame::FinishPointer { .. }
            | GoTypeFrame::FinishNegated { .. }
            | GoTypeFrame::FinishParen { .. }
            | GoTypeFrame::ArrayAfterLen { .. }
            | GoTypeFrame::FinishElem { .. }
            | GoTypeFrame::MapAfterKey { .. }
            | GoTypeFrame::FinishValue { .. }
            | GoTypeFrame::FinishGeneric { .. } => Err(self.err_here("unexpected type frame")),
        }
    }

    fn start_full_type(&mut self) -> Result<(), ParseError> {
        if self.cur().kind == GoLexKind::Lparen {
            let lp = self.bump();
            let saved_xnest = self.xnest;
            self.xnest = self.xnest.saturating_add(1_i32);
            self.frames
                .push(GoParseFrame::Type(GoTypeFrame::FinishParen {
                    start: u32::from(lp.start),
                    saved_xnest,
                }));
            self.frames.push(GoParseFrame::Type(GoTypeFrame::ParseType));
            return Ok(());
        }
        self.start_simple_type()
    }

    fn start_simple_type(&mut self) -> Result<(), ParseError> {
        let kind = self.cur().kind;
        if kind == GoLexKind::Ident {
            self.start_named_or_generic_type()
        } else if kind == GoLexKind::Mul {
            let star = self.bump();
            self.frames
                .push(GoParseFrame::Type(GoTypeFrame::FinishPointer {
                    start: u32::from(star.start),
                }));
            self.frames.push(GoParseFrame::Type(GoTypeFrame::ParseType));
            Ok(())
        } else if kind == GoLexKind::Tilde {
            let tilde = self.bump();
            self.frames
                .push(GoParseFrame::Type(GoTypeFrame::FinishNegated {
                    start: u32::from(tilde.start),
                }));
            self.frames.push(GoParseFrame::Type(GoTypeFrame::ParseType));
            Ok(())
        } else if kind == GoLexKind::Lbrack {
            start_slice_or_array_type(self)
        } else if kind == GoLexKind::KwMap {
            let kw = self.bump();
            self.expect_kind(GoLexKind::Lbrack)?;
            let map = self.alloc_node(GoNodeKind::MapType, u32::from(kw.start), u32::from(kw.end));
            let saved_xnest = self.xnest;
            self.xnest = self.xnest.saturating_add(1_i32);
            self.frames
                .push(GoParseFrame::Type(GoTypeFrame::MapAfterKey {
                    map,
                    saved_xnest,
                }));
            self.frames.push(GoParseFrame::Type(GoTypeFrame::ParseType));
            Ok(())
        } else if kind == GoLexKind::KwChan {
            let kw = self.bump();
            let ch_node = self.alloc_node(
                GoNodeKind::ChannelType,
                u32::from(kw.start),
                u32::from(kw.end),
            );
            if self.cur().kind == GoLexKind::Arrow {
                self.pos = self.pos.saturating_add(1_usize);
                self.set_op(ch_node, GoTokenKind::Arrow);
            }
            self.frames
                .push(GoParseFrame::Type(GoTypeFrame::FinishValue {
                    node: ch_node,
                    last_child: NO_NODE,
                }));
            self.frames.push(GoParseFrame::Type(GoTypeFrame::ParseType));
            Ok(())
        } else if kind == GoLexKind::Arrow {
            let arrow = self.bump();
            self.expect_kind(GoLexKind::KwChan)?;
            let ch_node = self.alloc_node(
                GoNodeKind::ChannelType,
                u32::from(arrow.start),
                u32::from(arrow.end),
            );
            self.set_op(ch_node, GoTokenKind::Arrow);
            self.frames
                .push(GoParseFrame::Type(GoTypeFrame::FinishValue {
                    node: ch_node,
                    last_child: NO_NODE,
                }));
            self.frames.push(GoParseFrame::Type(GoTypeFrame::ParseType));
            Ok(())
        } else if kind == GoLexKind::KwStruct {
            start_struct_type(self)
        } else if kind == GoLexKind::KwInterface {
            start_interface_type(self)
        } else if kind == GoLexKind::KwFunc {
            let kw = self.bump();
            let fty = self.alloc_node(
                GoNodeKind::FunctionType,
                u32::from(kw.start),
                u32::from(kw.end),
            );
            self.frames
                .push(GoParseFrame::Decl(GoDeclFrame::CallableAfterParams {
                    callable: fty,
                    last_child: NO_NODE,
                    body_rule: GoCallableBodyRule::Forbidden,
                }));
            self.frames
                .push(GoParseFrame::Param(GoParamFrame::ParseParamList));
            Ok(())
        } else {
            Err(self.err_here("expected Go type"))
        }
    }

    fn start_named_or_generic_type(&mut self) -> Result<(), ParseError> {
        let first = self.expect(GoLexKind::Ident)?;
        let first_start = u32::from(first.start);
        let first_end = u32::from(first.end);
        let base = if self.cur().kind == GoLexKind::Period {
            self.pos = self.pos.saturating_add(1_usize);
            let member = self.expect(GoLexKind::Ident)?;
            let qt = self.alloc_node(
                GoNodeKind::QualifiedType,
                first_start,
                u32::from(member.end),
            );
            let pkg = self.alloc_node(GoNodeKind::PackageIdentifier, first_start, first_end);
            let ty = self.alloc_node(
                GoNodeKind::TypeIdentifier,
                u32::from(member.start),
                u32::from(member.end),
            );
            let after_pkg = self.append_child(qt, NO_NODE, pkg, GoField::Package);
            self.append_final_child(qt, after_pkg, ty, GoField::Name);
            qt
        } else {
            self.alloc_node(GoNodeKind::TypeIdentifier, first_start, first_end)
        };
        if self.cur().kind == GoLexKind::Lbrack {
            let base_start = self.draft_start_or(base, first_start);
            let generic = self.alloc_node(GoNodeKind::GenericType, base_start, base_start);
            self.append_final_child(generic, NO_NODE, base, GoField::Type);
            self.frames
                .push(GoParseFrame::Type(GoTypeFrame::FinishGeneric {
                    generic,
                    base,
                }));
            self.frames
                .push(GoParseFrame::Param(GoParamFrame::ParseTypeArgs));
            return Ok(());
        }
        self.values.push(base);
        Ok(())
    }

    fn step_struct_field_next(
        &mut self,
        list: u32,
        last_child: u32,
        struct_node: u32,
    ) -> Result<(), ParseError> {
        self.skip_asi_semis();
        while self.cur().kind == GoLexKind::Semi {
            self.pos = self.pos.saturating_add(1_usize);
            self.skip_asi_semis();
        }
        if self.cur().kind == GoLexKind::Rbrace {
            let rb = self.bump();
            self.set_end(list, u32::from(rb.end));
            self.set_end(struct_node, u32::from(rb.end));
            self.values.push(struct_node);
            return Ok(());
        }
        let start = u32::from(self.cur().start);
        let decl = self.alloc_node(GoNodeKind::FieldDeclaration, start, start);
        if is_embedded_struct_field(self) == GoFlag::Yes {
            if self.cur().kind == GoLexKind::Mul {
                self.pos = self.pos.saturating_add(1_usize);
            }
            self.frames
                .push(GoParseFrame::Type(GoTypeFrame::StructFieldFinish {
                    decl,
                    last_child: NO_NODE,
                    list,
                    list_last: last_child,
                    struct_node,
                }));
            return self.start_named_or_generic_type();
        }
        let first = self.expect(GoLexKind::Ident)?;
        let first_id = self.alloc_node(
            GoNodeKind::FieldIdentifier,
            u32::from(first.start),
            u32::from(first.end),
        );
        let mut decl_last = self.append_child(decl, NO_NODE, first_id, GoField::Name);
        while self.cur().kind == GoLexKind::Comma {
            self.pos = self.pos.saturating_add(1_usize);
            let next = self.expect(GoLexKind::Ident)?;
            let next_id = self.alloc_node(
                GoNodeKind::FieldIdentifier,
                u32::from(next.start),
                u32::from(next.end),
            );
            decl_last = self.append_child(decl, decl_last, next_id, GoField::Name);
        }
        self.frames
            .push(GoParseFrame::Type(GoTypeFrame::StructFieldFinish {
                decl,
                last_child: decl_last,
                list,
                list_last: last_child,
                struct_node,
            }));
        self.frames.push(GoParseFrame::Type(GoTypeFrame::ParseType));
        Ok(())
    }

    fn step_interface_elem_next(&mut self, iface: u32, last_child: u32) {
        self.skip_asi_semis();
        while self.cur().kind == GoLexKind::Semi {
            self.pos = self.pos.saturating_add(1_usize);
            self.skip_asi_semis();
        }
        if self.cur().kind == GoLexKind::Rbrace {
            let rb = self.bump();
            self.set_end(iface, u32::from(rb.end));
            self.values.push(iface);
            return;
        }
        self.frames
            .push(GoParseFrame::Type(GoTypeFrame::InterfaceElemAfter {
                iface,
                last_child,
            }));
        if self.cur().kind == GoLexKind::Ident && self.peek(1_usize).kind == GoLexKind::Lparen {
            let name_tok = self.bump();
            let method = self.alloc_node(
                GoNodeKind::MethodElem,
                u32::from(name_tok.start),
                u32::from(name_tok.end),
            );
            let name = self.alloc_node(
                GoNodeKind::FieldIdentifier,
                u32::from(name_tok.start),
                u32::from(name_tok.end),
            );
            let last = self.append_child(method, NO_NODE, name, GoField::Name);
            self.frames
                .push(GoParseFrame::Decl(GoDeclFrame::CallableAfterParams {
                    callable: method,
                    last_child: last,
                    body_rule: GoCallableBodyRule::Forbidden,
                }));
            self.frames
                .push(GoParseFrame::Param(GoParamFrame::ParseParamList));
            return;
        }
        self.frames
            .push(GoParseFrame::Param(GoParamFrame::ParseTypeElem {
                kind: GoNodeKind::TypeElem,
            }));
    }
}
