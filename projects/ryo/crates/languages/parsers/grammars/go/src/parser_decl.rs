//! Iterative Go 1.24 top-level, package, import, const, var, and type declaration parsing steps.

use crate::constants::{
    GO_ERR_DECL_KEYWORD, GO_ERR_DECL_SPEC_FRAME, GO_ERR_GROUPED_DECL_SEMI, GO_ERR_IMPORT_PATH,
    GO_ERR_PACKAGE_CLAUSE, GO_ERR_TOP_DECL, GO_ERR_TOP_DECL_SEMI, GO_IDENT_BLANK,
};
use crate::parser_frames::{
    GoDeclFrame, GoGroupDeclKind, GoParamFrame, GoParseFrame, GoTopLevelPhase, GoTypeFrame,
};
use crate::parser_func;
use crate::parser_params;
use crate::parser_state::GoParserState;
use crate::parser_stmt_frames::{GoExprFrame, GoStmtFrame};
use crate::parser_types;
use crate::schema::{GoDraftNodeId, GoSyntaxMsg};
use crate::syntax::{GoField, GoFlag, GoNodeKind};
use crate::tokens::{GoLexKind, GoTokenKind};
use ryo_parser::{NodeIndex, ParseError};

/// Start parsing a `const`, `var`, or `type` declaration.
pub(crate) fn start_decl(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let kind = parser.cur().kind;
    if kind == GoLexKind::KwConst {
        start_const_decl(parser)
    } else if kind == GoLexKind::KwVar {
        start_var_decl(parser)
    } else if kind == GoLexKind::KwType {
        start_type_decl(parser)
    } else {
        Err(parser.err_here(GoSyntaxMsg(GO_ERR_DECL_KEYWORD)))
    }
}

/// Dispatch one top-level or declaration [`GoDeclFrame`] step.
pub(crate) fn step(
    parser: &mut GoParserState<'_, '_>,
    frame: GoDeclFrame,
) -> Result<(), ParseError> {
    match frame {
        GoDeclFrame::TopLevelNext {
            root,
            last_child,
            phase,
        } => step_top_level(parser, root, last_child, phase),
        GoDeclFrame::TopLevelAfter {
            root,
            last_child,
            next_phase,
        } => {
            let item = parser.pop_val()?;
            let next_last = parser.append_child(root, last_child, item, GoField::None);
            if parser.cur().kind != GoLexKind::Eof && parser.eat_semi() == GoFlag::No {
                return Err(parser.err_here(GoSyntaxMsg(GO_ERR_TOP_DECL_SEMI)));
            }
            parser
                .frames
                .push(GoParseFrame::Decl(GoDeclFrame::TopLevelNext {
                    root,
                    last_child: next_last,
                    phase: next_phase,
                }));
            Ok(())
        }
        GoDeclFrame::GroupSpecNext {
            container,
            last_child,
            outer_decl,
            kind,
        } => step_group_spec_next(parser, container, last_child, outer_decl, kind),
        GoDeclFrame::GroupSpecAfter {
            container,
            last_child,
            outer_decl,
            kind,
        } => {
            let spec = parser.pop_val()?;
            let next_last = parser.append_child(container, last_child, spec, GoField::None);
            if parser.cur().kind != GoLexKind::Rparen && parser.eat_semi() == GoFlag::No {
                return Err(parser.err_here(GoSyntaxMsg(GO_ERR_GROUPED_DECL_SEMI)));
            }
            parser
                .frames
                .push(GoParseFrame::Decl(GoDeclFrame::GroupSpecNext {
                    container,
                    last_child: next_last,
                    outer_decl,
                    kind,
                }));
            Ok(())
        }
        GoDeclFrame::ConstSpecAfterType { spec, last_child } => {
            let ty = parser.pop_val()?;
            let next_last = parser.append_child(spec, last_child, ty, GoField::Type);
            parser.expect_kind(GoLexKind::Assign)?;
            parser.set_op(spec, GoTokenKind::Assign);
            parser
                .frames
                .push(GoParseFrame::Decl(GoDeclFrame::ValueSpecAfterExprList {
                    spec,
                    last_child: next_last,
                }));
            parser
                .frames
                .push(GoParseFrame::Expr(GoExprFrame::ParseList));
            Ok(())
        }
        GoDeclFrame::VarSpecAfterType { spec, last_child } => {
            let ty = parser.pop_val()?;
            let next_last = parser.append_child(spec, last_child, ty, GoField::Type);
            if parser.cur().kind == GoLexKind::Assign {
                parser.advance();
                parser.set_op(spec, GoTokenKind::Assign);
                parser
                    .frames
                    .push(GoParseFrame::Decl(GoDeclFrame::ValueSpecAfterExprList {
                        spec,
                        last_child: next_last,
                    }));
                parser
                    .frames
                    .push(GoParseFrame::Expr(GoExprFrame::ParseList));
            } else {
                parser.values.push(spec);
            }
            Ok(())
        }
        GoDeclFrame::ValueSpecAfterExprList { .. }
        | GoDeclFrame::TypeSpecAfterTParams { .. }
        | GoDeclFrame::TypeSpecFinish { .. } => step_spec_finish(parser, frame),
        GoDeclFrame::FuncAfterTParams { .. }
        | GoDeclFrame::MethodAfterReceiver { .. }
        | GoDeclFrame::CallableAfterParams { .. }
        | GoDeclFrame::CallableAfterResult { .. }
        | GoDeclFrame::CallableFinishBody { .. } => parser_func::step_callable(parser, frame),
    }
}

