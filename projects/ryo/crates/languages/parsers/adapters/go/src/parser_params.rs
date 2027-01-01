//! Iterative Go 1.24 parameter-list, type-parameter-list, type-argument, and type-elem parsing steps.

use crate::constants::{
    GO_ERR_EMPTY_TARGS, GO_ERR_EMPTY_TPARAMS, GO_ERR_PARAM_CLOSE, GO_ERR_PARAM_FRAME,
    GO_ERR_TARG_CLOSE, GO_ERR_TPARAM_CLOSE,
};
use crate::parser_frames::{GoParamFrame, GoParamStyle, GoParseFrame, GoTypeFrame};
use crate::parser_state::GoParserState;
use crate::parser_types;
use crate::schema::{ExprNest, GoDraftNodeId, GoSyntaxMsg, GoTokPos};
use crate::syntax::{Field, LexFlag, NodeKind};
use crate::tokens::{LexKind, LexToken};
use ryo_parser::tree::errors::ParseError;

/// Disambiguate `type T[P any] ...` (generic type parameters) vs `type T [N]E` (array/slice type).
pub(crate) fn is_type_param_list_in_type_spec(parser: &mut GoParserState<'_, '_>) -> LexFlag {
    if parser.cur().kind != LexKind::Lbrack {
        return LexFlag::No;
    }
    if parser.peek(GoTokPos(1_usize)).kind != LexKind::Ident {
        return LexFlag::No;
    }
    let second = parser.peek(GoTokPos(2_usize)).kind;
    if second == LexKind::Rbrack {
        return LexFlag::No;
    }
    if matches!(
        second,
        LexKind::Comma
            | LexKind::Ident
            | LexKind::Tilde
            | LexKind::KwStruct
            | LexKind::KwInterface
            | LexKind::KwMap
            | LexKind::KwFunc
            | LexKind::KwChan
            | LexKind::Arrow
            | LexKind::Lbrack
    ) {
        return LexFlag::Yes;
    }
    let close_idx = parser.find_matching_delim(parser.pos);
    if parser
        .tokens
        .get(close_idx.add_one().0)
        .is_some_and(|tok| tok.kind == LexKind::Assign)
    {
        return LexFlag::Yes;
    }
    if second == LexKind::Mul {
        let after_star = parser.peek(GoTokPos(3_usize)).kind;
        if matches!(
            after_star,
            LexKind::Lbrack
                | LexKind::KwStruct
                | LexKind::KwInterface
                | LexKind::KwMap
                | LexKind::KwFunc
                | LexKind::KwChan
                | LexKind::Arrow
                | LexKind::Tilde
        ) {
            return LexFlag::Yes;
        }
        let mut idx = parser.pos.add_one();
        while idx.0 < close_idx.0 {
            let Some(tok) = parser.tokens.get(idx.0) else {
                break;
            };
            #[cfg(test)]
            parser.note_lookahead_step();
            if matches!(tok.kind, LexKind::Comma | LexKind::Or) {
                return LexFlag::Yes;
            }
            if matches!(
                tok.kind,
                LexKind::Lparen | LexKind::Lbrack | LexKind::Lbrace
            ) {
                let paired = parser.find_matching_delim(idx);
                idx = GoTokPos(paired.0.max(idx.0)).add_one();
            } else {
                idx = idx.add_one();
            }
        }
    }
    LexFlag::No
}

/// Classify whether the `ParameterList` starting right after `(` uses named or unnamed parameters.
pub(super) fn classify_param_list(parser: &mut GoParserState<'_, '_>) -> GoParamStyle {
    let mut offset = GoTokPos::ZERO;
    loop {
        if parser.peek(offset).kind != LexKind::Ident {
            return GoParamStyle::Unnamed;
        }
        let after = parser.peek(offset.add_one()).kind;
        if after == LexKind::Comma {
            if parser.peek(offset.add_two()).kind == LexKind::Ident {
                offset = offset.add_two();
                continue;
            }
            return GoParamStyle::Unnamed;
        }
        if after == LexKind::Ellipsis {
            return GoParamStyle::Named;
        }
        if after == LexKind::Lbrack {
            let close = parser.find_matching_delim(parser.pos.add(offset).add_one());
            let after_brack = parser.token_kind_at(close.add_one());
            return if parser_types::starts_type(after_brack) == LexFlag::Yes {
                GoParamStyle::Named
            } else {
                GoParamStyle::Unnamed
            };
        }
        return if parser_types::starts_type(after) == LexFlag::Yes {
            GoParamStyle::Named
        } else {
            GoParamStyle::Unnamed
        };
    }
}

