//! Iterative Go 1.24 core type parsing steps (pointers, slices, arrays, maps, chans, structs, interfaces).

use crate::constants::{
    GO_ERR_IFACE_ELEM_SEMI, GO_ERR_STRUCT_FIELD_SEMI, GO_ERR_TYPE, GO_ERR_TYPE_FRAME,
};
use crate::parser_frames::{
    GoCallableBodyRule, GoDeclFrame, GoParamFrame, GoParseFrame, GoTypeFrame,
};
use crate::parser_state::GoParserState;
use crate::parser_stmt_frames::GoExprFrame;
use crate::schema::{ExprNest, GoDraftNodeId, GoPrec, GoSyntaxMsg, GoTokPos};
use crate::syntax::{GoField, GoFlag, GoNodeKind};
use crate::tokens::{GoLexKind, GoTokenKind};
use ryo_parser::ParseError;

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
pub(super) fn is_embedded_struct_field(parser: &mut GoParserState<'_, '_>) -> GoFlag {
    let first = parser.cur().kind;
    if first == GoLexKind::Mul {
        return GoFlag::Yes;
    }
    if first != GoLexKind::Ident {
        return GoFlag::No;
    }
    let next = parser.peek(GoTokPos(1_usize)).kind;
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
        let close = parser.find_matching_delim(parser.pos.add_one());
        let after = parser.token_kind_at(close.add_one());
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
        GoTypeFrame::ParseType => start_full_type(parser),
        GoTypeFrame::ParseSimpleType => start_simple_type(parser),
        GoTypeFrame::FinishPointer { start } => {
            let inner = parser.pop_val()?;
            let ptr = parser.alloc_node(GoNodeKind::PointerType, start, start);
            parser.append_final_child(ptr, GoDraftNodeId::NONE, inner, GoField::None);
            parser.values.push(ptr);
            Ok(())
        }
        GoTypeFrame::FinishNegated { start } => {
            let inner = parser.pop_val()?;
            let neg = parser.alloc_node(GoNodeKind::NegatedType, start, start);
            parser.append_final_child(neg, GoDraftNodeId::NONE, inner, GoField::None);
            parser.values.push(neg);
            Ok(())
        }
        GoTypeFrame::FinishParen { start, saved_xnest } => {
            let inner = parser.pop_val()?;
            parser.xnest = saved_xnest;
            let rp = parser.expect(GoLexKind::Rparen)?;
            let paren = parser.alloc_node(GoNodeKind::ParenthesizedType, start, rp.end);
            parser.append_final_child(paren, GoDraftNodeId::NONE, inner, GoField::None);
            parser.set_end(paren, rp.end);
            parser.values.push(paren);
            Ok(())
        }
        GoTypeFrame::ArrayAfterLen { arr, saved_xnest } => {
            let len_expr = parser.pop_val()?;
            parser.xnest = saved_xnest;
            parser.expect_kind(GoLexKind::Rbrack)?;
            let last = parser.append_child(arr, GoDraftNodeId::NONE, len_expr, GoField::Length);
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
            let last = parser.append_child(map, GoDraftNodeId::NONE, key, GoField::Key);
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
        | GoTypeFrame::InterfaceElemAfter { .. } => step_member_frame(parser, frame),
    }
}

/// Parse `[]T`, `[...]T`, or `[len]T` starting at `[`.
pub(crate) fn start_slice_or_array_type(
    parser: &mut GoParserState<'_, '_>,
) -> Result<(), ParseError> {
    let lb = parser.expect(GoLexKind::Lbrack)?;
    if parser.cur().kind == GoLexKind::Rbrack {
        parser.advance();
        let slice = parser.alloc_node(GoNodeKind::SliceType, lb.start, lb.end);
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::FinishElem {
                node: slice,
                last_child: GoDraftNodeId::NONE,
            }));
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::ParseType));
        return Ok(());
    }
    if parser.cur().kind == GoLexKind::Ellipsis {
        parser.advance();
        parser.expect_kind(GoLexKind::Rbrack)?;
        let arr = parser.alloc_node(GoNodeKind::ImplicitLengthArrayType, lb.start, lb.end);
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::FinishElem {
                node: arr,
                last_child: GoDraftNodeId::NONE,
            }));
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::ParseType));
        return Ok(());
    }
    let arr = parser.alloc_node(GoNodeKind::ArrayType, lb.start, lb.end);
    let saved_xnest = parser.xnest;
    parser.xnest = ExprNest(parser.xnest.0.saturating_add(1_i32));
    parser
        .frames
        .push(GoParseFrame::Type(GoTypeFrame::ArrayAfterLen {
            arr,
            saved_xnest,
        }));
    parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
        min_prec: GoPrec::MIN,
    }));
    Ok(())
}

