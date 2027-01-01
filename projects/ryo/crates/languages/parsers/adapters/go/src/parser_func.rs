//! Iterative Go 1.24 function, method, and callable signature/body parsing steps.

use crate::constants::{GO_ERR_CALLABLE_FRAME, GO_ERR_FUNC_LIT_BODY};
use crate::parser_frames::{
    GoCallableBodyRule, GoDeclFrame, GoParamFrame, GoParseFrame, GoTypeFrame,
};
use crate::parser_state::GoParserState;
use crate::parser_stmt_frames::GoStmtFrame;
use crate::parser_types;
use crate::schema::{GoDraftNodeId, GoSyntaxMsg};
use crate::syntax::{Field, LexFlag, NodeKind};
use crate::tokens::LexKind;
use ryo_parser::tree::errors::ParseError;

/// Start `FunctionDeclaration` or `MethodDeclaration`.
pub(crate) fn start_func_or_method(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let kw = parser.expect(LexKind::KwFunc)?;
    if parser.cur().kind == LexKind::Lparen {
        let func = parser.alloc_node(NodeKind::MethodDeclaration, kw.start, kw.end);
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
    let name_tok = parser.expect(LexKind::Ident)?;
    let func = parser.alloc_node(NodeKind::FunctionDeclaration, kw.start, name_tok.end);
    let name = parser.alloc_node(NodeKind::Identifier, name_tok.start, name_tok.end);
    let last = parser.append_child(func, GoDraftNodeId::NONE, name, Field::Name);
    if parser.cur().kind == LexKind::Lbrack {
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
            let next_last = parser.append_child(func, last_child, tparams, Field::TypeParameters);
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
            let last = parser.append_child(func, GoDraftNodeId::NONE, recv, Field::Receiver);
            let name_tok = parser.expect(LexKind::Ident)?;
            let name = parser.alloc_node(NodeKind::FieldIdentifier, name_tok.start, name_tok.end);
            let next_last = parser.append_child(func, last, name, Field::Name);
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
            let next_last = parser.append_child(callable, last_child, params, Field::Parameters);
            step_callable_result(parser, callable, next_last, body_rule)
        }
        GoDeclFrame::CallableAfterResult {
            callable,
            last_child,
            body_rule,
        } => {
            let res = parser.pop_val()?;
            let next_last = parser.append_child(callable, last_child, res, Field::Result);
            step_callable_body(parser, callable, next_last, body_rule)
        }
        GoDeclFrame::CallableFinishBody {
            callable,
            last_child,
        } => {
            let body = parser.pop_val()?;
            parser.append_final_child(callable, last_child, body, Field::Body);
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
        | GoDeclFrame::TypeSpecFinish { .. } => {
            Err(parser.err_here(GoSyntaxMsg(GO_ERR_CALLABLE_FRAME)))
        }
    }
}

/// Parse optional callable `result` (`ParameterList` or `_simple_type`) then body.
pub(super) fn step_callable_result(
    parser: &mut GoParserState<'_, '_>,
    callable: GoDraftNodeId,
    last_child: GoDraftNodeId,
    body_rule: GoCallableBodyRule,
) -> Result<(), ParseError> {
    let next = parser.cur().kind;
    if next == LexKind::Lparen {
        parser
            .frames
            .push(GoParseFrame::Decl(GoDeclFrame::CallableAfterResult {
                callable,
                last_child,
                body_rule,
            }));
        parser
            .frames
            .push(GoParseFrame::Param(GoParamFrame::ParseParamList));
        return Ok(());
    }
    if parser_types::starts_simple_type(next) == LexFlag::Yes {
        parser
            .frames
            .push(GoParseFrame::Decl(GoDeclFrame::CallableAfterResult {
                callable,
                last_child,
                body_rule,
            }));
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::ParseSimpleType));
        return Ok(());
    }
    step_callable_body(parser, callable, last_child, body_rule)
}

/// Parse optional or required `{ ... }` body on a callable production.
pub(super) fn step_callable_body(
    parser: &mut GoParserState<'_, '_>,
    callable: GoDraftNodeId,
    last_child: GoDraftNodeId,
    body_rule: GoCallableBodyRule,
) -> Result<(), ParseError> {
    match body_rule {
        GoCallableBodyRule::Forbidden => {
            parser.values.push(callable);
            Ok(())
        }
        GoCallableBodyRule::Optional => {
            if parser.cur().kind == LexKind::Lbrace {
                parser
                    .frames
                    .push(GoParseFrame::Decl(GoDeclFrame::CallableFinishBody {
                        callable,
                        last_child,
                    }));
                parser
                    .frames
                    .push(GoParseFrame::Stmt(GoStmtFrame::ParseBlock));
            } else {
                parser.values.push(callable);
            }
            Ok(())
        }
        GoCallableBodyRule::Required => {
            if parser.cur().kind != LexKind::Lbrace {
                return Err(parser.err_here(GoSyntaxMsg(GO_ERR_FUNC_LIT_BODY)));
            }
            parser
                .frames
                .push(GoParseFrame::Decl(GoDeclFrame::CallableFinishBody {
                    callable,
                    last_child,
                }));
            parser
                .frames
                .push(GoParseFrame::Stmt(GoStmtFrame::ParseBlock));
            Ok(())
        }
    }
}