/// Dispatch one parameter/type-parameter/type-argument [`GoParamFrame`] step.
pub(crate) fn step(
    parser: &mut GoParserState<'_, '_>,
    frame: GoParamFrame,
) -> Result<(), ParseError> {
    match frame {
        GoParamFrame::ParseParamList => start_param_list(parser),
        GoParamFrame::ParamNext {
            list,
            last_child,
            style,
            saved_xnest,
        } => step_param_next(parser, list, last_child, style, saved_xnest),
        GoParamFrame::ParamAfterType {
            decl,
            last_child,
            list,
            list_last,
            style,
            saved_xnest,
        } => {
            let ty = parser.pop_val()?;
            parser.append_final_child(decl, last_child, ty, Field::Type);
            let next_list_last = parser.append_child(list, list_last, decl, Field::None);
            if parser.cur().kind == LexKind::Comma {
                parser.advance();
            } else if parser.cur().kind != LexKind::Rparen {
                return Err(parser.err_here(GoSyntaxMsg(GO_ERR_PARAM_CLOSE)));
            } else {
                // Closing `)` follows directly.
            }
            parser
                .frames
                .push(GoParseFrame::Param(GoParamFrame::ParamNext {
                    list,
                    last_child: next_list_last,
                    style,
                    saved_xnest,
                }));
            Ok(())
        }
        GoParamFrame::ParseTypeParamList => start_type_param_list(parser),
        GoParamFrame::TypeParamNext {
            list,
            last_child,
            saved_xnest,
        } => step_type_param_next(parser, list, last_child, saved_xnest),
        GoParamFrame::TypeParamAfterConstraint {
            decl,
            last_child,
            list,
            list_last,
            saved_xnest,
        } => {
            let constraint = parser.pop_val()?;
            parser.append_final_child(decl, last_child, constraint, Field::Type);
            let next_list_last = parser.append_child(list, list_last, decl, Field::None);
            if parser.cur().kind == LexKind::Comma {
                parser.advance();
            } else if parser.cur().kind != LexKind::Rbrack {
                return Err(parser.err_here(GoSyntaxMsg(GO_ERR_TPARAM_CLOSE)));
            } else {
                // Closing `]` follows directly.
            }
            parser
                .frames
                .push(GoParseFrame::Param(GoParamFrame::TypeParamNext {
                    list,
                    last_child: next_list_last,
                    saved_xnest,
                }));
            Ok(())
        }
        GoParamFrame::ParseTypeArgs
        | GoParamFrame::TypeArgNext { .. }
        | GoParamFrame::TypeArgAfter { .. }
        | GoParamFrame::ParseTypeElem { .. }
        | GoParamFrame::TypeElemAfterTerm { .. } => step_type_arg_or_elem(parser, frame),
    }
}

/// Dispatch type-argument and `TypeElem`/`TypeConstraint` [`GoParamFrame`] steps.
pub(super) fn step_type_arg_or_elem(
    parser: &mut GoParserState<'_, '_>,
    frame: GoParamFrame,
) -> Result<(), ParseError> {
    match frame {
        GoParamFrame::ParseTypeArgs => start_type_args(parser),
        GoParamFrame::TypeArgNext {
            list,
            last_child,
            saved_xnest,
        } => {
            step_type_arg_next(parser, list, last_child, saved_xnest);
            Ok(())
        }
        GoParamFrame::TypeArgAfter {
            list,
            last_child,
            saved_xnest,
        } => {
            let arg = parser.pop_val()?;
            let next_last = parser.append_child(list, last_child, arg, Field::None);
            if parser.cur().kind == LexKind::Comma {
                parser.advance();
            } else if parser.cur().kind != LexKind::Rbrack {
                return Err(parser.err_here(GoSyntaxMsg(GO_ERR_TARG_CLOSE)));
            } else {
                // Closing `]` follows directly.
            }
            parser
                .frames
                .push(GoParseFrame::Param(GoParamFrame::TypeArgNext {
                    list,
                    last_child: next_last,
                    saved_xnest,
                }));
            Ok(())
        }
        GoParamFrame::ParseTypeElem { kind } => {
            let start = parser.cur().start;
            let elem = parser.alloc_node(kind, start, start);
            parser
                .frames
                .push(GoParseFrame::Param(GoParamFrame::TypeElemAfterTerm {
                    elem,
                    last_child: GoDraftNodeId::NONE,
                }));
            parser
                .frames
                .push(GoParseFrame::Type(GoTypeFrame::ParseType));
            Ok(())
        }
        GoParamFrame::TypeElemAfterTerm { elem, last_child } => {
            let term = parser.pop_val()?;
            let next_last = parser.append_child(elem, last_child, term, Field::None);
            if parser.cur().kind == LexKind::Or {
                parser.advance();
                parser
                    .frames
                    .push(GoParseFrame::Param(GoParamFrame::TypeElemAfterTerm {
                        elem,
                        last_child: next_last,
                    }));
                parser
                    .frames
                    .push(GoParseFrame::Type(GoTypeFrame::ParseType));
            } else {
                parser.values.push(elem);
            }
            Ok(())
        }
        GoParamFrame::ParseParamList
        | GoParamFrame::ParamNext { .. }
        | GoParamFrame::ParamAfterType { .. }
        | GoParamFrame::ParseTypeParamList
        | GoParamFrame::TypeParamNext { .. }
        | GoParamFrame::TypeParamAfterConstraint { .. } => {
            Err(parser.err_here(GoSyntaxMsg(GO_ERR_PARAM_FRAME)))
        }
    }
}

