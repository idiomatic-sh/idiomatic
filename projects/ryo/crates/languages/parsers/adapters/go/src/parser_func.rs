//! Iterative Go 1.24 function, method, and callable signature/body parsing steps.

use crate::parser_frames::{
    GoCallableBodyRule, GoDeclFrame, GoParamFrame, GoParseFrame, GoStmtFrame, GoTypeFrame,
};
use crate::parser_state::GoParserState;
use crate::parser_types;
use crate::syntax::{GoField, GoFlag, GoNodeKind};
use crate::tokens::GoLexKind;
use ryo_parser::{NO_NODE, ParseError};

/// Start `FunctionDeclaration` or `MethodDeclaration`.
pub(crate) fn start_func_or_method(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let kw = parser.expect(GoLexKind::KwFunc)?;
    if parser.cur().kind == GoLexKind::Lparen {
        let func = parser.alloc_node(
            GoNodeKind::MethodDeclaration,
            u32::from(kw.start),
            u32::from(kw.end),
        );
        parser
            .frames
            .push(GoParseFrame::Decl(GoDeclFrame::MethodAfterReceiver {
                func,
            }));
        parser
            .frames
            .push(GoParseFrame::Param(GoParamFrame::ParseParamList));
        return Ok(());
    }
    let name_tok = parser.expect(GoLexKind::Ident)?;
    let func = parser.alloc_node(
        GoNodeKind::FunctionDeclaration,
        u32::from(kw.start),
        u32::from(name_tok.end),
    );
    let name = parser.alloc_node(
        GoNodeKind::Identifier,
        u32::from(name_tok.start),
        u32::from(name_tok.end),
    );
    let last = parser.append_child(func, NO_NODE, name, GoField::Name);
    if parser.cur().kind == GoLexKind::Lbrack {
        parser
            .frames
            .push(GoParseFrame::Decl(GoDeclFrame::FuncAfterTParams {
                func,
                last_child: last,
            }));
        parser
            .frames
            .push(GoParseFrame::Param(GoParamFrame::ParseTypeParamList));
        return Ok(());
    }
    parser
        .frames
        .push(GoParseFrame::Decl(GoDeclFrame::CallableAfterParams {
            callable: func,
            last_child: last,
            body_rule: GoCallableBodyRule::Optional,
        }));
    parser
        .frames
        .push(GoParseFrame::Param(GoParamFrame::ParseParamList));
    Ok(())
}

/// Dispatch callable continuation variants of [`GoDeclFrame`].
pub(crate) fn step_callable(
    parser: &mut GoParserState<'_, '_>,
    frame: GoDeclFrame,
) -> Result<(), ParseError> {
    match frame {
        GoDeclFrame::FuncAfterTParams { func, last_child } => {
            let tparams = parser.pop_val()?;
            let next_last = parser.append_child(func, last_child, tparams, GoField::TypeParameters);
            parser
                .frames
                .push(GoParseFrame::Decl(GoDeclFrame::CallableAfterParams {
                    callable: func,
                    last_child: next_last,
                    body_rule: GoCallableBodyRule::Optional,
                }));
            parser
                .frames
                .push(GoParseFrame::Param(GoParamFrame::ParseParamList));
            Ok(())
        }
        GoDeclFrame::MethodAfterReceiver { func } => {
            let recv = parser.pop_val()?;
            let last = parser.append_child(func, NO_NODE, recv, GoField::Receiver);
            let name_tok = parser.expect(GoLexKind::Ident)?;
            let name = parser.alloc_node(
                GoNodeKind::FieldIdentifier,
                u32::from(name_tok.start),
                u32::from(name_tok.end),
            );
            let next_last = parser.append_child(func, last, name, GoField::Name);
            parser
                .frames
                .push(GoParseFrame::Decl(GoDeclFrame::CallableAfterParams {
                    callable: func,
                    last_child: next_last,
                    body_rule: GoCallableBodyRule::Optional,
                }));
            parser
                .frames
                .push(GoParseFrame::Param(GoParamFrame::ParseParamList));
            Ok(())
        }
        GoDeclFrame::CallableAfterParams {
            callable,
            last_child,
            body_rule,
        } => {
            let params = parser.pop_val()?;
            let next_last = parser.append_child(callable, last_child, params, GoField::Parameters);
            parser.step_callable_result(callable, next_last, body_rule)
        }
        GoDeclFrame::CallableAfterResult {
            callable,
            last_child,
            body_rule,
        } => {
            let res = parser.pop_val()?;
            let next_last = parser.append_child(callable, last_child, res, GoField::Result);
            parser.step_callable_body(callable, next_last, body_rule)
        }
        GoDeclFrame::CallableFinishBody {
            callable,
            last_child,
        } => {
            let body = parser.pop_val()?;
            parser.append_final_child(callable, last_child, body, GoField::Body);
            parser.values.push(callable);
            Ok(())
        }
        GoDeclFrame::TopLevelNext { .. }
        | GoDeclFrame::TopLevelAfter { .. }
        | GoDeclFrame::GroupSpecNext { .. }
        | GoDeclFrame::GroupSpecAfter { .. }
        | GoDeclFrame::ConstSpecAfterType { .. }
        | GoDeclFrame::ValueSpecAfterExprList { .. }
        | GoDeclFrame::VarSpecAfterType { .. }
        | GoDeclFrame::TypeSpecAfterTParams { .. }
        | GoDeclFrame::TypeSpecFinish { .. } => Err(parser.err_here("unexpected callable frame")),
    }
}