/// Parse `struct { ... }`.
pub(crate) fn start_struct_type(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let kw = parser.expect(GoLexKind::KwStruct)?;
    let lb = parser.expect(GoLexKind::Lbrace)?;
    let struct_node = parser.alloc_node(GoNodeKind::StructType, kw.start, lb.end);
    let list = parser.alloc_node(GoNodeKind::FieldDeclarationList, lb.start, lb.end);
    parser.append_final_child(struct_node, GoDraftNodeId::NONE, list, GoField::None);
    parser
        .frames
        .push(GoParseFrame::Type(GoTypeFrame::StructFieldNext {
            list,
            last_child: GoDraftNodeId::NONE,
            struct_node,
        }));
    Ok(())
}

/// Parse `interface { ... }`.
pub(crate) fn start_interface_type(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let kw = parser.expect(GoLexKind::KwInterface)?;
    let lb = parser.expect(GoLexKind::Lbrace)?;
    let iface = parser.alloc_node(GoNodeKind::InterfaceType, kw.start, lb.end);
    parser
        .frames
        .push(GoParseFrame::Type(GoTypeFrame::InterfaceElemNext {
            iface,
            last_child: GoDraftNodeId::NONE,
        }));
    Ok(())
}

/// Dispatch struct-field and interface-element [`GoTypeFrame`] steps.
pub(super) fn step_member_frame(
    parser: &mut GoParserState<'_, '_>,
    frame: GoTypeFrame,
) -> Result<(), ParseError> {
    match frame {
        GoTypeFrame::StructFieldNext {
            list,
            last_child,
            struct_node,
        } => step_struct_field_next(parser, list, last_child, struct_node),
        GoTypeFrame::StructFieldFinish {
            decl,
            last_child,
            list,
            list_last,
            struct_node,
        } => {
            let ty = parser.pop_val()?;
            let decl_last = parser.append_child(decl, last_child, ty, GoField::Type);
            if matches!(
                parser.cur().kind,
                GoLexKind::StringLit | GoLexKind::RawStringLit
            ) {
                let tag_tok = parser.bump();
                let tag_node = parser.emit_string_literal(tag_tok);
                parser.append_final_child(decl, decl_last, tag_node, GoField::Tag);
            }
            let next_list_last = parser.append_child(list, list_last, decl, GoField::None);
            if parser.cur().kind != GoLexKind::Rbrace && parser.eat_semi() == GoFlag::No {
                return Err(parser.err_here(GoSyntaxMsg(GO_ERR_STRUCT_FIELD_SEMI)));
            }
            parser
                .frames
                .push(GoParseFrame::Type(GoTypeFrame::StructFieldNext {
                    list,
                    last_child: next_list_last,
                    struct_node,
                }));
            Ok(())
        }
        GoTypeFrame::InterfaceElemNext { iface, last_child } => {
            step_interface_elem_next(parser, iface, last_child);
            Ok(())
        }
        GoTypeFrame::InterfaceElemAfter { iface, last_child } => {
            let elem = parser.pop_val()?;
            let next_last = parser.append_child(iface, last_child, elem, GoField::None);
            if parser.cur().kind != GoLexKind::Rbrace && parser.eat_semi() == GoFlag::No {
                return Err(parser.err_here(GoSyntaxMsg(GO_ERR_IFACE_ELEM_SEMI)));
            }
            parser
                .frames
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
        | GoTypeFrame::FinishGeneric { .. } => Err(parser.err_here(GoSyntaxMsg(GO_ERR_TYPE_FRAME))),
    }
}

/// Parse a full Go `_type` (allowing leading `(` parenthesized types).
pub(super) fn start_full_type(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    if parser.cur().kind == GoLexKind::Lparen {
        let lp = parser.bump();
        let saved_xnest = parser.xnest;
        parser.xnest = ExprNest(parser.xnest.0.saturating_add(1_i32));
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::FinishParen {
                start: lp.start,
                saved_xnest,
            }));
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::ParseType));
        return Ok(());
    }
    start_simple_type(parser)
}

