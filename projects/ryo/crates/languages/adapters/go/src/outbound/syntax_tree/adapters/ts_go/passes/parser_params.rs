//! Iterative Go 1.24 parameter-list, type-parameter-list, type-argument, and type-elem parsing steps.

use super::super::constants::NONE_NODE;
use super::super::types::{LexKind, LexToken};
use super::parser::GoParser;
use super::parser_frames::{ParamFrame, ParamStyle, ParseFrame, TypeFrame};
use super::parser_types;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use ryo_language::{ByteSpan, Flag};

/// Disambiguate `type T[P any] ...` (generic type parameters) vs `type T [N]E` (array/slice type).
pub(super) fn is_type_param_list_in_type_spec(parser: &GoParser<'_, '_>) -> Flag {
    if parser.cur().kind != LexKind::Lbrack {
        return Flag::Lowered;
    }
    if parser.peek(1_usize).kind != LexKind::Ident {
        return Flag::Lowered;
    }
    let second = parser.peek(2_usize).kind;
    if second == LexKind::Rbrack {
        return Flag::Lowered;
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
        return Flag::Raised;
    }
    let close_idx = parser.find_matching_delim(parser.pos);
    if parser
        .tokens
        .get(close_idx.saturating_add(1_usize))
        .is_some_and(|tok| tok.kind == LexKind::Assign)
    {
        return Flag::Raised;
    }
    if second == LexKind::Mul {
        let after_star = parser.peek(3_usize).kind;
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
            return Flag::Raised;
        }
        let mut depth = 0_usize;
        let mut idx = parser.pos.saturating_add(1_usize);
        while idx < close_idx {
            let Some(tok) = parser.tokens.get(idx) else {
                break;
            };
            if matches!(
                tok.kind,
                LexKind::Lparen | LexKind::Lbrack | LexKind::Lbrace
            ) {
                depth = depth.saturating_add(1_usize);
            } else if matches!(
                tok.kind,
                LexKind::Rparen | LexKind::Rbrack | LexKind::Rbrace
            ) {
                depth = depth.saturating_sub(1_usize);
            } else if depth == 0_usize && matches!(tok.kind, LexKind::Comma | LexKind::Or) {
                return Flag::Raised;
            } else {
                // Inner token.
            }
            idx = idx.saturating_add(1_usize);
        }
    }
    Flag::Lowered
}

/// Classify whether the `ParameterList` starting right after `(` uses named or unnamed parameters.
fn classify_param_list(parser: &GoParser<'_, '_>) -> ParamStyle {
    let mut offset = 0_usize;
    loop {
        if parser.peek(offset).kind != LexKind::Ident {
            return ParamStyle::Unnamed;
        }
        let after = parser.peek(offset.saturating_add(1_usize)).kind;
        if after == LexKind::Comma {
            if parser.peek(offset.saturating_add(2_usize)).kind == LexKind::Ident {
                offset = offset.saturating_add(2_usize);
                continue;
            }
            return ParamStyle::Unnamed;
        }
        if after == LexKind::Ellipsis {
            return ParamStyle::Named;
        }
        if after == LexKind::Lbrack {
            let close = parser
                .find_matching_delim(parser.pos.saturating_add(offset).saturating_add(1_usize));
            let after_brack = parser
                .tokens
                .get(close.saturating_add(1_usize))
                .map_or(LexKind::Eof, |tok| tok.kind);
            return if parser_types::starts_type(after_brack) == Flag::Raised {
                ParamStyle::Named
            } else {
                ParamStyle::Unnamed
            };
        }
        return if parser_types::starts_type(after) == Flag::Raised {
            ParamStyle::Named
        } else {
            ParamStyle::Unnamed
        };
    }
}

