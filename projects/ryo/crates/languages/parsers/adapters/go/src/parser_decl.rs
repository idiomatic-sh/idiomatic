//! Iterative Go 1.24 top-level, package, import, const, var, and type declaration parsing steps.

use crate::parser_frames::{
    GoDeclFrame, GoExprFrame, GoGroupDeclKind, GoParamFrame, GoParseFrame, GoStmtFrame,
    GoTopLevelPhase, GoTypeFrame,
};
use crate::parser_func;
use crate::parser_params;
use crate::parser_state::GoParserState;
use crate::parser_types;
use crate::syntax::{GoField, GoFlag, GoNodeKind};
use crate::tokens::{GoLexKind, GoTokenKind};
use ryo_parser::{NO_NODE, NodeIndex, ParseError};

/// Start parsing a `const`, `var`, or `type` declaration.
pub(crate) fn start_decl(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let kind = parser.cur().kind;
    if kind == GoLexKind::KwConst {
        parser.start_const_decl()
    } else if kind == GoLexKind::KwVar {
        parser.start_var_decl()
    } else if kind == GoLexKind::KwType {
        parser.start_type_decl()
    } else {
        Err(parser.err_here("expected declaration keyword"))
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
        } => parser.step_top_level(root, last_child, phase),
        GoDeclFrame::TopLevelAfter {
            root,
            last_child,
            next_phase,
        } => {
            let item = parser.pop_val()?;
            let next_last = parser.append_child(root, last_child, item, GoField::None);
            if parser.cur().kind != GoLexKind::Eof && parser.eat_semi() == GoFlag::No {
                return Err(parser.err_here("expected semicolon after top-level declaration"));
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
        } => parser.step_group_spec_next(container, last_child, outer_decl, kind),
        GoDeclFrame::GroupSpecAfter {
            container,
            last_child,
            outer_decl,
            kind,
        } => {
            let spec = parser.pop_val()?;
            let next_last = parser.append_child(container, last_child, spec, GoField::None);
            if parser.cur().kind != GoLexKind::Rparen && parser.eat_semi() == GoFlag::No {
                return Err(parser.err_here("expected semicolon in grouped declaration"));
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
                parser.pos = parser.pos.saturating_add(1_usize);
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
        | GoDeclFrame::TypeSpecFinish { .. } => parser.step_spec_finish(frame),
        GoDeclFrame::FuncAfterTParams { .. }
        | GoDeclFrame::MethodAfterReceiver { .. }
        | GoDeclFrame::CallableAfterParams { .. }
        | GoDeclFrame::CallableAfterResult { .. }
        | GoDeclFrame::CallableFinishBody { .. } => parser_func::step_callable(parser, frame),
    }
}

/// Internal declaration-parsing step operations implemented directly on [`GoParserState`].
trait GoDeclStep {
    /// Dispatch value-spec and type-spec finish frames.
    fn step_spec_finish(&mut self, frame: GoDeclFrame) -> Result<(), ParseError>;
    /// Handle top-level item dispatch enforcing Go `SourceFile` phases.
    fn step_top_level(
        &mut self,
        root: u32,
        last_child: u32,
        phase: GoTopLevelPhase,
    ) -> Result<(), ParseError>;
    /// Dispatch a non-import top-level declaration (`const`, `var`, `type`, or `func`/method).
    fn step_top_level_decl(
        &mut self,
        root: u32,
        last_child: u32,
        kind: GoLexKind,
    ) -> Result<(), ParseError>;
    /// Parse `package <ident>`.
    fn parse_package_clause(&mut self) -> Result<u32, ParseError>;
    /// Parse `import "path"` or `import ( ... )`.
    fn start_import_decl(&mut self) -> Result<(), ParseError>;
    /// Parse one `ImportSpec` (`[alias] "path"`).
    fn parse_import_spec(&mut self) -> Result<u32, ParseError>;
    /// Start `const <spec>` or `const ( ... )`.
    fn start_const_decl(&mut self) -> Result<(), ParseError>;
    /// Start one `ConstSpec`: `name [, name]* [type] [= expr_list]`.
    fn start_const_spec(&mut self) -> Result<(), ParseError>;
    /// Start `var <spec>` or `var ( ... )`.
    fn start_var_decl(&mut self) -> Result<(), ParseError>;
    /// Start one `VarSpec`: `name [, name]* (type [= expr_list] | = expr_list)`.
    fn start_var_spec(&mut self) -> Result<(), ParseError>;
    /// Start `type <spec>` or `type ( ... )`.
    fn start_type_decl(&mut self) -> Result<(), ParseError>;
    /// Start one `TypeSpec` or `TypeAlias`: `Name [TParams] [=] Type`.
    fn start_type_spec(&mut self) -> Result<(), ParseError>;
    /// Continue `TypeSpec` / `TypeAlias` after optional type parameters.
    fn continue_type_spec(&mut self, spec: u32, last_child: u32);
    /// Handle one step of a grouped `import`/`const`/`var`/`type` `(...)` list.
    fn step_group_spec_next(
        &mut self,
        container: u32,
        last_child: u32,
        outer_decl: u32,
        kind: GoGroupDeclKind,
    ) -> Result<(), ParseError>;
}

impl GoDeclStep for GoParserState<'_, '_> {
    fn step_spec_finish(&mut self, frame: GoDeclFrame) -> Result<(), ParseError> {
        match frame {
            GoDeclFrame::ValueSpecAfterExprList { spec, last_child } => {
                let vals = self.pop_val()?;
                self.append_final_child(spec, last_child, vals, GoField::Value);
                self.values.push(spec);
                Ok(())
            }
            GoDeclFrame::TypeSpecAfterTParams { spec, last_child } => {
                let tparams = self.pop_val()?;
                let next_last =
                    self.append_child(spec, last_child, tparams, GoField::TypeParameters);
                self.continue_type_spec(spec, next_last);
                Ok(())
            }
            GoDeclFrame::TypeSpecFinish { spec, last_child } => {
                let ty = self.pop_val()?;
                self.append_final_child(spec, last_child, ty, GoField::Type);
                self.values.push(spec);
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
                Err(self.err_here("unexpected declaration spec frame"))
            }
        }
    }

    fn step_top_level(
        &mut self,
        root: u32,
        last_child: u32,
        phase: GoTopLevelPhase,
    ) -> Result<(), ParseError> {
        self.skip_asi_semis();
        let tok = self.cur();
        match phase {
            GoTopLevelPhase::ExpectPackage => {
                if tok.kind != GoLexKind::KwPackage {
                    return Err(self.err_here("expected package clause"));
                }
                self.frames
                    .push(GoParseFrame::Decl(GoDeclFrame::TopLevelAfter {
                        root,
                        last_child,
                        next_phase: GoTopLevelPhase::ImportsOrDecls,
                    }));
                let pkg = self.parse_package_clause()?;
                self.values.push(pkg);
                Ok(())
            }
            GoTopLevelPhase::ImportsOrDecls => {
                if tok.kind == GoLexKind::Eof {
                    return Ok(());
                }
                if tok.kind == GoLexKind::KwImport {
                    self.frames
                        .push(GoParseFrame::Decl(GoDeclFrame::TopLevelAfter {
                            root,
                            last_child,
                            next_phase: GoTopLevelPhase::ImportsOrDecls,
                        }));
                    return self.start_import_decl();
                }
                self.step_top_level_decl(root, last_child, tok.kind)
            }
            GoTopLevelPhase::DeclsOnly => {
                if tok.kind == GoLexKind::Eof {
                    return Ok(());
                }
                self.step_top_level_decl(root, last_child, tok.kind)
            }
        }
    }

    fn step_top_level_decl(
        &mut self,
        root: u32,
        last_child: u32,
        kind: GoLexKind,
    ) -> Result<(), ParseError> {
        self.frames
            .push(GoParseFrame::Decl(GoDeclFrame::TopLevelAfter {
                root,
                last_child,
                next_phase: GoTopLevelPhase::DeclsOnly,
            }));
        if matches!(
            kind,
            GoLexKind::KwConst | GoLexKind::KwVar | GoLexKind::KwType
        ) {
            start_decl(self)
        } else if kind == GoLexKind::KwFunc {
            parser_func::start_func_or_method(self)
        } else {
            Err(self.err_here("expected top-level declaration"))
        }
    }

    fn parse_package_clause(&mut self) -> Result<u32, ParseError> {
        let kw = self.expect(GoLexKind::KwPackage)?;
        let name = self.expect(GoLexKind::Ident)?;
        let pkg = self.alloc_node(
            GoNodeKind::PackageClause,
            u32::from(kw.start),
            u32::from(name.end),
        );
        let ident = self.alloc_node(
            GoNodeKind::PackageIdentifier,
            u32::from(name.start),
            u32::from(name.end),
        );
        self.append_final_child(pkg, NO_NODE, ident, GoField::None);
        Ok(pkg)
    }

    fn start_import_decl(&mut self) -> Result<(), ParseError> {
        let kw = self.expect(GoLexKind::KwImport)?;
        let decl = self.alloc_node(
            GoNodeKind::ImportDeclaration,
            u32::from(kw.start),
            u32::from(kw.end),
        );
        if self.cur().kind == GoLexKind::Lparen {
            let lp = self.bump();
            let list = self.alloc_node(
                GoNodeKind::ImportSpecList,
                u32::from(lp.start),
                u32::from(lp.end),
            );
            self.append_final_child(decl, NO_NODE, list, GoField::None);
            self.frames
                .push(GoParseFrame::Decl(GoDeclFrame::GroupSpecNext {
                    container: list,
                    last_child: NO_NODE,
                    outer_decl: decl,
                    kind: GoGroupDeclKind::Import,
                }));
            return Ok(());
        }
        let spec = self.parse_import_spec()?;
        self.append_final_child(decl, NO_NODE, spec, GoField::None);
        self.values.push(decl);
        Ok(())
    }

    fn parse_import_spec(&mut self) -> Result<u32, ParseError> {
        let start = u32::from(self.cur().start);
        let spec = self.alloc_node(GoNodeKind::ImportSpec, start, start);
        let mut last = NO_NODE;
        if self.cur().kind == GoLexKind::Period {
            let dot_tok = self.bump();
            let dot = self.alloc_node(
                GoNodeKind::Dot,
                u32::from(dot_tok.start),
                u32::from(dot_tok.end),
            );
            last = self.append_child(spec, last, dot, GoField::Name);
        } else if self.cur().kind == GoLexKind::Ident {
            let name_tok = self.bump();
            let kind = if self.tok_text(name_tok) == "_" {
                GoNodeKind::BlankIdentifier
            } else {
                GoNodeKind::PackageIdentifier
            };
            let name = self.alloc_node(kind, u32::from(name_tok.start), u32::from(name_tok.end));
            last = self.append_child(spec, last, name, GoField::Name);
        } else {
            // Default unaliased import.
        }
        let path_tok = self.cur();
        if !matches!(
            path_tok.kind,
            GoLexKind::StringLit | GoLexKind::RawStringLit
        ) {
            return Err(self.err_here("expected string literal import path"));
        }
        self.pos = self.pos.saturating_add(1_usize);
        let path_node = self.emit_string_literal(path_tok);
        self.append_final_child(spec, last, path_node, GoField::Path);
        Ok(spec)
    }

    fn start_const_decl(&mut self) -> Result<(), ParseError> {
        let kw = self.expect(GoLexKind::KwConst)?;
        let decl = self.alloc_node(
            GoNodeKind::ConstDeclaration,
            u32::from(kw.start),
            u32::from(kw.end),
        );
        if self.cur().kind == GoLexKind::Lparen {
            self.pos = self.pos.saturating_add(1_usize);
            self.frames
                .push(GoParseFrame::Decl(GoDeclFrame::GroupSpecNext {
                    container: decl,
                    last_child: NO_NODE,
                    outer_decl: decl,
                    kind: GoGroupDeclKind::Const,
                }));
            return Ok(());
        }
        self.frames
            .push(GoParseFrame::Stmt(GoStmtFrame::FinishSingleChild {
                stmt: decl,
            }));
        self.start_const_spec()
    }

    fn start_const_spec(&mut self) -> Result<(), ParseError> {
        let first = self.expect(GoLexKind::Ident)?;
        let spec = self.alloc_node(
            GoNodeKind::ConstSpec,
            u32::from(first.start),
            u32::from(first.end),
        );
        let first_id = self.alloc_node(
            GoNodeKind::Identifier,
            u32::from(first.start),
            u32::from(first.end),
        );
        let mut last = self.append_child(spec, NO_NODE, first_id, GoField::Name);
        while self.cur().kind == GoLexKind::Comma {
            self.pos = self.pos.saturating_add(1_usize);
            let next = self.expect(GoLexKind::Ident)?;
            let next_id = self.alloc_node(
                GoNodeKind::Identifier,
                u32::from(next.start),
                u32::from(next.end),
            );
            last = self.append_child(spec, last, next_id, GoField::Name);
        }
        if self.cur().kind == GoLexKind::Assign {
            self.pos = self.pos.saturating_add(1_usize);
            self.set_op(spec, GoTokenKind::Assign);
            self.frames
                .push(GoParseFrame::Decl(GoDeclFrame::ValueSpecAfterExprList {
                    spec,
                    last_child: last,
                }));
            self.frames.push(GoParseFrame::Expr(GoExprFrame::ParseList));
            return Ok(());
        }
        if parser_types::starts_type(self.cur().kind) == GoFlag::Yes {
            self.frames
                .push(GoParseFrame::Decl(GoDeclFrame::ConstSpecAfterType {
                    spec,
                    last_child: last,
                }));
            self.frames.push(GoParseFrame::Type(GoTypeFrame::ParseType));
            return Ok(());
        }
        self.values.push(spec);
        Ok(())
    }

    fn start_var_decl(&mut self) -> Result<(), ParseError> {
        let kw = self.expect(GoLexKind::KwVar)?;
        let decl = self.alloc_node(
            GoNodeKind::VarDeclaration,
            u32::from(kw.start),
            u32::from(kw.end),
        );
        if self.cur().kind == GoLexKind::Lparen {
            let lp = self.bump();
            let list = self.alloc_node(
                GoNodeKind::VarSpecList,
                u32::from(lp.start),
                u32::from(lp.end),
            );
            self.append_final_child(decl, NO_NODE, list, GoField::None);
            self.frames
                .push(GoParseFrame::Decl(GoDeclFrame::GroupSpecNext {
                    container: list,
                    last_child: NO_NODE,
                    outer_decl: decl,
                    kind: GoGroupDeclKind::Var,
                }));
            return Ok(());
        }
        self.frames
            .push(GoParseFrame::Stmt(GoStmtFrame::FinishSingleChild {
                stmt: decl,
            }));
        self.start_var_spec()
    }

    fn start_var_spec(&mut self) -> Result<(), ParseError> {
        let first = self.expect(GoLexKind::Ident)?;
        let spec = self.alloc_node(
            GoNodeKind::VarSpec,
            u32::from(first.start),
            u32::from(first.end),
        );
        let first_id = self.alloc_node(
            GoNodeKind::Identifier,
            u32::from(first.start),
            u32::from(first.end),
        );
        let mut last = self.append_child(spec, NO_NODE, first_id, GoField::Name);
        while self.cur().kind == GoLexKind::Comma {
            self.pos = self.pos.saturating_add(1_usize);
            let next = self.expect(GoLexKind::Ident)?;
            let next_id = self.alloc_node(
                GoNodeKind::Identifier,
                u32::from(next.start),
                u32::from(next.end),
            );
            last = self.append_child(spec, last, next_id, GoField::Name);
        }
        if self.cur().kind == GoLexKind::Assign {
            self.pos = self.pos.saturating_add(1_usize);
            self.set_op(spec, GoTokenKind::Assign);
            self.frames
                .push(GoParseFrame::Decl(GoDeclFrame::ValueSpecAfterExprList {
                    spec,
                    last_child: last,
                }));
            self.frames.push(GoParseFrame::Expr(GoExprFrame::ParseList));
            return Ok(());
        }
        self.frames
            .push(GoParseFrame::Decl(GoDeclFrame::VarSpecAfterType {
                spec,
                last_child: last,
            }));
        self.frames.push(GoParseFrame::Type(GoTypeFrame::ParseType));
        Ok(())
    }

    fn start_type_decl(&mut self) -> Result<(), ParseError> {
        let kw = self.expect(GoLexKind::KwType)?;
        let decl = self.alloc_node(
            GoNodeKind::TypeDeclaration,
            u32::from(kw.start),
            u32::from(kw.end),
        );
        if self.cur().kind == GoLexKind::Lparen {
            self.pos = self.pos.saturating_add(1_usize);
            self.frames
                .push(GoParseFrame::Decl(GoDeclFrame::GroupSpecNext {
                    container: decl,
                    last_child: NO_NODE,
                    outer_decl: decl,
                    kind: GoGroupDeclKind::Type,
                }));
            return Ok(());
        }
        self.frames
            .push(GoParseFrame::Stmt(GoStmtFrame::FinishSingleChild {
                stmt: decl,
            }));
        self.start_type_spec()
    }

    fn start_type_spec(&mut self) -> Result<(), ParseError> {
        let name_tok = self.expect(GoLexKind::Ident)?;
        let spec = self.alloc_node(
            GoNodeKind::TypeSpec,
            u32::from(name_tok.start),
            u32::from(name_tok.end),
        );
        let name = self.alloc_node(
            GoNodeKind::TypeIdentifier,
            u32::from(name_tok.start),
            u32::from(name_tok.end),
        );
        let last = self.append_child(spec, NO_NODE, name, GoField::Name);
        if self.cur().kind == GoLexKind::Lbrack
            && parser_params::is_type_param_list_in_type_spec(self) == GoFlag::Yes
        {
            self.frames
                .push(GoParseFrame::Decl(GoDeclFrame::TypeSpecAfterTParams {
                    spec,
                    last_child: last,
                }));
            self.frames
                .push(GoParseFrame::Param(GoParamFrame::ParseTypeParamList));
            return Ok(());
        }
        self.continue_type_spec(spec, last);
        Ok(())
    }

    fn continue_type_spec(&mut self, spec: u32, last_child: u32) {
        if self.cur().kind == GoLexKind::Assign {
            self.pos = self.pos.saturating_add(1_usize);
            if let Ok(spec_idx) = NodeIndex::try_from(spec)
                && let Ok(node) = self.draft.get_mut(spec_idx)
            {
                node.set_kind(GoNodeKind::TypeAlias);
            }
        }
        self.frames
            .push(GoParseFrame::Decl(GoDeclFrame::TypeSpecFinish {
                spec,
                last_child,
            }));
        self.frames.push(GoParseFrame::Type(GoTypeFrame::ParseType));
    }

    fn step_group_spec_next(
        &mut self,
        container: u32,
        last_child: u32,
        outer_decl: u32,
        kind: GoGroupDeclKind,
    ) -> Result<(), ParseError> {
        self.skip_asi_semis();
        while self.cur().kind == GoLexKind::Semi {
            self.pos = self.pos.saturating_add(1_usize);
            self.skip_asi_semis();
        }
        if self.cur().kind == GoLexKind::Rparen {
            let rp = self.bump();
            self.set_end(container, u32::from(rp.end));
            self.set_end(outer_decl, u32::from(rp.end));
            self.values.push(outer_decl);
            return Ok(());
        }
        self.frames
            .push(GoParseFrame::Decl(GoDeclFrame::GroupSpecAfter {
                container,
                last_child,
                outer_decl,
                kind,
            }));
        match kind {
            GoGroupDeclKind::Import => {
                let spec = self.parse_import_spec()?;
                self.values.push(spec);
                Ok(())
            }
            GoGroupDeclKind::Const => self.start_const_spec(),
            GoGroupDeclKind::Var => self.start_var_spec(),
            GoGroupDeclKind::Type => self.start_type_spec(),
        }
    }
}
