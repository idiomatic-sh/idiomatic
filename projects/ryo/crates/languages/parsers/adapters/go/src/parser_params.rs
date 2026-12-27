//! Iterative Go 1.24 parameter-list, type-parameter-list, type-argument, and type-elem parsing steps.

use crate::parser_frames::{GoParamFrame, GoParamStyle, GoParseFrame, GoTypeFrame};
use crate::parser_state::GoParserState;
use crate::parser_types;
use crate::syntax::{GoField, GoFlag, GoNodeKind};
use crate::tokens::{GoLexKind, GoLexToken};
use ryo_parser::{NO_NODE, ParseError};

/// Disambiguate `type T[P any] ...` (generic type parameters) vs `type T [N]E` (array/slice type).
pub(crate) fn is_type_param_list_in_type_spec(parser: &GoParserState<'_, '_>) -> GoFlag {
    if parser.cur().kind != GoLexKind::Lbrack {
        return GoFlag::No;
    }
    if parser.peek(1_usize).kind != GoLexKind::Ident {
        return GoFlag::No;
    }
    let second = parser.peek(2_usize).kind;
    if second == GoLexKind::Rbrack {
        return GoFlag::No;
    }
    if matches!(
        second,
        GoLexKind::Comma
            | GoLexKind::Ident
            | GoLexKind::Tilde
            | GoLexKind::KwStruct
            | GoLexKind::KwInterface
            | GoLexKind::KwMap
            | GoLexKind::KwFunc
            | GoLexKind::KwChan
            | GoLexKind::Arrow
            | GoLexKind::Lbrack
    ) {
        return GoFlag::Yes;
    }
    let close_idx = parser.find_matching_delim(parser.pos);
    if parser
        .tokens
        .get(close_idx.saturating_add(1_usize))
        .is_some_and(|tok| tok.kind == GoLexKind::Assign)
    {
        return GoFlag::Yes;
    }
    if second == GoLexKind::Mul {
        let after_star = parser.peek(3_usize).kind;
        if matches!(
            after_star,
            GoLexKind::Lbrack
                | GoLexKind::KwStruct
                | GoLexKind::KwInterface
                | GoLexKind::KwMap
                | GoLexKind::KwFunc
                | GoLexKind::KwChan
                | GoLexKind::Arrow
                | GoLexKind::Tilde
        ) {
            return GoFlag::Yes;
        }
        let mut idx = parser.pos.saturating_add(1_usize);
        while idx < close_idx {
            let Some(tok) = parser.tokens.get(idx) else {
                break;
            };
            #[cfg(test)]
            parser.note_lookahead_step();
            if matches!(tok.kind, GoLexKind::Comma | GoLexKind::Or) {
                return GoFlag::Yes;
            }
            if matches!(
                tok.kind,
                GoLexKind::Lparen | GoLexKind::Lbrack | GoLexKind::Lbrace
            ) {
                let paired = parser.find_matching_delim(idx);
                idx = paired.max(idx).saturating_add(1_usize);
            } else {
                idx = idx.saturating_add(1_usize);
            }
        }
    }
    GoFlag::No
}