/// Internal callable result and body steps implemented directly on [`GoParserState`].
trait GoCallableStep {
    /// Parse optional callable `result` (`ParameterList` or `_simple_type`) then body.
    fn step_callable_result(
        &mut self,
        callable: u32,
        last_child: u32,
        body_rule: GoCallableBodyRule,
    ) -> Result<(), ParseError>;
    /// Parse optional or required `{ ... }` body on a callable production.
    fn step_callable_body(
        &mut self,
        callable: u32,
        last_child: u32,
        body_rule: GoCallableBodyRule,
    ) -> Result<(), ParseError>;
}

impl GoCallableStep for GoParserState<'_, '_> {
    fn step_callable_result(
        &mut self,
        callable: u32,
        last_child: u32,
        body_rule: GoCallableBodyRule,
    ) -> Result<(), ParseError> {
        let next = self.cur().kind;
        if next == GoLexKind::Lparen {
            self.frames
                .push(GoParseFrame::Decl(GoDeclFrame::CallableAfterResult {
                    callable,
                    last_child,
                    body_rule,
                }));
            self.frames
                .push(GoParseFrame::Param(GoParamFrame::ParseParamList));
            return Ok(());
        }
        if parser_types::starts_simple_type(next) == GoFlag::Yes {
            self.frames
                .push(GoParseFrame::Decl(GoDeclFrame::CallableAfterResult {
                    callable,
                    last_child,
                    body_rule,
                }));
            self.frames
                .push(GoParseFrame::Type(GoTypeFrame::ParseSimpleType));
            return Ok(());
        }
        self.step_callable_body(callable, last_child, body_rule)
    }

    fn step_callable_body(
        &mut self,
        callable: u32,
        last_child: u32,
        body_rule: GoCallableBodyRule,
    ) -> Result<(), ParseError> {
        match body_rule {
            GoCallableBodyRule::Forbidden => {
                self.values.push(callable);
                Ok(())
            }
            GoCallableBodyRule::Optional => {
                if self.cur().kind == GoLexKind::Lbrace {
                    self.frames
                        .push(GoParseFrame::Decl(GoDeclFrame::CallableFinishBody {
                            callable,
                            last_child,
                        }));
                    self.frames
                        .push(GoParseFrame::Stmt(GoStmtFrame::ParseBlock));
                } else {
                    self.values.push(callable);
                }
                Ok(())
            }
            GoCallableBodyRule::Required => {
                if self.cur().kind != GoLexKind::Lbrace {
                    return Err(self.err_here("expected function literal body"));
                }
                self.frames
                    .push(GoParseFrame::Decl(GoDeclFrame::CallableFinishBody {
                        callable,
                        last_child,
                    }));
                self.frames
                    .push(GoParseFrame::Stmt(GoStmtFrame::ParseBlock));
                Ok(())
            }
        }
    }
}