/// Dispatch one parameter/type-parameter/type-argument [`ParamFrame`] step.
pub(super) fn step(parser: &mut GoParser<'_, '_>, frame: ParamFrame) -> Result<(), ByteSpan> {
    match frame {
        ParamFrame::ParseParamList => ParamPass(parser).start_param_list(),
        ParamFrame::ParamNext {
            list,
            last_child,
            style,
            saved_xnest,
        } => ParamPass(parser).step_param_next(list, last_child, style, saved_xnest),
        ParamFrame::ParamAfterType {
            decl,
            mut last_child,
            list,
            mut list_last,
            style,
            saved_xnest,
        } => {
            let ty = parser.pop_val()?;
            parser.append_child(decl, &mut last_child, ty, Role::Type);
            parser.append_child(list, &mut list_last, decl, Role::None);
            if parser.cur().kind == LexKind::Comma {
                parser.pos = parser.pos.saturating_add(1_usize);
            } else if parser.cur().kind != LexKind::Rparen {
                return Err(parser.err_here());
            } else {
                // Closing `)` follows directly.
            }
            parser.frames.push(ParseFrame::Param(ParamFrame::ParamNext {
                list,
                last_child: list_last,
                style,
                saved_xnest,
            }));
            Ok(())
        }
        ParamFrame::ParseTypeParamList => ParamPass(parser).start_type_param_list(),
        ParamFrame::TypeParamNext {
            list,
            last_child,
            saved_xnest,
        } => ParamPass(parser).step_type_param_next(list, last_child, saved_xnest),
        ParamFrame::TypeParamAfterConstraint {
            decl,
            mut last_child,
            list,
            mut list_last,
            saved_xnest,
        } => {
            let constraint = parser.pop_val()?;
            parser.append_child(decl, &mut last_child, constraint, Role::Type);
            parser.append_child(list, &mut list_last, decl, Role::None);
            if parser.cur().kind == LexKind::Comma {
                parser.pos = parser.pos.saturating_add(1_usize);
            } else if parser.cur().kind != LexKind::Rbrack {
                return Err(parser.err_here());
            } else {
                // Closing `]` follows directly.
            }
            parser
                .frames
                .push(ParseFrame::Param(ParamFrame::TypeParamNext {
                    list,
                    last_child: list_last,
                    saved_xnest,
                }));
            Ok(())
        }
        ParamFrame::ParseTypeArgs
        | ParamFrame::TypeArgNext { .. }
        | ParamFrame::TypeArgAfter { .. }
        | ParamFrame::ParseTypeElem { .. }
        | ParamFrame::TypeElemAfterTerm { .. } => ParamPass(parser).step_type_arg_or_elem(frame),
    }
}

/// Stateful pass wrapper for `parser_params.rs` methods over [`GoParser`].
struct ParamPass<'a, 'src, 'buf>(&'a mut GoParser<'src, 'buf>);