/// Classify whether the `ParameterList` starting right after `(` uses named or unnamed parameters.
fn classify_param_list(parser: &GoParserState<'_, '_>) -> GoParamStyle {
    let mut offset = 0_usize;
    loop {
        if parser.peek(offset).kind != GoLexKind::Ident {
            return GoParamStyle::Unnamed;
        }
        let after = parser.peek(offset.saturating_add(1_usize)).kind;
        if after == GoLexKind::Comma {
            if parser.peek(offset.saturating_add(2_usize)).kind == GoLexKind::Ident {
                offset = offset.saturating_add(2_usize);
                continue;
            }
            return GoParamStyle::Unnamed;
        }
        if after == GoLexKind::Ellipsis {
            return GoParamStyle::Named;
        }
        if after == GoLexKind::Lbrack {
            let close = parser
                .find_matching_delim(parser.pos.saturating_add(offset).saturating_add(1_usize));
            let after_brack = parser.token_kind_at(close.saturating_add(1_usize));
            return if parser_types::starts_type(after_brack) == GoFlag::Yes {
                GoParamStyle::Named
            } else {
                GoParamStyle::Unnamed
            };
        }
        return if parser_types::starts_type(after) == GoFlag::Yes {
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
        GoParamFrame::ParseParamList => parser.start_param_list(),
        GoParamFrame::ParamNext {
            list,
            last_child,
            style,
            saved_xnest,
        } => parser.step_param_next(list, last_child, style, saved_xnest),
        GoParamFrame::ParamAfterType {
            decl,
            last_child,
            list,
            list_last,
            style,
            saved_xnest,
        } => {
            let ty = parser.pop_val()?;
            parser.append_final_child(decl, last_child, ty, GoField::Type);
            let next_list_last = parser.append_child(list, list_last, decl, GoField::None);
            if parser.cur().kind == GoLexKind::Comma {
                parser.pos = parser.pos.saturating_add(1_usize);
            } else if parser.cur().kind != GoLexKind::Rparen {
                return Err(
                    parser.err_here("expected comma or closing parenthesis in parameter list")
                );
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
        GoParamFrame::ParseTypeParamList => parser.start_type_param_list(),
        GoParamFrame::TypeParamNext {
            list,
            last_child,
            saved_xnest,
        } => parser.step_type_param_next(list, last_child, saved_xnest),
        GoParamFrame::TypeParamAfterConstraint {
            decl,
            last_child,
            list,
            list_last,
            saved_xnest,
        } => {
            let constraint = parser.pop_val()?;
            parser.append_final_child(decl, last_child, constraint, GoField::Type);
            let next_list_last = parser.append_child(list, list_last, decl, GoField::None);
            if parser.cur().kind == GoLexKind::Comma {
                parser.pos = parser.pos.saturating_add(1_usize);
            } else if parser.cur().kind != GoLexKind::Rbrack {
                return Err(
                    parser.err_here("expected comma or closing bracket in type parameter list")
                );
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
        | GoParamFrame::TypeElemAfterTerm { .. } => parser.step_type_arg_or_elem(frame),
    }
}

/// Internal parameter-parsing step operations implemented directly on [`GoParserState`].
trait GoParamStep {
    /// Dispatch type-argument and `TypeElem`/`TypeConstraint` [`GoParamFrame`] steps.
    fn step_type_arg_or_elem(&mut self, frame: GoParamFrame) -> Result<(), ParseError>;
    /// Start parsing `ParameterList` (`(...)`).
    fn start_param_list(&mut self) -> Result<(), ParseError>;
    /// Parse next `ParameterDeclaration` or `VariadicParameterDeclaration` inside `ParameterList`.
    fn step_param_next(
        &mut self,
        list: u32,
        last_child: u32,
        style: GoParamStyle,
        saved_xnest: i32,
    ) -> Result<(), ParseError>;
    /// Start parsing `TypeParameterList` (`[T any, U ~int]`).
    fn start_type_param_list(&mut self) -> Result<(), ParseError>;
    /// Parse next `TypeParameterDeclaration` inside `TypeParameterList`.
    fn step_type_param_next(
        &mut self,
        list: u32,
        last_child: u32,
        saved_xnest: i32,
    ) -> Result<(), ParseError>;
    /// Start parsing `TypeArguments` (`[T, U]`).
    fn start_type_args(&mut self) -> Result<(), ParseError>;
    /// Parse next `TypeElem` inside `TypeArguments`.
    fn step_type_arg_next(&mut self, list: u32, last_child: u32, saved_xnest: i32);
}

impl GoParamStep for GoParserState<'_, '_> {
    fn step_type_arg_or_elem(&mut self, frame: GoParamFrame) -> Result<(), ParseError> {
        match frame {
            GoParamFrame::ParseTypeArgs => self.start_type_args(),
            GoParamFrame::TypeArgNext {
                list,
                last_child,
                saved_xnest,
            } => {
                self.step_type_arg_next(list, last_child, saved_xnest);
                Ok(())
            }
            GoParamFrame::TypeArgAfter {
                list,
                last_child,
                saved_xnest,
            } => {
                let arg = self.pop_val()?;
                let next_last = self.append_child(list, last_child, arg, GoField::None);
                if self.cur().kind == GoLexKind::Comma {
                    self.pos = self.pos.saturating_add(1_usize);
                } else if self.cur().kind != GoLexKind::Rbrack {
                    return Err(
                        self.err_here("expected comma or closing bracket in type argument list")
                    );
                } else {
                    // Closing `]` follows directly.
                }
                self.frames
                    .push(GoParseFrame::Param(GoParamFrame::TypeArgNext {
                        list,
                        last_child: next_last,
                        saved_xnest,
                    }));
                Ok(())
            }
            GoParamFrame::ParseTypeElem { kind } => {
                let start = u32::from(self.cur().start);
                let elem = self.alloc_node(kind, start, start);
                self.frames
                    .push(GoParseFrame::Param(GoParamFrame::TypeElemAfterTerm {
                        elem,
                        last_child: NO_NODE,
                    }));
                self.frames.push(GoParseFrame::Type(GoTypeFrame::ParseType));
                Ok(())
            }
            GoParamFrame::TypeElemAfterTerm { elem, last_child } => {
                let term = self.pop_val()?;
                let next_last = self.append_child(elem, last_child, term, GoField::None);
                if self.cur().kind == GoLexKind::Or {
                    self.pos = self.pos.saturating_add(1_usize);
                    self.frames
                        .push(GoParseFrame::Param(GoParamFrame::TypeElemAfterTerm {
                            elem,
                            last_child: next_last,
                        }));
                    self.frames.push(GoParseFrame::Type(GoTypeFrame::ParseType));
                } else {
                    self.values.push(elem);
                }
                Ok(())
            }
            GoParamFrame::ParseParamList
            | GoParamFrame::ParamNext { .. }
            | GoParamFrame::ParamAfterType { .. }
            | GoParamFrame::ParseTypeParamList
            | GoParamFrame::TypeParamNext { .. }
            | GoParamFrame::TypeParamAfterConstraint { .. } => {
                Err(self.err_here("unexpected parameter frame"))
            }
        }
    }

    fn start_param_list(&mut self) -> Result<(), ParseError> {
        let lp = self.expect(GoLexKind::Lparen)?;
        let list = self.alloc_node(
            GoNodeKind::ParameterList,
            u32::from(lp.start),
            u32::from(lp.end),
        );
        let saved_xnest = self.xnest;
        self.xnest = self.xnest.saturating_add(1_i32);
        if self.cur().kind == GoLexKind::Rparen {
            let rp = self.bump();
            self.xnest = saved_xnest;
            self.set_end(list, u32::from(rp.end));
            self.values.push(list);
            return Ok(());
        }
        let style = classify_param_list(self);
        self.frames
            .push(GoParseFrame::Param(GoParamFrame::ParamNext {
                list,
                last_child: NO_NODE,
                style,
                saved_xnest,
            }));
        Ok(())
    }

    fn step_param_next(
        &mut self,
        list: u32,
        last_child: u32,
        style: GoParamStyle,
        saved_xnest: i32,
    ) -> Result<(), ParseError> {
        if self.cur().kind == GoLexKind::Rparen {
            let rp = self.bump();
            self.xnest = saved_xnest;
            self.set_end(list, u32::from(rp.end));
            self.values.push(list);
            return Ok(());
        }
        let start = u32::from(self.cur().start);
        if style == GoParamStyle::Unnamed {
            let kind = if self.cur().kind == GoLexKind::Ellipsis {
                self.pos = self.pos.saturating_add(1_usize);
                GoNodeKind::VariadicParameterDeclaration
            } else {
                GoNodeKind::ParameterDeclaration
            };
            let decl = self.alloc_node(kind, start, start);
            self.frames
                .push(GoParseFrame::Param(GoParamFrame::ParamAfterType {
                    decl,
                    last_child: NO_NODE,
                    list,
                    list_last: last_child,
                    style,
                    saved_xnest,
                }));
            self.frames.push(GoParseFrame::Type(GoTypeFrame::ParseType));
            return Ok(());
        }
        let first: GoLexToken = self.expect(GoLexKind::Ident)?;
        let first_start = u32::from(first.start);
        let first_end = u32::from(first.end);
        if self.cur().kind == GoLexKind::Ellipsis {
            self.pos = self.pos.saturating_add(1_usize);
            let decl = self.alloc_node(
                GoNodeKind::VariadicParameterDeclaration,
                first_start,
                first_end,
            );
            let name = self.alloc_node(GoNodeKind::Identifier, first_start, first_end);
            let decl_last = self.append_child(decl, NO_NODE, name, GoField::Name);
            self.frames
                .push(GoParseFrame::Param(GoParamFrame::ParamAfterType {
                    decl,
                    last_child: decl_last,
                    list,
                    list_last: last_child,
                    style,
                    saved_xnest,
                }));
            self.frames.push(GoParseFrame::Type(GoTypeFrame::ParseType));
            return Ok(());
        }
        let decl = self.alloc_node(GoNodeKind::ParameterDeclaration, first_start, first_end);
        let first_id = self.alloc_node(GoNodeKind::Identifier, first_start, first_end);
        let mut decl_last = self.append_child(decl, NO_NODE, first_id, GoField::Name);
        while self.cur().kind == GoLexKind::Comma {
            self.pos = self.pos.saturating_add(1_usize);
            let next = self.expect(GoLexKind::Ident)?;
            let next_id = self.alloc_node(
                GoNodeKind::Identifier,
                u32::from(next.start),
                u32::from(next.end),
            );
            decl_last = self.append_child(decl, decl_last, next_id, GoField::Name);
        }
        self.frames
            .push(GoParseFrame::Param(GoParamFrame::ParamAfterType {
                decl,
                last_child: decl_last,
                list,
                list_last: last_child,
                style,
                saved_xnest,
            }));
        self.frames.push(GoParseFrame::Type(GoTypeFrame::ParseType));
        Ok(())
    }

    fn start_type_param_list(&mut self) -> Result<(), ParseError> {
        let lb = self.expect(GoLexKind::Lbrack)?;
        let list = self.alloc_node(
            GoNodeKind::TypeParameterList,
            u32::from(lb.start),
            u32::from(lb.end),
        );
        let saved_xnest = self.xnest;
        self.xnest = self.xnest.saturating_add(1_i32);
        if self.cur().kind == GoLexKind::Rbrack {
            return Err(self.err_here("empty type parameter list"));
        }
        self.frames
            .push(GoParseFrame::Param(GoParamFrame::TypeParamNext {
                list,
                last_child: NO_NODE,
                saved_xnest,
            }));
        Ok(())
    }

    fn step_type_param_next(
        &mut self,
        list: u32,
        last_child: u32,
        saved_xnest: i32,
    ) -> Result<(), ParseError> {
        if self.cur().kind == GoLexKind::Rbrack {
            let rb = self.bump();
            self.xnest = saved_xnest;
            self.set_end(list, u32::from(rb.end));
            self.values.push(list);
            return Ok(());
        }
        let first = self.expect(GoLexKind::Ident)?;
        let decl = self.alloc_node(
            GoNodeKind::TypeParameterDeclaration,
            u32::from(first.start),
            u32::from(first.end),
        );
        let first_id = self.alloc_node(
            GoNodeKind::Identifier,
            u32::from(first.start),
            u32::from(first.end),
        );
        let mut decl_last = self.append_child(decl, NO_NODE, first_id, GoField::Name);
        while self.cur().kind == GoLexKind::Comma {
            self.pos = self.pos.saturating_add(1_usize);
            let next = self.expect(GoLexKind::Ident)?;
            let next_id = self.alloc_node(
                GoNodeKind::Identifier,
                u32::from(next.start),
                u32::from(next.end),
            );
            decl_last = self.append_child(decl, decl_last, next_id, GoField::Name);
        }
        self.frames.push(GoParseFrame::Param(
            GoParamFrame::TypeParamAfterConstraint {
                decl,
                last_child: decl_last,
                list,
                list_last: last_child,
                saved_xnest,
            },
        ));
        self.frames
            .push(GoParseFrame::Param(GoParamFrame::ParseTypeElem {
                kind: GoNodeKind::TypeConstraint,
            }));
        Ok(())
    }

    fn start_type_args(&mut self) -> Result<(), ParseError> {
        let lb = self.expect(GoLexKind::Lbrack)?;
        let list = self.alloc_node(
            GoNodeKind::TypeArguments,
            u32::from(lb.start),
            u32::from(lb.end),
        );
        let saved_xnest = self.xnest;
        self.xnest = self.xnest.saturating_add(1_i32);
        if self.cur().kind == GoLexKind::Rbrack {
            return Err(self.err_here("empty type argument list"));
        }
        self.frames
            .push(GoParseFrame::Param(GoParamFrame::TypeArgNext {
                list,
                last_child: NO_NODE,
                saved_xnest,
            }));
        Ok(())
    }

    fn step_type_arg_next(&mut self, list: u32, last_child: u32, saved_xnest: i32) {
        if self.cur().kind == GoLexKind::Rbrack {
            let rb = self.bump();
            self.xnest = saved_xnest;
            self.set_end(list, u32::from(rb.end));
            self.values.push(list);
            return;
        }
        self.frames
            .push(GoParseFrame::Param(GoParamFrame::TypeArgAfter {
                list,
                last_child,
                saved_xnest,
            }));
        self.frames
            .push(GoParseFrame::Param(GoParamFrame::ParseTypeElem {
                kind: GoNodeKind::TypeElem,
            }));
    }
}