/// Parse a Go `_simple_type` (all Go types other than top-level parenthesized types).
pub(super) fn start_simple_type(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let kind = parser.cur().kind;
    if kind == GoLexKind::Ident {
        start_named_or_generic_type(parser)
    } else if kind == GoLexKind::Mul {
        let star = parser.bump();
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::FinishPointer {
                start: star.start,
            }));
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::ParseType));
        Ok(())
    } else if kind == GoLexKind::Tilde {
        let tilde = parser.bump();
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::FinishNegated {
                start: tilde.start,
            }));
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::ParseType));
        Ok(())
    } else if kind == GoLexKind::Lbrack {
        start_slice_or_array_type(parser)
    } else if kind == GoLexKind::KwMap {
        let kw = parser.bump();
        parser.expect_kind(GoLexKind::Lbrack)?;
        let map = parser.alloc_node(GoNodeKind::MapType, kw.start, kw.end);
        let saved_xnest = parser.xnest;
        parser.xnest = ExprNest(parser.xnest.0.saturating_add(1_i32));
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::MapAfterKey {
                map,
                saved_xnest,
            }));
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::ParseType));
        Ok(())
    } else if kind == GoLexKind::KwChan {
        let kw = parser.bump();
        let ch_node = parser.alloc_node(GoNodeKind::ChannelType, kw.start, kw.end);
        if parser.cur().kind == GoLexKind::Arrow {
            parser.advance();
            parser.set_op(ch_node, GoTokenKind::Arrow);
        }
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::FinishValue {
                node: ch_node,
                last_child: GoDraftNodeId::NONE,
            }));
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::ParseType));
        Ok(())
    } else if kind == GoLexKind::Arrow {
        let arrow = parser.bump();
        parser.expect_kind(GoLexKind::KwChan)?;
        let ch_node = parser.alloc_node(GoNodeKind::ChannelType, arrow.start, arrow.end);
        parser.set_op(ch_node, GoTokenKind::Arrow);
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::FinishValue {
                node: ch_node,
                last_child: GoDraftNodeId::NONE,
            }));
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::ParseType));
        Ok(())
    } else if kind == GoLexKind::KwStruct {
        start_struct_type(parser)
    } else if kind == GoLexKind::KwInterface {
        start_interface_type(parser)
    } else if kind == GoLexKind::KwFunc {
        let kw = parser.bump();
        let fty = parser.alloc_node(GoNodeKind::FunctionType, kw.start, kw.end);
        parser
            .frames
            .push(GoParseFrame::Decl(GoDeclFrame::CallableAfterParams {
                callable: fty,
                last_child: GoDraftNodeId::NONE,
                body_rule: GoCallableBodyRule::Forbidden,
            }));
        parser
            .frames
            .push(GoParseFrame::Param(GoParamFrame::ParseParamList));
        Ok(())
    } else {
        Err(parser.err_here(GoSyntaxMsg(GO_ERR_TYPE)))
    }
}

/// Parse `TypeIdentifier`, `QualifiedType` (`pkg.T`), or `GenericType` (`T[A]`, `pkg.T[A]`).
pub(super) fn start_named_or_generic_type(
    parser: &mut GoParserState<'_, '_>,
) -> Result<(), ParseError> {
    let first = parser.expect(GoLexKind::Ident)?;
    let base = if parser.cur().kind == GoLexKind::Period {
        parser.advance();
        let member = parser.expect(GoLexKind::Ident)?;
        let qt = parser.alloc_node(GoNodeKind::QualifiedType, first.start, member.end);
        let pkg = parser.alloc_node(GoNodeKind::PackageIdentifier, first.start, first.end);
        let ty = parser.alloc_node(GoNodeKind::TypeIdentifier, member.start, member.end);
        let after_pkg = parser.append_child(qt, GoDraftNodeId::NONE, pkg, GoField::Package);
        parser.append_final_child(qt, after_pkg, ty, GoField::Name);
        qt
    } else {
        parser.alloc_node(GoNodeKind::TypeIdentifier, first.start, first.end)
    };
    if parser.cur().kind == GoLexKind::Lbrack {
        let base_start = parser.draft_start_or(base, first.start);
        let generic = parser.alloc_node(GoNodeKind::GenericType, base_start, base_start);
        parser.append_final_child(generic, GoDraftNodeId::NONE, base, GoField::Type);
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::FinishGeneric {
                generic,
                base,
            }));
        parser
            .frames
            .push(GoParseFrame::Param(GoParamFrame::ParseTypeArgs));
        return Ok(());
    }
    parser.values.push(base);
    Ok(())
}