/// Dispatch value-spec and type-spec finish frames.
pub(super) fn step_spec_finish(
    parser: &mut GoParserState<'_, '_>,
    frame: GoDeclFrame,
) -> Result<(), ParseError> {
    match frame {
        GoDeclFrame::ValueSpecAfterExprList { spec, last_child } => {
            let vals = parser.pop_val()?;
            parser.append_final_child(spec, last_child, vals, GoField::Value);
            parser.values.push(spec);
            Ok(())
        }
        GoDeclFrame::TypeSpecAfterTParams { spec, last_child } => {
            let tparams = parser.pop_val()?;
            let next_last = parser.append_child(spec, last_child, tparams, GoField::TypeParameters);
            continue_type_spec(parser, spec, next_last);
            Ok(())
        }
        GoDeclFrame::TypeSpecFinish { spec, last_child } => {
            let ty = parser.pop_val()?;
            parser.append_final_child(spec, last_child, ty, GoField::Type);
            parser.values.push(spec);
            Ok(())
        }
        GoDeclFrame::TopLevelNext { .. }
        | GoDeclFrame::TopLevelAfter { .. }
        | GoDeclFrame::GroupSpecNext { .. }
        | GoDeclFrame::GroupSpecAfter { .. }
        | GoDeclFrame::ConstSpecAfterType { .. }
        | GoDeclFrame::VarSpecAfterType { .. }
        | GoDeclFrame::FuncAfterTParams { .. }
        | GoDeclFrame::MethodAfterReceiver { .. }
        | GoDeclFrame::CallableAfterParams { .. }
        | GoDeclFrame::CallableAfterResult { .. }
        | GoDeclFrame::CallableFinishBody { .. } => {
            Err(parser.err_here(GoSyntaxMsg(GO_ERR_DECL_SPEC_FRAME)))
        }
    }
}

/// Handle top-level item dispatch enforcing Go `SourceFile` phases.
pub(super) fn step_top_level(
    parser: &mut GoParserState<'_, '_>,
    root: GoDraftNodeId,
    last_child: GoDraftNodeId,
    phase: GoTopLevelPhase,
) -> Result<(), ParseError> {
    parser.skip_asi_semis();
    let tok = parser.cur();
    match phase {
        GoTopLevelPhase::ExpectPackage => {
            if tok.kind != GoLexKind::KwPackage {
                return Err(parser.err_here(GoSyntaxMsg(GO_ERR_PACKAGE_CLAUSE)));
            }
            parser
                .frames
                .push(GoParseFrame::Decl(GoDeclFrame::TopLevelAfter {
                    root,
                    last_child,
                    next_phase: GoTopLevelPhase::ImportsOrDecls,
                }));
            let pkg = parse_package_clause(parser)?;
            parser.values.push(pkg);
            Ok(())
        }
        GoTopLevelPhase::ImportsOrDecls => {
            if tok.kind == GoLexKind::Eof {
                return Ok(());
            }
            if tok.kind == GoLexKind::KwImport {
                parser
                    .frames
                    .push(GoParseFrame::Decl(GoDeclFrame::TopLevelAfter {
                        root,
                        last_child,
                        next_phase: GoTopLevelPhase::ImportsOrDecls,
                    }));
                return start_import_decl(parser);
            }
            step_top_level_decl(parser, root, last_child, tok.kind)
        }
        GoTopLevelPhase::DeclsOnly => {
            if tok.kind == GoLexKind::Eof {
                return Ok(());
            }
            step_top_level_decl(parser, root, last_child, tok.kind)
        }
    }
}