/// Start parsing `ParameterList` (`(...)`).
pub(super) fn start_param_list(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let lp = parser.expect(LexKind::Lparen)?;
    let list = parser.alloc_node(NodeKind::ParameterList, lp.start, lp.end);
    let saved_xnest = parser.xnest;
    parser.xnest = ExprNest(parser.xnest.0.saturating_add(1_i32));
    if parser.cur().kind == LexKind::Rparen {
        let rp = parser.bump();
        parser.xnest = saved_xnest;
        parser.set_end(list, rp.end);
        parser.values.push(list);
        return Ok(());
    }
    let style = classify_param_list(parser);
    parser
        .frames
        .push(GoParseFrame::Param(GoParamFrame::ParamNext {
            list,
            last_child: GoDraftNodeId::NONE,
            style,
            saved_xnest,
        }));
    Ok(())
}

/// Parse next `ParameterDeclaration` or `VariadicParameterDeclaration` inside `ParameterList`.
pub(super) fn step_param_next(
    parser: &mut GoParserState<'_, '_>,
    list: GoDraftNodeId,
    last_child: GoDraftNodeId,
    style: GoParamStyle,
    saved_xnest: ExprNest,
) -> Result<(), ParseError> {
    if parser.cur().kind == LexKind::Rparen {
        let rp = parser.bump();
        parser.xnest = saved_xnest;
        parser.set_end(list, rp.end);
        parser.values.push(list);
        return Ok(());
    }
    let start = parser.cur().start;
    if style == GoParamStyle::Unnamed {
        let kind = if parser.cur().kind == LexKind::Ellipsis {
            parser.advance();
            NodeKind::VariadicParameterDeclaration
        } else {
            NodeKind::ParameterDeclaration
        };
        let decl = parser.alloc_node(kind, start, start);
        parser
            .frames
            .push(GoParseFrame::Param(GoParamFrame::ParamAfterType {
                decl,
                last_child: GoDraftNodeId::NONE,
                list,
                list_last: last_child,
                style,
                saved_xnest,
            }));
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::ParseType));
        return Ok(());
    }
    let first: LexToken = parser.expect(LexKind::Ident)?;
    if parser.cur().kind == LexKind::Ellipsis {
        parser.advance();
        let decl = parser.alloc_node(
            NodeKind::VariadicParameterDeclaration,
            first.start,
            first.end,
        );
        let name = parser.alloc_node(NodeKind::Identifier, first.start, first.end);
        let decl_last = parser.append_child(decl, GoDraftNodeId::NONE, name, Field::Name);
        parser
            .frames
            .push(GoParseFrame::Param(GoParamFrame::ParamAfterType {
                decl,
                last_child: decl_last,
                list,
                list_last: last_child,
                style,
                saved_xnest,
            }));
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::ParseType));
        return Ok(());
    }
    let decl = parser.alloc_node(NodeKind::ParameterDeclaration, first.start, first.end);
    let first_id = parser.alloc_node(NodeKind::Identifier, first.start, first.end);
    let mut decl_last = parser.append_child(decl, GoDraftNodeId::NONE, first_id, Field::Name);
    while parser.cur().kind == LexKind::Comma {
        parser.advance();
        let next = parser.expect(LexKind::Ident)?;
        let next_id = parser.alloc_node(NodeKind::Identifier, next.start, next.end);
        decl_last = parser.append_child(decl, decl_last, next_id, Field::Name);
    }
    parser
        .frames
        .push(GoParseFrame::Param(GoParamFrame::ParamAfterType {
            decl,
            last_child: decl_last,
            list,
            list_last: last_child,
            style,
            saved_xnest,
        }));
    parser
        .frames
        .push(GoParseFrame::Type(GoTypeFrame::ParseType));
    Ok(())
}

