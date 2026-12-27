//! Iterative Go 1.24 top-level, package, import, const, var, type, and func/method parsing steps.

use super::super::constants::NONE_NODE;
use super::super::schemas;
use super::super::types::LexKind;
use super::parser::GoParser;
use super::parser_frames::{
    CallableBodyRule, DeclFrame, ExprFrame, GroupDeclKind, ParamFrame, ParseFrame, StmtFrame,
    TypeFrame,
};
use super::{parser_params, parser_types};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSpan, Flag};

/// Start parsing a `const`, `var`, or `type` declaration.
pub(super) fn start_decl(parser: &mut GoParser<'_, '_>) -> Result<(), ByteSpan> {
    let kind = parser.cur().kind;
    if kind == LexKind::KwConst {
        DeclPass(parser).start_const_decl()
    } else if kind == LexKind::KwVar {
        DeclPass(parser).start_var_decl()
    } else if kind == LexKind::KwType {
        DeclPass(parser).start_type_decl()
    } else {
        Err(parser.err_here())
    }
}

/// Dispatch one top-level or declaration [`DeclFrame`] step.
pub(super) fn step(parser: &mut GoParser<'_, '_>, frame: DeclFrame) -> Result<(), ByteSpan> {
    match frame {
        DeclFrame::TopLevelNext { root, last_child } => {
            DeclPass(parser).step_top_level(root, last_child)
        }
        DeclFrame::TopLevelAfter {
            root,
            mut last_child,
        } => {
            let item = parser.pop_val()?;
            parser.append_child(root, &mut last_child, item, Role::None);
            if parser.cur().kind != LexKind::Eof && parser.eat_semi() == Flag::Lowered {
                return Err(parser.err_here());
            }
            parser
                .frames
                .push(ParseFrame::Decl(DeclFrame::TopLevelNext {
                    root,
                    last_child,
                }));
            Ok(())
        }
        DeclFrame::GroupSpecNext {
            container,
            last_child,
            outer_decl,
            kind,
        } => DeclPass(parser).step_group_spec_next(container, last_child, outer_decl, kind),
        DeclFrame::GroupSpecAfter {
            container,
            mut last_child,
            outer_decl,
            kind,
        } => {
            let spec = parser.pop_val()?;
            parser.append_child(container, &mut last_child, spec, Role::None);
            if parser.cur().kind != LexKind::Rparen && parser.eat_semi() == Flag::Lowered {
                return Err(parser.err_here());
            }
            parser
                .frames
                .push(ParseFrame::Decl(DeclFrame::GroupSpecNext {
                    container,
                    last_child,
                    outer_decl,
                    kind,
                }));
            Ok(())
        }
        DeclFrame::ConstSpecAfterType {
            spec,
            mut last_child,
        } => {
            let ty = parser.pop_val()?;
            parser.append_child(spec, &mut last_child, ty, Role::Type);
            parser.expect_kind(LexKind::Assign)?;
            parser.set_op(spec, Token::Assign);
            parser
                .frames
                .push(ParseFrame::Decl(DeclFrame::ValueSpecAfterExprList {
                    spec,
                    last_child,
                }));
            parser.frames.push(ParseFrame::Expr(ExprFrame::ParseList));
            Ok(())
        }
        DeclFrame::VarSpecAfterType {
            spec,
            mut last_child,
        } => {
            let ty = parser.pop_val()?;
            parser.append_child(spec, &mut last_child, ty, Role::Type);
            if parser.cur().kind == LexKind::Assign {
                parser.pos = parser.pos.saturating_add(1_usize);
                parser.set_op(spec, Token::Assign);
                parser
                    .frames
                    .push(ParseFrame::Decl(DeclFrame::ValueSpecAfterExprList {
                        spec,
                        last_child,
                    }));
                parser.frames.push(ParseFrame::Expr(ExprFrame::ParseList));
            } else {
                parser.values.push(spec);
            }
            Ok(())
        }
        DeclFrame::ValueSpecAfterExprList { .. }
        | DeclFrame::TypeSpecAfterTParams { .. }
        | DeclFrame::TypeSpecFinish { .. }
        | DeclFrame::FuncAfterTParams { .. }
        | DeclFrame::MethodAfterReceiver { .. }
        | DeclFrame::CallableAfterParams { .. }
        | DeclFrame::CallableAfterResult { .. }
        | DeclFrame::CallableFinishBody { .. } => DeclPass(parser).step_type_or_callable(frame),
    }
}