/// Dispatch a non-import top-level declaration (`const`, `var`, `type`, or `func`/method).
pub(super) fn step_top_level_decl(
    parser: &mut GoParserState<'_, '_>,
    root: GoDraftNodeId,
    last_child: GoDraftNodeId,
    kind: GoLexKind,
) -> Result<(), ParseError> {
    parser
        .frames
        .push(GoParseFrame::Decl(GoDeclFrame::TopLevelAfter {
            root,
            last_child,
            next_phase: GoTopLevelPhase::DeclsOnly,
        }));
    if matches!(
        kind,
        GoLexKind::KwConst | GoLexKind::KwVar | GoLexKind::KwType
    ) {
        start_decl(parser)
    } else if kind == GoLexKind::KwFunc {
        parser_func::start_func_or_method(parser)
    } else {
        Err(parser.err_here(GoSyntaxMsg(GO_ERR_TOP_DECL)))
    }
}

/// Parse `package <ident>`.
pub(super) fn parse_package_clause(
    parser: &mut GoParserState<'_, '_>,
) -> Result<GoDraftNodeId, ParseError> {
    let kw = parser.expect(GoLexKind::KwPackage)?;
    let name = parser.expect(GoLexKind::Ident)?;
    let pkg = parser.alloc_node(GoNodeKind::PackageClause, kw.start, name.end);
    let ident = parser.alloc_node(GoNodeKind::PackageIdentifier, name.start, name.end);
    parser.append_final_child(pkg, GoDraftNodeId::NONE, ident, GoField::None);
    Ok(pkg)
}

/// Parse `import "path"` or `import ( ... )`.
pub(super) fn start_import_decl(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let kw = parser.expect(GoLexKind::KwImport)?;
    let decl = parser.alloc_node(GoNodeKind::ImportDeclaration, kw.start, kw.end);
    if parser.cur().kind == GoLexKind::Lparen {
        let lp = parser.bump();
        let list = parser.alloc_node(GoNodeKind::ImportSpecList, lp.start, lp.end);
        parser.append_final_child(decl, GoDraftNodeId::NONE, list, GoField::None);
        parser
            .frames
            .push(GoParseFrame::Decl(GoDeclFrame::GroupSpecNext {
                container: list,
                last_child: GoDraftNodeId::NONE,
                outer_decl: decl,
                kind: GoGroupDeclKind::Import,
            }));
        return Ok(());
    }
    let spec = parse_import_spec(parser)?;
    parser.append_final_child(decl, GoDraftNodeId::NONE, spec, GoField::None);
    parser.values.push(decl);
    Ok(())
}

/// Parse one `ImportSpec` (`[alias] "path"`).
pub(super) fn parse_import_spec(
    parser: &mut GoParserState<'_, '_>,
) -> Result<GoDraftNodeId, ParseError> {
    let start = parser.cur().start;
    let spec = parser.alloc_node(GoNodeKind::ImportSpec, start, start);
    let mut last = GoDraftNodeId::NONE;
    if parser.cur().kind == GoLexKind::Period {
        let dot_tok = parser.bump();
        let dot = parser.alloc_node(GoNodeKind::Dot, dot_tok.start, dot_tok.end);
        last = parser.append_child(spec, last, dot, GoField::Name);
    } else if parser.cur().kind == GoLexKind::Ident {
        let name_tok = parser.bump();
        let kind = if parser.tok_text(name_tok).0 == GO_IDENT_BLANK {
            GoNodeKind::BlankIdentifier
        } else {
            GoNodeKind::PackageIdentifier
        };
        let name = parser.alloc_node(kind, name_tok.start, name_tok.end);
        last = parser.append_child(spec, last, name, GoField::Name);
    } else {
        // Default unaliased import.
    }
    let path_tok = parser.cur();
    if !matches!(
        path_tok.kind,
        GoLexKind::StringLit | GoLexKind::RawStringLit
    ) {
        return Err(parser.err_here(GoSyntaxMsg(GO_ERR_IMPORT_PATH)));
    }
    parser.advance();
    let path_node = parser.emit_string_literal(path_tok);
    parser.append_final_child(spec, last, path_node, GoField::Path);
    Ok(spec)
}