/// Start parsing `TypeParameterList` (`[T any, U ~int]`).
pub(super) fn start_type_param_list(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let lb = parser.expect(LexKind::Lbrack)?;
    let list = parser.alloc_node(NodeKind::TypeParameterList, lb.start, lb.end);
    let saved_xnest = parser.xnest;
    parser.xnest = ExprNest(parser.xnest.0.saturating_add(1_i32));
    if parser.cur().kind == LexKind::Rbrack {
        return Err(parser.err_here(GoSyntaxMsg(GO_ERR_EMPTY_TPARAMS)));
    }
    parser
        .frames
        .push(GoParseFrame::Param(GoParamFrame::TypeParamNext {
            list,
            last_child: GoDraftNodeId::NONE,
            saved_xnest,
        }));
    Ok(())
}

/// Parse next `TypeParameterDeclaration` inside `TypeParameterList`.
pub(super) fn step_type_param_next(
    parser: &mut GoParserState<'_, '_>,
    list: GoDraftNodeId,
    last_child: GoDraftNodeId,
    saved_xnest: ExprNest,
) -> Result<(), ParseError> {
    if parser.cur().kind == LexKind::Rbrack {
        let rb = parser.bump();
        parser.xnest = saved_xnest;
        parser.set_end(list, rb.end);
        parser.values.push(list);
        return Ok(());
    }
    let first = parser.expect(LexKind::Ident)?;
    let decl = parser.alloc_node(NodeKind::TypeParameterDeclaration, first.start, first.end);
    let first_id = parser.alloc_node(NodeKind::Identifier, first.start, first.end);
    let mut decl_last = parser.append_child(decl, GoDraftNodeId::NONE, first_id, Field::Name);
    while parser.cur().kind == LexKind::Comma {
        parser.advance();
        let next = parser.expect(LexKind::Ident)?;
        let next_id = parser.alloc_node(NodeKind::Identifier, next.start, next.end);
        decl_last = parser.append_child(decl, decl_last, next_id, Field::Name);
    }
    parser.frames.push(GoParseFrame::Param(
        GoParamFrame::TypeParamAfterConstraint {
            decl,
            last_child: decl_last,
            list,
            list_last: last_child,
            saved_xnest,
        },
    ));
    parser
        .frames
        .push(GoParseFrame::Param(GoParamFrame::ParseTypeElem {
            kind: NodeKind::TypeConstraint,
        }));
    Ok(())
}

/// Start parsing `TypeArguments` (`[T, U]`).
pub(super) fn start_type_args(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let lb = parser.expect(LexKind::Lbrack)?;
    let list = parser.alloc_node(NodeKind::TypeArguments, lb.start, lb.end);
    let saved_xnest = parser.xnest;
    parser.xnest = ExprNest(parser.xnest.0.saturating_add(1_i32));
    if parser.cur().kind == LexKind::Rbrack {
        return Err(parser.err_here(GoSyntaxMsg(GO_ERR_EMPTY_TARGS)));
    }
    parser
        .frames
        .push(GoParseFrame::Param(GoParamFrame::TypeArgNext {
            list,
            last_child: GoDraftNodeId::NONE,
            saved_xnest,
        }));
    Ok(())
}

/// Parse next `TypeElem` inside `TypeArguments`.
pub(super) fn step_type_arg_next(
    parser: &mut GoParserState<'_, '_>,
    list: GoDraftNodeId,
    last_child: GoDraftNodeId,
    saved_xnest: ExprNest,
) {
    if parser.cur().kind == LexKind::Rbrack {
        let rb = parser.bump();
        parser.xnest = saved_xnest;
        parser.set_end(list, rb.end);
        parser.values.push(list);
        return;
    }
    parser
        .frames
        .push(GoParseFrame::Param(GoParamFrame::TypeArgAfter {
            list,
            last_child,
            saved_xnest,
        }));
    parser
        .frames
        .push(GoParseFrame::Param(GoParamFrame::ParseTypeElem {
            kind: NodeKind::TypeElem,
        }));
}