/// Stateful pass wrapper for `parser_decl.rs` methods over [`GoParser`].
struct DeclPass<'a, 'src, 'buf>(&'a mut GoParser<'src, 'buf>);

impl DeclPass<'_, '_, '_> {
    /// Dispatch value-spec finish, type-spec, and callable frames of [`DeclFrame`].
    fn step_type_or_callable(&mut self, frame: DeclFrame) -> Result<(), ByteSpan> {
        match frame {
            DeclFrame::ValueSpecAfterExprList {
                spec,
                mut last_child,
            } => {
                let vals = self.0.pop_val()?;
                self.0
                    .append_child(spec, &mut last_child, vals, Role::Value);
                self.0.values.push(spec);
                Ok(())
            }
            DeclFrame::TypeSpecAfterTParams {
                spec,
                mut last_child,
            } => {
                let tparams = self.0.pop_val()?;
                self.0
                    .append_child(spec, &mut last_child, tparams, Role::TypeParameters);
                self.continue_type_spec(spec, last_child);
                Ok(())
            }
            DeclFrame::TypeSpecFinish {
                spec,
                mut last_child,
            } => {
                let ty = self.0.pop_val()?;
                self.0.append_child(spec, &mut last_child, ty, Role::Type);
                self.0.values.push(spec);
                Ok(())
            }
            DeclFrame::FuncAfterTParams {
                func,
                mut last_child,
            } => {
                let tparams = self.0.pop_val()?;
                self.0
                    .append_child(func, &mut last_child, tparams, Role::TypeParameters);
                self.0
                    .frames
                    .push(ParseFrame::Decl(DeclFrame::CallableAfterParams {
                        callable: func,
                        last_child,
                        body_rule: CallableBodyRule::Optional,
                    }));
                self.0
                    .frames
                    .push(ParseFrame::Param(ParamFrame::ParseParamList));
                Ok(())
            }
            DeclFrame::MethodAfterReceiver { func } => self.step_method_after_receiver(func),
            DeclFrame::CallableAfterParams {
                callable,
                mut last_child,
                body_rule,
            } => {
                let params = self.0.pop_val()?;
                self.0
                    .append_child(callable, &mut last_child, params, Role::Parameters);
                self.step_callable_result(callable, last_child, body_rule)
            }
            DeclFrame::CallableAfterResult {
                callable,
                mut last_child,
                body_rule,
            } => {
                let res = self.0.pop_val()?;
                self.0
                    .append_child(callable, &mut last_child, res, Role::Result);
                self.step_callable_body(callable, last_child, body_rule)
            }
            DeclFrame::CallableFinishBody {
                callable,
                mut last_child,
            } => {
                let body = self.0.pop_val()?;
                self.0
                    .append_child(callable, &mut last_child, body, Role::Body);
                self.0.values.push(callable);
                Ok(())
            }
            DeclFrame::TopLevelNext { .. }
            | DeclFrame::TopLevelAfter { .. }
            | DeclFrame::GroupSpecNext { .. }
            | DeclFrame::GroupSpecAfter { .. }
            | DeclFrame::ConstSpecAfterType { .. }
            | DeclFrame::VarSpecAfterType { .. } => Err(self.0.err_here()),
        }
    }

    /// Attach `receiver`, method name, and start parameter list for `MethodDeclaration`.
    fn step_method_after_receiver(&mut self, func: u32) -> Result<(), ByteSpan> {
        let recv = self.0.pop_val()?;
        let mut last = NONE_NODE;
        self.0.append_child(func, &mut last, recv, Role::Receiver);
        let name_tok = self.0.expect(LexKind::Ident)?;
        let name = self
            .0
            .alloc_node(Node::FieldIdentifier, name_tok.start, name_tok.end);
        self.0.append_child(func, &mut last, name, Role::Name);
        self.0
            .frames
            .push(ParseFrame::Decl(DeclFrame::CallableAfterParams {
                callable: func,
                last_child: last,
                body_rule: CallableBodyRule::Optional,
            }));
        self.0
            .frames
            .push(ParseFrame::Param(ParamFrame::ParseParamList));
        Ok(())
    }

    /// Handle top-level item dispatch inside `SourceFile`.
    fn step_top_level(&mut self, root: u32, last_child: u32) -> Result<(), ByteSpan> {
        self.0.skip_asi_semis();
        let tok = self.0.cur();
        if tok.kind == LexKind::Eof {
            return Ok(());
        }
        if tok.kind == LexKind::Semi {
            let semi = self.0.bump();
            let empty = self
                .0
                .alloc_node(Node::EmptyStatement, semi.start, semi.end);
            let mut last = last_child;
            self.0.append_child(root, &mut last, empty, Role::None);
            self.0
                .frames
                .push(ParseFrame::Decl(DeclFrame::TopLevelNext {
                    root,
                    last_child: last,
                }));
            return Ok(());
        }
        self.0
            .frames
            .push(ParseFrame::Decl(DeclFrame::TopLevelAfter {
                root,
                last_child,
            }));
        if tok.kind == LexKind::KwPackage {
            let pkg = self.parse_package_clause()?;
            self.0.values.push(pkg);
            Ok(())
        } else if tok.kind == LexKind::KwImport {
            self.start_import_decl()
        } else if matches!(
            tok.kind,
            LexKind::KwConst | LexKind::KwVar | LexKind::KwType
        ) {
            start_decl(self.0)
        } else if tok.kind == LexKind::KwFunc {
            self.start_func_or_method()
        } else {
            Err(self.0.err_here())
        }
    }

    /// Parse `package <ident>`.
    fn parse_package_clause(&mut self) -> Result<u32, ByteSpan> {
        let kw = self.0.expect(LexKind::KwPackage)?;
        let name = self.0.expect(LexKind::Ident)?;
        let pkg = self.0.alloc_node(Node::PackageClause, kw.start, name.end);
        let ident = self
            .0
            .alloc_node(Node::PackageIdentifier, name.start, name.end);
        let mut last = NONE_NODE;
        self.0.append_child(pkg, &mut last, ident, Role::None);
        Ok(pkg)
    }

    /// Parse `import "path"` or `import ( ... )`.
    fn start_import_decl(&mut self) -> Result<(), ByteSpan> {
        let kw = self.0.expect(LexKind::KwImport)?;
        let decl = self.0.alloc_node(Node::ImportDeclaration, kw.start, kw.end);
        if self.0.cur().kind == LexKind::Lparen {
            let lp = self.0.bump();
            let list = self.0.alloc_node(Node::ImportSpecList, lp.start, lp.end);
            let mut decl_last = NONE_NODE;
            self.0.append_child(decl, &mut decl_last, list, Role::None);
            self.0
                .frames
                .push(ParseFrame::Decl(DeclFrame::GroupSpecNext {
                    container: list,
                    last_child: NONE_NODE,
                    outer_decl: decl,
                    kind: GroupDeclKind::Import,
                }));
            return Ok(());
        }
        let spec = self.parse_import_spec()?;
        let mut last = NONE_NODE;
        self.0.append_child(decl, &mut last, spec, Role::None);
        self.0.values.push(decl);
        Ok(())
    }

    /// Parse one `ImportSpec` (`[alias] "path"`).
    fn parse_import_spec(&mut self) -> Result<u32, ByteSpan> {
        let start = self.0.cur().start;
        let spec = self.0.alloc_node(Node::ImportSpec, start, start);
        let mut last = NONE_NODE;
        if self.0.cur().kind == LexKind::Period {
            let dot_tok = self.0.bump();
            let dot = self.0.alloc_node(Node::Dot, dot_tok.start, dot_tok.end);
            self.0.append_child(spec, &mut last, dot, Role::Name);
        } else if self.0.cur().kind == LexKind::Ident {
            let name_tok = self.0.bump();
            let kind = if self.0.tok_text(name_tok) == "_" {
                Node::BlankIdentifier
            } else {
                Node::PackageIdentifier
            };
            let name = self.0.alloc_node(kind, name_tok.start, name_tok.end);
            self.0.append_child(spec, &mut last, name, Role::Name);
        } else {
            // Default unaliased import.
        }
        let path_tok = self.0.cur();
        if !matches!(path_tok.kind, LexKind::StringLit | LexKind::RawStringLit) {
            return Err(self.0.err_here());
        }
        self.0.pos = self.0.pos.saturating_add(1_usize);
        let path_node = self.0.emit_string_literal(path_tok);
        self.0.append_child(spec, &mut last, path_node, Role::Path);
        Ok(spec)
    }

    /// Start `const <spec>` or `const ( ... )`.
    fn start_const_decl(&mut self) -> Result<(), ByteSpan> {
        let kw = self.0.expect(LexKind::KwConst)?;
        let decl = self.0.alloc_node(Node::ConstDeclaration, kw.start, kw.end);
        if self.0.cur().kind == LexKind::Lparen {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            self.0
                .frames
                .push(ParseFrame::Decl(DeclFrame::GroupSpecNext {
                    container: decl,
                    last_child: NONE_NODE,
                    outer_decl: decl,
                    kind: GroupDeclKind::Const,
                }));
            return Ok(());
        }
        self.0
            .frames
            .push(ParseFrame::Stmt(StmtFrame::FinishSingleChild {
                stmt: decl,
            }));
        self.start_const_spec()
    }

    /// Start one `ConstSpec`: `name [, name]* [type] [= expr_list]`.
    fn start_const_spec(&mut self) -> Result<(), ByteSpan> {
        let first = self.0.expect(LexKind::Ident)?;
        let spec = self.0.alloc_node(Node::ConstSpec, first.start, first.end);
        let mut last = NONE_NODE;
        let first_id = self.0.alloc_node(Node::Identifier, first.start, first.end);
        self.0.append_child(spec, &mut last, first_id, Role::Name);
        while self.0.cur().kind == LexKind::Comma {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            let next = self.0.expect(LexKind::Ident)?;
            let next_id = self.0.alloc_node(Node::Identifier, next.start, next.end);
            self.0.append_child(spec, &mut last, next_id, Role::Name);
        }
        if self.0.cur().kind == LexKind::Assign {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            self.0.set_op(spec, Token::Assign);
            self.0
                .frames
                .push(ParseFrame::Decl(DeclFrame::ValueSpecAfterExprList {
                    spec,
                    last_child: last,
                }));
            self.0.frames.push(ParseFrame::Expr(ExprFrame::ParseList));
            return Ok(());
        }
        if parser_types::starts_type(self.0.cur().kind) == Flag::Raised {
            self.0
                .frames
                .push(ParseFrame::Decl(DeclFrame::ConstSpecAfterType {
                    spec,
                    last_child: last,
                }));
            self.0.frames.push(ParseFrame::Type(TypeFrame::ParseType));
            return Ok(());
        }
        self.0.values.push(spec);
        Ok(())
    }

    /// Start `var <spec>` or `var ( ... )`.
    fn start_var_decl(&mut self) -> Result<(), ByteSpan> {
        let kw = self.0.expect(LexKind::KwVar)?;
        let decl = self.0.alloc_node(Node::VarDeclaration, kw.start, kw.end);
        if self.0.cur().kind == LexKind::Lparen {
            let lp = self.0.bump();
            let list = self.0.alloc_node(Node::VarSpecList, lp.start, lp.end);
            let mut decl_last = NONE_NODE;
            self.0.append_child(decl, &mut decl_last, list, Role::None);
            self.0
                .frames
                .push(ParseFrame::Decl(DeclFrame::GroupSpecNext {
                    container: list,
                    last_child: NONE_NODE,
                    outer_decl: decl,
                    kind: GroupDeclKind::Var,
                }));
            return Ok(());
        }
        self.0
            .frames
            .push(ParseFrame::Stmt(StmtFrame::FinishSingleChild {
                stmt: decl,
            }));
        self.start_var_spec()
    }

    /// Start one `VarSpec`: `name [, name]* (type [= expr_list] | = expr_list)`.
    fn start_var_spec(&mut self) -> Result<(), ByteSpan> {
        let first = self.0.expect(LexKind::Ident)?;
        let spec = self.0.alloc_node(Node::VarSpec, first.start, first.end);
        let mut last = NONE_NODE;
        let first_id = self.0.alloc_node(Node::Identifier, first.start, first.end);
        self.0.append_child(spec, &mut last, first_id, Role::Name);
        while self.0.cur().kind == LexKind::Comma {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            let next = self.0.expect(LexKind::Ident)?;
            let next_id = self.0.alloc_node(Node::Identifier, next.start, next.end);
            self.0.append_child(spec, &mut last, next_id, Role::Name);
        }
        if self.0.cur().kind == LexKind::Assign {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            self.0.set_op(spec, Token::Assign);
            self.0
                .frames
                .push(ParseFrame::Decl(DeclFrame::ValueSpecAfterExprList {
                    spec,
                    last_child: last,
                }));
            self.0.frames.push(ParseFrame::Expr(ExprFrame::ParseList));
            return Ok(());
        }
        self.0
            .frames
            .push(ParseFrame::Decl(DeclFrame::VarSpecAfterType {
                spec,
                last_child: last,
            }));
        self.0.frames.push(ParseFrame::Type(TypeFrame::ParseType));
        Ok(())
    }

    /// Start `type <spec>` or `type ( ... )`.
    fn start_type_decl(&mut self) -> Result<(), ByteSpan> {
        let kw = self.0.expect(LexKind::KwType)?;
        let decl = self.0.alloc_node(Node::TypeDeclaration, kw.start, kw.end);
        if self.0.cur().kind == LexKind::Lparen {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            self.0
                .frames
                .push(ParseFrame::Decl(DeclFrame::GroupSpecNext {
                    container: decl,
                    last_child: NONE_NODE,
                    outer_decl: decl,
                    kind: GroupDeclKind::Type,
                }));
            return Ok(());
        }
        self.0
            .frames
            .push(ParseFrame::Stmt(StmtFrame::FinishSingleChild {
                stmt: decl,
            }));
        self.start_type_spec()
    }

    /// Start one `TypeSpec` or `TypeAlias`: `Name [TParams] [=] Type`.
    fn start_type_spec(&mut self) -> Result<(), ByteSpan> {
        let name_tok = self.0.expect(LexKind::Ident)?;
        let spec = self
            .0
            .alloc_node(Node::TypeSpec, name_tok.start, name_tok.end);
        let name = self
            .0
            .alloc_node(Node::TypeIdentifier, name_tok.start, name_tok.end);
        let mut last = NONE_NODE;
        self.0.append_child(spec, &mut last, name, Role::Name);
        if self.0.cur().kind == LexKind::Lbrack
            && parser_params::is_type_param_list_in_type_spec(self.0) == Flag::Raised
        {
            self.0
                .frames
                .push(ParseFrame::Decl(DeclFrame::TypeSpecAfterTParams {
                    spec,
                    last_child: last,
                }));
            self.0
                .frames
                .push(ParseFrame::Param(ParamFrame::ParseTypeParamList));
            return Ok(());
        }
        self.continue_type_spec(spec, last);
        Ok(())
    }

    /// Continue `TypeSpec` / `TypeAlias` after optional type parameters.
    fn continue_type_spec(&mut self, spec: u32, last_child: u32) {
        if self.0.cur().kind == LexKind::Assign {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            if let Some(node) = self.0.draft.get_mut(schemas::u32_to_usize(spec)) {
                node.kind_raw = schemas::encode_node(Node::TypeAlias);
            }
        }
        self.0
            .frames
            .push(ParseFrame::Decl(DeclFrame::TypeSpecFinish {
                spec,
                last_child,
            }));
        self.0.frames.push(ParseFrame::Type(TypeFrame::ParseType));
    }

    /// Start `FunctionDeclaration` or `MethodDeclaration`.
    fn start_func_or_method(&mut self) -> Result<(), ByteSpan> {
        let kw = self.0.expect(LexKind::KwFunc)?;
        if self.0.cur().kind == LexKind::Lparen {
            let func = self.0.alloc_node(Node::MethodDeclaration, kw.start, kw.end);
            self.0
                .frames
                .push(ParseFrame::Decl(DeclFrame::MethodAfterReceiver { func }));
            self.0
                .frames
                .push(ParseFrame::Param(ParamFrame::ParseParamList));
            return Ok(());
        }
        let name_tok = self.0.expect(LexKind::Ident)?;
        let func = self
            .0
            .alloc_node(Node::FunctionDeclaration, kw.start, name_tok.end);
        let name = self
            .0
            .alloc_node(Node::Identifier, name_tok.start, name_tok.end);
        let mut last = NONE_NODE;
        self.0.append_child(func, &mut last, name, Role::Name);
        if self.0.cur().kind == LexKind::Lbrack {
            self.0
                .frames
                .push(ParseFrame::Decl(DeclFrame::FuncAfterTParams {
                    func,
                    last_child: last,
                }));
            self.0
                .frames
                .push(ParseFrame::Param(ParamFrame::ParseTypeParamList));
            return Ok(());
        }
        self.0
            .frames
            .push(ParseFrame::Decl(DeclFrame::CallableAfterParams {
                callable: func,
                last_child: last,
                body_rule: CallableBodyRule::Optional,
            }));
        self.0
            .frames
            .push(ParseFrame::Param(ParamFrame::ParseParamList));
        Ok(())
    }

    /// Handle one step of a grouped `import`/`const`/`var`/`type` `(...)` list.
    fn step_group_spec_next(
        &mut self,
        container: u32,
        last_child: u32,
        outer_decl: u32,
        kind: GroupDeclKind,
    ) -> Result<(), ByteSpan> {
        self.0.skip_asi_semis();
        while self.0.cur().kind == LexKind::Semi {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            self.0.skip_asi_semis();
        }
        if self.0.cur().kind == LexKind::Rparen {
            let rp = self.0.bump();
            self.0.set_end(container, rp.end);
            self.0.set_end(outer_decl, rp.end);
            self.0.values.push(outer_decl);
            return Ok(());
        }
        self.0
            .frames
            .push(ParseFrame::Decl(DeclFrame::GroupSpecAfter {
                container,
                last_child,
                outer_decl,
                kind,
            }));
        match kind {
            GroupDeclKind::Import => {
                let spec = self.parse_import_spec()?;
                self.0.values.push(spec);
                Ok(())
            }
            GroupDeclKind::Const => self.start_const_spec(),
            GroupDeclKind::Var => self.start_var_spec(),
            GroupDeclKind::Type => self.start_type_spec(),
        }
    }

    /// Parse optional callable `result` (`ParameterList` or `_simple_type`) then body.
    fn step_callable_result(
        &mut self,
        callable: u32,
        last_child: u32,
        body_rule: CallableBodyRule,
    ) -> Result<(), ByteSpan> {
        let next = self.0.cur().kind;
        if next == LexKind::Lparen {
            self.0
                .frames
                .push(ParseFrame::Decl(DeclFrame::CallableAfterResult {
                    callable,
                    last_child,
                    body_rule,
                }));
            self.0
                .frames
                .push(ParseFrame::Param(ParamFrame::ParseParamList));
            return Ok(());
        }
        if parser_types::starts_simple_type(next) == Flag::Raised {
            self.0
                .frames
                .push(ParseFrame::Decl(DeclFrame::CallableAfterResult {
                    callable,
                    last_child,
                    body_rule,
                }));
            self.0
                .frames
                .push(ParseFrame::Type(TypeFrame::ParseSimpleType));
            return Ok(());
        }
        self.step_callable_body(callable, last_child, body_rule)
    }

    /// Parse optional or required `{ ... }` body on a callable production.
    fn step_callable_body(
        &mut self,
        callable: u32,
        last_child: u32,
        body_rule: CallableBodyRule,
    ) -> Result<(), ByteSpan> {
        match body_rule {
            CallableBodyRule::Forbidden => {
                self.0.values.push(callable);
                Ok(())
            }
            CallableBodyRule::Optional => {
                if self.0.cur().kind == LexKind::Lbrace {
                    self.0
                        .frames
                        .push(ParseFrame::Decl(DeclFrame::CallableFinishBody {
                            callable,
                            last_child,
                        }));
                    self.0.frames.push(ParseFrame::Stmt(StmtFrame::ParseBlock));
                } else {
                    self.0.values.push(callable);
                }
                Ok(())
            }
            CallableBodyRule::Required => {
                if self.0.cur().kind != LexKind::Lbrace {
                    return Err(self.0.err_here());
                }
                self.0
                    .frames
                    .push(ParseFrame::Decl(DeclFrame::CallableFinishBody {
                        callable,
                        last_child,
                    }));
                self.0.frames.push(ParseFrame::Stmt(StmtFrame::ParseBlock));
                Ok(())
            }
        }
    }
}