/// Start `const <spec>` or `const ( ... )`.
pub(super) fn start_const_decl(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let kw = parser.expect(GoLexKind::KwConst)?;
    let decl = parser.alloc_node(GoNodeKind::ConstDeclaration, kw.start, kw.end);
    if parser.cur().kind == GoLexKind::Lparen {
        parser.advance();
        parser
            .frames
            .push(GoParseFrame::Decl(GoDeclFrame::GroupSpecNext {
                container: decl,
                last_child: GoDraftNodeId::NONE,
                outer_decl: decl,
                kind: GoGroupDeclKind::Const,
            }));
        return Ok(());
    }
    parser
        .frames
        .push(GoParseFrame::Stmt(GoStmtFrame::FinishSingleChild {
            stmt: decl,
        }));
    start_const_spec(parser)
}

/// Start one `ConstSpec`: `name [, name]* [type] [= expr_list]`.
pub(super) fn start_const_spec(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let first = parser.expect(GoLexKind::Ident)?;
    let spec = parser.alloc_node(GoNodeKind::ConstSpec, first.start, first.end);
    let first_id = parser.alloc_node(GoNodeKind::Identifier, first.start, first.end);
    let mut last = parser.append_child(spec, GoDraftNodeId::NONE, first_id, GoField::Name);
    while parser.cur().kind == GoLexKind::Comma {
        parser.advance();
        let next = parser.expect(GoLexKind::Ident)?;
        let next_id = parser.alloc_node(GoNodeKind::Identifier, next.start, next.end);
        last = parser.append_child(spec, last, next_id, GoField::Name);
    }
    if parser.cur().kind == GoLexKind::Assign {
        parser.advance();
        parser.set_op(spec, GoTokenKind::Assign);
        parser
            .frames
            .push(GoParseFrame::Decl(GoDeclFrame::ValueSpecAfterExprList {
                spec,
                last_child: last,
            }));
        parser
            .frames
            .push(GoParseFrame::Expr(GoExprFrame::ParseList));
        return Ok(());
    }
    if parser_types::starts_type(parser.cur().kind) == GoFlag::Yes {
        parser
            .frames
            .push(GoParseFrame::Decl(GoDeclFrame::ConstSpecAfterType {
                spec,
                last_child: last,
            }));
        parser
            .frames
            .push(GoParseFrame::Type(GoTypeFrame::ParseType));
        return Ok(());
    }
    parser.values.push(spec);
    Ok(())
}

/// Start `var <spec>` or `var ( ... )`.
pub(super) fn start_var_decl(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let kw = parser.expect(GoLexKind::KwVar)?;
    let decl = parser.alloc_node(GoNodeKind::VarDeclaration, kw.start, kw.end);
    if parser.cur().kind == GoLexKind::Lparen {
        let lp = parser.bump();
        let list = parser.alloc_node(GoNodeKind::VarSpecList, lp.start, lp.end);
        parser.append_final_child(decl, GoDraftNodeId::NONE, list, GoField::None);
        parser
            .frames
            .push(GoParseFrame::Decl(GoDeclFrame::GroupSpecNext {
                container: list,
                last_child: GoDraftNodeId::NONE,
                outer_decl: decl,
                kind: GoGroupDeclKind::Var,
            }));
        return Ok(());
    }
    parser
        .frames
        .push(GoParseFrame::Stmt(GoStmtFrame::FinishSingleChild {
            stmt: decl,
        }));
    start_var_spec(parser)
}

/// Start one `VarSpec`: `name [, name]* (type [= expr_list] | = expr_list)`.
pub(super) fn start_var_spec(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let first = parser.expect(GoLexKind::Ident)?;
    let spec = parser.alloc_node(GoNodeKind::VarSpec, first.start, first.end);
    let first_id = parser.alloc_node(GoNodeKind::Identifier, first.start, first.end);
    let mut last = parser.append_child(spec, GoDraftNodeId::NONE, first_id, GoField::Name);
    while parser.cur().kind == GoLexKind::Comma {
        parser.advance();
        let next = parser.expect(GoLexKind::Ident)?;
        let next_id = parser.alloc_node(GoNodeKind::Identifier, next.start, next.end);
        last = parser.append_child(spec, last, next_id, GoField::Name);
    }
    if parser.cur().kind == GoLexKind::Assign {
        parser.advance();
        parser.set_op(spec, GoTokenKind::Assign);
        parser
            .frames
            .push(GoParseFrame::Decl(GoDeclFrame::ValueSpecAfterExprList {
                spec,
                last_child: last,
            }));
        parser
            .frames
            .push(GoParseFrame::Expr(GoExprFrame::ParseList));
        return Ok(());
    }
    parser
        .frames
        .push(GoParseFrame::Decl(GoDeclFrame::VarSpecAfterType {
            spec,
            last_child: last,
        }));
    parser
        .frames
        .push(GoParseFrame::Type(GoTypeFrame::ParseType));
    Ok(())
}