impl ParamPass<'_, '_, '_> {
    /// Dispatch type-argument and `TypeElem`/`TypeConstraint` [`ParamFrame`] steps.
    fn step_type_arg_or_elem(&mut self, frame: ParamFrame) -> Result<(), ByteSpan> {
        match frame {
            ParamFrame::ParseTypeArgs => self.start_type_args(),
            ParamFrame::TypeArgNext {
                list,
                last_child,
                saved_xnest,
            } => {
                self.step_type_arg_next(list, last_child, saved_xnest);
                Ok(())
            }
            ParamFrame::TypeArgAfter {
                list,
                mut last_child,
                saved_xnest,
            } => {
                let arg = self.0.pop_val()?;
                self.0.append_child(list, &mut last_child, arg, Role::None);
                if self.0.cur().kind == LexKind::Comma {
                    self.0.pos = self.0.pos.saturating_add(1_usize);
                } else if self.0.cur().kind != LexKind::Rbrack {
                    return Err(self.0.err_here());
                } else {
                    // Closing `]` follows directly.
                }
                self.0
                    .frames
                    .push(ParseFrame::Param(ParamFrame::TypeArgNext {
                        list,
                        last_child,
                        saved_xnest,
                    }));
                Ok(())
            }
            ParamFrame::ParseTypeElem { kind } => {
                let start = self.0.cur().start;
                let elem = self.0.alloc_node(kind, start, start);
                self.0
                    .frames
                    .push(ParseFrame::Param(ParamFrame::TypeElemAfterTerm {
                        elem,
                        last_child: NONE_NODE,
                    }));
                self.0.frames.push(ParseFrame::Type(TypeFrame::ParseType));
                Ok(())
            }
            ParamFrame::TypeElemAfterTerm {
                elem,
                mut last_child,
            } => {
                let term = self.0.pop_val()?;
                self.0.append_child(elem, &mut last_child, term, Role::None);
                if self.0.cur().kind == LexKind::Or {
                    self.0.pos = self.0.pos.saturating_add(1_usize);
                    self.0
                        .frames
                        .push(ParseFrame::Param(ParamFrame::TypeElemAfterTerm {
                            elem,
                            last_child,
                        }));
                    self.0.frames.push(ParseFrame::Type(TypeFrame::ParseType));
                } else {
                    self.0.values.push(elem);
                }
                Ok(())
            }
            ParamFrame::ParseParamList
            | ParamFrame::ParamNext { .. }
            | ParamFrame::ParamAfterType { .. }
            | ParamFrame::ParseTypeParamList
            | ParamFrame::TypeParamNext { .. }
            | ParamFrame::TypeParamAfterConstraint { .. } => Err(self.0.err_here()),
        }
    }

    /// Start parsing `ParameterList` (`(...)`).
    fn start_param_list(&mut self) -> Result<(), ByteSpan> {
        let lp = self.0.expect(LexKind::Lparen)?;
        let list = self.0.alloc_node(Node::ParameterList, lp.start, lp.end);
        let saved_xnest = self.0.xnest;
        self.0.xnest = self.0.xnest.saturating_add(1_i32);
        if self.0.cur().kind == LexKind::Rparen {
            let rp = self.0.bump();
            self.0.xnest = saved_xnest;
            self.0.set_end(list, rp.end);
            self.0.values.push(list);
            return Ok(());
        }
        let style = classify_param_list(self.0);
        self.0.frames.push(ParseFrame::Param(ParamFrame::ParamNext {
            list,
            last_child: NONE_NODE,
            style,
            saved_xnest,
        }));
        Ok(())
    }

    /// Parse next `ParameterDeclaration` or `VariadicParameterDeclaration` inside `ParameterList`.
    fn step_param_next(
        &mut self,
        list: u32,
        last_child: u32,
        style: ParamStyle,
        saved_xnest: i32,
    ) -> Result<(), ByteSpan> {
        if self.0.cur().kind == LexKind::Rparen {
            let rp = self.0.bump();
            self.0.xnest = saved_xnest;
            self.0.set_end(list, rp.end);
            self.0.values.push(list);
            return Ok(());
        }
        let start = self.0.cur().start;
        if style == ParamStyle::Unnamed {
            let kind = if self.0.cur().kind == LexKind::Ellipsis {
                self.0.pos = self.0.pos.saturating_add(1_usize);
                Node::VariadicParameterDeclaration
            } else {
                Node::ParameterDeclaration
            };
            let decl = self.0.alloc_node(kind, start, start);
            self.0
                .frames
                .push(ParseFrame::Param(ParamFrame::ParamAfterType {
                    decl,
                    last_child: NONE_NODE,
                    list,
                    list_last: last_child,
                    style,
                    saved_xnest,
                }));
            self.0.frames.push(ParseFrame::Type(TypeFrame::ParseType));
            return Ok(());
        }
        let first: LexToken = self.0.expect(LexKind::Ident)?;
        let mut decl_last = NONE_NODE;
        if self.0.cur().kind == LexKind::Ellipsis {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            let decl =
                self.0
                    .alloc_node(Node::VariadicParameterDeclaration, first.start, first.end);
            let name = self.0.alloc_node(Node::Identifier, first.start, first.end);
            self.0.append_child(decl, &mut decl_last, name, Role::Name);
            self.0
                .frames
                .push(ParseFrame::Param(ParamFrame::ParamAfterType {
                    decl,
                    last_child: decl_last,
                    list,
                    list_last: last_child,
                    style,
                    saved_xnest,
                }));
            self.0.frames.push(ParseFrame::Type(TypeFrame::ParseType));
            return Ok(());
        }
        let decl = self
            .0
            .alloc_node(Node::ParameterDeclaration, first.start, first.end);
        let first_id = self.0.alloc_node(Node::Identifier, first.start, first.end);
        self.0
            .append_child(decl, &mut decl_last, first_id, Role::Name);
        while self.0.cur().kind == LexKind::Comma {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            let next = self.0.expect(LexKind::Ident)?;
            let next_id = self.0.alloc_node(Node::Identifier, next.start, next.end);
            self.0
                .append_child(decl, &mut decl_last, next_id, Role::Name);
        }
        self.0
            .frames
            .push(ParseFrame::Param(ParamFrame::ParamAfterType {
                decl,
                last_child: decl_last,
                list,
                list_last: last_child,
                style,
                saved_xnest,
            }));
        self.0.frames.push(ParseFrame::Type(TypeFrame::ParseType));
        Ok(())
    }

    /// Start parsing `TypeParameterList` (`[T any, U ~int]`).
    fn start_type_param_list(&mut self) -> Result<(), ByteSpan> {
        let lb = self.0.expect(LexKind::Lbrack)?;
        let list = self.0.alloc_node(Node::TypeParameterList, lb.start, lb.end);
        let saved_xnest = self.0.xnest;
        self.0.xnest = self.0.xnest.saturating_add(1_i32);
        if self.0.cur().kind == LexKind::Rbrack {
            return Err(self.0.err_here());
        }
        self.0
            .frames
            .push(ParseFrame::Param(ParamFrame::TypeParamNext {
                list,
                last_child: NONE_NODE,
                saved_xnest,
            }));
        Ok(())
    }

    /// Parse next `TypeParameterDeclaration` inside `TypeParameterList`.
    fn step_type_param_next(
        &mut self,
        list: u32,
        last_child: u32,
        saved_xnest: i32,
    ) -> Result<(), ByteSpan> {
        if self.0.cur().kind == LexKind::Rbrack {
            let rb = self.0.bump();
            self.0.xnest = saved_xnest;
            self.0.set_end(list, rb.end);
            self.0.values.push(list);
            return Ok(());
        }
        let first = self.0.expect(LexKind::Ident)?;
        let decl = self
            .0
            .alloc_node(Node::TypeParameterDeclaration, first.start, first.end);
        let mut decl_last = NONE_NODE;
        let first_id = self.0.alloc_node(Node::Identifier, first.start, first.end);
        self.0
            .append_child(decl, &mut decl_last, first_id, Role::Name);
        while self.0.cur().kind == LexKind::Comma {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            let next = self.0.expect(LexKind::Ident)?;
            let next_id = self.0.alloc_node(Node::Identifier, next.start, next.end);
            self.0
                .append_child(decl, &mut decl_last, next_id, Role::Name);
        }
        self.0
            .frames
            .push(ParseFrame::Param(ParamFrame::TypeParamAfterConstraint {
                decl,
                last_child: decl_last,
                list,
                list_last: last_child,
                saved_xnest,
            }));
        self.0
            .frames
            .push(ParseFrame::Param(ParamFrame::ParseTypeElem {
                kind: Node::TypeConstraint,
            }));
        Ok(())
    }

    /// Start parsing `TypeArguments` (`[T, U]`).
    fn start_type_args(&mut self) -> Result<(), ByteSpan> {
        let lb = self.0.expect(LexKind::Lbrack)?;
        let list = self.0.alloc_node(Node::TypeArguments, lb.start, lb.end);
        let saved_xnest = self.0.xnest;
        self.0.xnest = self.0.xnest.saturating_add(1_i32);
        if self.0.cur().kind == LexKind::Rbrack {
            return Err(self.0.err_here());
        }
        self.0
            .frames
            .push(ParseFrame::Param(ParamFrame::TypeArgNext {
                list,
                last_child: NONE_NODE,
                saved_xnest,
            }));
        Ok(())
    }

    /// Parse next `TypeElem` inside `TypeArguments`.
    fn step_type_arg_next(&mut self, list: u32, last_child: u32, saved_xnest: i32) {
        if self.0.cur().kind == LexKind::Rbrack {
            let rb = self.0.bump();
            self.0.xnest = saved_xnest;
            self.0.set_end(list, rb.end);
            self.0.values.push(list);
            return;
        }
        self.0
            .frames
            .push(ParseFrame::Param(ParamFrame::TypeArgAfter {
                list,
                last_child,
                saved_xnest,
            }));
        self.0
            .frames
            .push(ParseFrame::Param(ParamFrame::ParseTypeElem {
                kind: Node::TypeElem,
            }));
    }
}