/// Parse next `FieldDeclaration` inside `FieldDeclarationList`.
pub(super) fn step_struct_field_next(
    parser: &mut GoParserState<'_, '_>,
    list: GoDraftNodeId,
    last_child: GoDraftNodeId,
    struct_node: GoDraftNodeId,
) -> Result<(), ParseError> {
    parser.skip_asi_semis();
    while parser.cur().kind == GoLexKind::Semi {
        parser.advance();
        parser.skip_asi_semis();
    }
    if parser.cur().kind == GoLexKind::Rbrace {
        let rb = parser.bump();
        parser.set_end(list, rb.end);
        parser.set_end(struct_node, rb.end);
        parser.values.push(struct_node);
        return Ok(());
    }
    let start = parser.cur().start;
    let decl = parser.alloc_node(GoNodeKind::FieldDeclaration, start, start);
    if is_embedded_struct_field(parser) == GoFlag::Yes {
        if parser.cur().kind == GoLexKind::Mul {
            parser.advance();
        }
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::StructFieldFinish {
                decl,
                last_child: GoDraftNodeId::NONE,
                list,
                list_last: last_child,
                struct_node,
            }));
        return start_named_or_generic_type(parser);
    }
    let first = parser.expect(GoLexKind::Ident)?;
    let first_id = parser.alloc_node(GoNodeKind::FieldIdentifier, first.start, first.end);
    let mut decl_last = parser.append_child(decl, GoDraftNodeId::NONE, first_id, GoField::Name);
    while parser.cur().kind == GoLexKind::Comma {
        parser.advance();
        let next = parser.expect(GoLexKind::Ident)?;
        let next_id = parser.alloc_node(GoNodeKind::FieldIdentifier, next.start, next.end);
        decl_last = parser.append_child(decl, decl_last, next_id, GoField::Name);
    }
    parser
        .frames
        .push(GoParseFrame::Type(GoTypeFrame::StructFieldFinish {
            decl,
            last_child: decl_last,
            list,
            list_last: last_child,
            struct_node,
        }));
    parser
        .frames
        .push(GoParseFrame::Type(GoTypeFrame::ParseType));
    Ok(())
}

/// Parse next `MethodElem` or `TypeElem` inside `InterfaceType`.
pub(super) fn step_interface_elem_next(
    parser: &mut GoParserState<'_, '_>,
    iface: GoDraftNodeId,
    last_child: GoDraftNodeId,
) {
    parser.skip_asi_semis();
    while parser.cur().kind == GoLexKind::Semi {
        parser.advance();
        parser.skip_asi_semis();
    }
    if parser.cur().kind == GoLexKind::Rbrace {
        let rb = parser.bump();
        parser.set_end(iface, rb.end);
        parser.values.push(iface);
        return;
    }
    parser
        .frames
        .push(GoParseFrame::Type(GoTypeFrame::InterfaceElemAfter {
            iface,
            last_child,
        }));
    if parser.cur().kind == GoLexKind::Ident
        && parser.peek(GoTokPos(1_usize)).kind == GoLexKind::Lparen
    {
        let name_tok = parser.bump();
        let method = parser.alloc_node(GoNodeKind::MethodElem, name_tok.start, name_tok.end);
        let name = parser.alloc_node(GoNodeKind::FieldIdentifier, name_tok.start, name_tok.end);
        let last = parser.append_child(method, GoDraftNodeId::NONE, name, GoField::Name);
        parser
            .frames
            .push(GoParseFrame::Decl(GoDeclFrame::CallableAfterParams {
                callable: method,
                last_child: last,
                body_rule: GoCallableBodyRule::Forbidden,
            }));
        parser
            .frames
            .push(GoParseFrame::Param(GoParamFrame::ParseParamList));
        return;
    }
    parser
        .frames
        .push(GoParseFrame::Param(GoParamFrame::ParseTypeElem {
            kind: GoNodeKind::TypeElem,
        }));
}