/// Start `type <spec>` or `type ( ... )`.
pub(super) fn start_type_decl(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let kw = parser.expect(GoLexKind::KwType)?;
    let decl = parser.alloc_node(GoNodeKind::TypeDeclaration, kw.start, kw.end);
    if parser.cur().kind == GoLexKind::Lparen {
        parser.advance();
        parser
            .frames
            .push(GoParseFrame::Decl(GoDeclFrame::GroupSpecNext {
                container: decl,
                last_child: GoDraftNodeId::NONE,
                outer_decl: decl,
                kind: GoGroupDeclKind::Type,
            }));
        return Ok(());
    }
    parser
        .frames
        .push(GoParseFrame::Stmt(GoStmtFrame::FinishSingleChild {
            stmt: decl,
        }));
    start_type_spec(parser)
}

/// Start one `TypeSpec` or `TypeAlias`: `Name [TParams] [=] Type`.
pub(super) fn start_type_spec(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let name_tok = parser.expect(GoLexKind::Ident)?;
    let spec = parser.alloc_node(GoNodeKind::TypeSpec, name_tok.start, name_tok.end);
    let name = parser.alloc_node(GoNodeKind::TypeIdentifier, name_tok.start, name_tok.end);
    let last = parser.append_child(spec, GoDraftNodeId::NONE, name, GoField::Name);
    if parser.cur().kind == GoLexKind::Lbrack
        && parser_params::is_type_param_list_in_type_spec(parser) == GoFlag::Yes
    {
        parser
            .frames
            .push(GoParseFrame::Decl(GoDeclFrame::TypeSpecAfterTParams {
                spec,
                last_child: last,
            }));
        parser
            .frames
            .push(GoParseFrame::Param(GoParamFrame::ParseTypeParamList));
        return Ok(());
    }
    continue_type_spec(parser, spec, last);
    Ok(())
}

/// Continue `TypeSpec` / `TypeAlias` after optional type parameters.
pub(super) fn continue_type_spec(
    parser: &mut GoParserState<'_, '_>,
    spec: GoDraftNodeId,
    last_child: GoDraftNodeId,
) {
    if parser.cur().kind == GoLexKind::Assign {
        parser.advance();
        if let Ok(spec_idx) = NodeIndex::try_from(spec.0)
            && let Ok(node) = parser.draft.get_mut(spec_idx)
        {
            node.set_kind(GoNodeKind::TypeAlias);
        }
    }
    parser
        .frames
        .push(GoParseFrame::Decl(GoDeclFrame::TypeSpecFinish {
            spec,
            last_child,
        }));
    parser
        .frames
        .push(GoParseFrame::Type(GoTypeFrame::ParseType));
}

/// Handle one step of a grouped `import`/`const`/`var`/`type` `(...)` list.
pub(super) fn step_group_spec_next(
    parser: &mut GoParserState<'_, '_>,
    container: GoDraftNodeId,
    last_child: GoDraftNodeId,
    outer_decl: GoDraftNodeId,
    kind: GoGroupDeclKind,
) -> Result<(), ParseError> {
    parser.skip_asi_semis();
    while parser.cur().kind == GoLexKind::Semi {
        parser.advance();
        parser.skip_asi_semis();
    }
    if parser.cur().kind == GoLexKind::Rparen {
        let rp = parser.bump();
        parser.set_end(container, rp.end);
        parser.set_end(outer_decl, rp.end);
        parser.values.push(outer_decl);
        return Ok(());
    }
    parser
        .frames
        .push(GoParseFrame::Decl(GoDeclFrame::GroupSpecAfter {
            container,
            last_child,
            outer_decl,
            kind,
        }));
    match kind {
        GoGroupDeclKind::Import => {
            let spec = parse_import_spec(parser)?;
            parser.values.push(spec);
            Ok(())
        }
        GoGroupDeclKind::Const => start_const_spec(parser),
        GoGroupDeclKind::Var => start_var_spec(parser),
        GoGroupDeclKind::Type => start_type_spec(parser),
    }
}
