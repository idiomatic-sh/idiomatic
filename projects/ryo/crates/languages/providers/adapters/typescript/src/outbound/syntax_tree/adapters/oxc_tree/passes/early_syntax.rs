//! Pure-AST ECMAScript/TypeScript early syntax diagnostics without building `oxc_semantic`.
//!
//! Checks non-parser early syntax errors (`with` in strict mode/TypeScript, duplicate class
//! members, duplicate formal parameters, and lexical/binding redeclarations) iteratively with
//! zero `Scoping`, `SymbolTable`, `AstNodes`, or `ControlFlowGraph` construction.

use super::early_syntax_expr::EarlySyntaxExpr;
use super::early_syntax_nodes::PresentNodes;
use super::early_syntax_redecl::{self, RedeclTracker, ScopeKind, ScriptStrictness};
use super::early_syntax_redecl_bind::RedeclBinder;
use crate::domain::nodes::types::Node;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    ArrowFunctionExpression, AssignmentTarget, BindingPattern, CatchClause, Class, Declaration,
    ExportDefaultDeclarationKind, Expression, ForStatementInit, ForStatementLeft, Function,
    JSXElement, JSXFragment, Program, Statement, SwitchCase, TSEnumDeclaration, TSEnumMemberName,
    TSModuleDeclaration, TSModuleDeclarationBody, TSModuleDeclarationName, VariableDeclaration,
};
use oxc_span::SourceType;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{ByteSpan, Flag, Offset};

/// Explicit stack frame for iterative early-syntax traversal (stack-safe on arbitrary nesting).
#[derive(Clone, Copy)]
pub(super) enum VisitTask<'a> {
    /// Pop the innermost lexical/var scope frame from `RedeclTracker`.
    PopScope,
    /// Check a slice of statements inside the current scope under `strict`.
    Stmts(&'a [Statement<'a>], ScriptStrictness),
    /// Enter a `Block` scope, check its statements under `strict`, then pop.
    Block(&'a [Statement<'a>], ScriptStrictness),
    /// Enter a `StaticBlock` scope, check its statements in strict mode, then pop.
    StaticBlock(&'a [Statement<'a>]),
    /// Enter a `Switch` block scope, check all cases under `strict`, then pop.
    SwitchCases(&'a [SwitchCase<'a>], ScriptStrictness),
    /// Enter a `Catch` scope, bind parameter, check catch body under `strict`, then pop.
    Catch(&'a CatchClause<'a>, ScriptStrictness),
    /// Enter a `TsModule` scope for a TypeScript `namespace` / `module` body, then pop.
    TsModule(&'a TSModuleDeclaration<'a>, ScriptStrictness),
    /// Check one statement under `strict`.
    Stmt(&'a Statement<'a>, ScriptStrictness),
    /// Check one declaration under `strict`.
    Decl(&'a Declaration<'a>, ScriptStrictness),
    /// Check one expression under `strict`.
    Expr(&'a Expression<'a>, ScriptStrictness),
    /// Check default expressions and computed keys inside one `BindingPattern` under `strict`.
    BindingPat(&'a BindingPattern<'a>, ScriptStrictness),
    /// Check default expressions and computed keys inside one `AssignmentTarget` under `strict`.
    AssignTarget(&'a AssignmentTarget<'a>, ScriptStrictness),
    /// Check one class declaration or expression (always strict inside class body).
    Class(&'a Class<'a>),
    /// Check one function declaration or expression under enclosing `strict`.
    Function(&'a Function<'a>, ScriptStrictness),
    /// Check one arrow function expression under enclosing `strict`.
    Arrow(&'a ArrowFunctionExpression<'a>, ScriptStrictness),
    /// Check one JSX element's attribute expressions and children under `strict`.
    JsxElement(&'a JSXElement<'a>, ScriptStrictness),
    /// Check one JSX fragment's children under `strict`.
    JsxFragment(&'a JSXFragment<'a>, ScriptStrictness),
}

/// Iterative pure-AST early-syntax checker state.
pub(super) struct EarlySyntaxChecker<'a, 'out> {
    /// Source dialect (`SourceType::is_typescript`, `is_module`).
    pub(super) source_type: SourceType,
    /// Active strictness context for the task currently being processed.
    pub(super) strict: ScriptStrictness,
    /// Flat-stack lexical/binding redeclaration tracker.
    redecl: RedeclTracker<'a>,
    /// Active iterative traversal worklist.
    pub(super) stack: Vec<VisitTask<'a>>,
    /// Present `ESTree` node kinds accumulated during early-syntax traversal.
    pub(super) present: PresentNodes<'a>,
    /// Output diagnostic byte spans.
    pub(super) out: &'out mut Vec<ByteSpan>,
}

/// Whether `directives` contains a `"use strict"` prologue directive.
#[inline]
fn has_use_strict(directives: &[oxc_ast::ast::Directive<'_>]) -> Flag {
    if directives
        .iter()
        .any(|dir| dir.directive.as_str() == "use strict")
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

impl<'a> EarlySyntaxChecker<'a, '_> {
    /// Push declarator binding-pattern expressions and initializers for `var_decl`.
    pub(super) fn push_var_decl_exprs(&mut self, var_decl: &'a VariableDeclaration<'a>) {
        let strict = self.strict;
        self.present.mark(Node::VariableDeclaration);
        for decl in var_decl.declarations.iter().rev() {
            self.present.mark(Node::VariableDeclarator);
            if let Some(item) = decl.type_annotation.as_deref() {
                self.present.mark_subtree(AstKind::TSTypeAnnotation(item));
            }
            if let Some(init) = &decl.init {
                self.stack.push(VisitTask::Expr(init, strict));
            }
            self.stack.push(VisitTask::BindingPat(&decl.id, strict));
        }
    }

    /// Bind and push child items from an `ExportDefaultDeclarationKind`.
    fn push_export_default(
        &mut self,
        kind: &'a ExportDefaultDeclarationKind<'a>,
    ) -> Result<(), WalkError> {
        if let ExportDefaultDeclarationKind::FunctionDeclaration(func) = kind {
            self.redecl.bind_function_decl(func, self.out)?;
            self.stack
                .push(VisitTask::Function(func, ScriptStrictness::Strict));
        } else if let ExportDefaultDeclarationKind::ClassDeclaration(class) = kind {
            self.redecl.bind_class_decl(class, self.out)?;
            self.stack.push(VisitTask::Class(class));
        } else if let ExportDefaultDeclarationKind::TSInterfaceDeclaration(iface) = kind {
            self.present
                .mark_subtree(AstKind::TSInterfaceDeclaration(iface));
        } else if let Some(expr) = kind.as_expression() {
            self.stack
                .push(VisitTask::Expr(expr, ScriptStrictness::Strict));
        } else {
            // Exhausted `ExportDefaultDeclarationKind` variants.
        }
        Ok(())
    }

    /// Push child statements/expressions of a loop, `switch`, or `try` statement.
    fn push_control_stmt(&mut self, stmt: &'a Statement<'a>) -> Result<(), WalkError> {
        let strict = self.strict;
        if let Statement::WhileStatement(whl) = stmt {
            self.present.mark(Node::WhileStatement);
            self.stack.push(VisitTask::Stmt(&whl.body, strict));
            self.stack.push(VisitTask::Expr(&whl.test, strict));
        } else if let Statement::DoWhileStatement(dowhl) = stmt {
            self.present.mark(Node::DoWhileStatement);
            self.stack.push(VisitTask::Expr(&dowhl.test, strict));
            self.stack.push(VisitTask::Stmt(&dowhl.body, strict));
        } else if let Statement::ForStatement(for_stmt) = stmt {
            self.present.mark(Node::ForStatement);
            self.redecl.enter_scope(ScopeKind::Block, strict)?;
            self.stack.push(VisitTask::PopScope);
            self.stack.push(VisitTask::Stmt(&for_stmt.body, strict));
            if let Some(update) = &for_stmt.update {
                self.stack.push(VisitTask::Expr(update, strict));
            }
            if let Some(test) = &for_stmt.test {
                self.stack.push(VisitTask::Expr(test, strict));
            }
            if let Some(init) = &for_stmt.init {
                if let ForStatementInit::VariableDeclaration(var_decl) = init {
                    self.redecl.bind_var_decl(var_decl, self.out)?;
                    self.push_var_decl_exprs(var_decl);
                } else if let Some(init_expr) = init.as_expression() {
                    self.stack.push(VisitTask::Expr(init_expr, strict));
                } else {
                    // Other init forms carry no nested classes or functions.
                }
            }
        } else if let Statement::ForInStatement(for_in) = stmt {
            self.present.mark(Node::ForInStatement);
            self.redecl.enter_scope(ScopeKind::Block, strict)?;
            self.stack.push(VisitTask::PopScope);
            self.stack.push(VisitTask::Stmt(&for_in.body, strict));
            self.stack.push(VisitTask::Expr(&for_in.right, strict));
            if let ForStatementLeft::VariableDeclaration(var_decl) = &for_in.left {
                self.redecl.bind_var_decl(var_decl, self.out)?;
                self.push_var_decl_exprs(var_decl);
            } else if let Some(target) = for_in.left.as_assignment_target() {
                self.stack.push(VisitTask::AssignTarget(target, strict));
            } else {
                // Exhausted `ForStatementLeft` forms.
            }
        } else if let Statement::ForOfStatement(for_of) = stmt {
            self.present.mark(Node::ForOfStatement);
            self.redecl.enter_scope(ScopeKind::Block, strict)?;
            self.stack.push(VisitTask::PopScope);
            self.stack.push(VisitTask::Stmt(&for_of.body, strict));
            self.stack.push(VisitTask::Expr(&for_of.right, strict));
            if let ForStatementLeft::VariableDeclaration(var_decl) = &for_of.left {
                self.redecl.bind_var_decl(var_decl, self.out)?;
                self.push_var_decl_exprs(var_decl);
            } else if let Some(target) = for_of.left.as_assignment_target() {
                self.stack.push(VisitTask::AssignTarget(target, strict));
            } else {
                // Exhausted `ForStatementLeft` forms.
            }
        } else if let Statement::SwitchStatement(sw) = stmt {
            self.present.mark(Node::SwitchStatement);
            if !sw.cases.is_empty() {
                self.present.mark(Node::SwitchCase);
            }
            self.stack.push(VisitTask::SwitchCases(&sw.cases, strict));
            self.stack.push(VisitTask::Expr(&sw.discriminant, strict));
        } else if let Statement::TryStatement(try_stmt) = stmt {
            self.present.mark(Node::TryStatement);
            self.present.mark(Node::BlockStatement);
            if let Some(fin) = &try_stmt.finalizer {
                self.stack.push(VisitTask::Block(&fin.body, strict));
            }
            if let Some(handler) = &try_stmt.handler {
                self.present.mark(Node::CatchClause);
                self.stack.push(VisitTask::Catch(handler, strict));
            }
            self.stack
                .push(VisitTask::Block(&try_stmt.block.body, strict));
        } else {
            // Unreachable for callers passing only loop, switch, or try statements.
        }
        Ok(())
    }

    /// Push a direct branch of an `IfStatement`, handling Annex B sloppy-mode `if (c) function f() {}`.
    fn push_if_branch(&mut self, branch: &'a Statement<'a>) -> Result<(), WalkError> {
        let strict = self.strict;
        if let Statement::FunctionDeclaration(func) = branch {
            self.redecl.bind_if_branch_function_decl(func, self.out)?;
            self.stack.push(VisitTask::Function(func, strict));
            return Ok(());
        }
        self.stack.push(VisitTask::Stmt(branch, strict));
        Ok(())
    }

    /// Push child statements/expressions of `stmt` and check bindings + strict-mode `with`.
    fn visit_stmt(&mut self, stmt: &'a Statement<'a>) -> Result<(), WalkError> {
        let strict = self.strict;
        match stmt {
            Statement::WithStatement(with_stmt) => {
                self.present.mark(Node::WithStatement);
                if strict == ScriptStrictness::Strict || self.source_type.is_typescript() {
                    self.out.push(ByteSpan {
                        start: Offset::from(with_stmt.span.start),
                        end: Offset::from(with_stmt.span.start.saturating_add(4)),
                    });
                }
                self.stack.push(VisitTask::Stmt(&with_stmt.body, strict));
                self.stack.push(VisitTask::Expr(&with_stmt.object, strict));
            }
            Statement::BlockStatement(block) => {
                self.present.mark(Node::BlockStatement);
                self.stack.push(VisitTask::Block(&block.body, strict));
            }
            Statement::ExpressionStatement(expr_stmt) => {
                self.present.mark(Node::ExpressionStatement);
                self.stack
                    .push(VisitTask::Expr(&expr_stmt.expression, strict));
            }
            Statement::ReturnStatement(ret) => {
                self.present.mark(Node::ReturnStatement);
                if let Some(arg) = &ret.argument {
                    self.stack.push(VisitTask::Expr(arg, strict));
                }
            }
            Statement::ThrowStatement(throw_stmt) => {
                self.present.mark(Node::ThrowStatement);
                self.stack
                    .push(VisitTask::Expr(&throw_stmt.argument, strict));
            }
            Statement::IfStatement(if_stmt) => {
                self.present.mark(Node::IfStatement);
                if let Some(alt) = &if_stmt.alternate {
                    self.push_if_branch(alt)?;
                }
                self.push_if_branch(&if_stmt.consequent)?;
                self.stack.push(VisitTask::Expr(&if_stmt.test, strict));
            }
            Statement::WhileStatement(_)
            | Statement::DoWhileStatement(_)
            | Statement::ForStatement(_)
            | Statement::ForInStatement(_)
            | Statement::ForOfStatement(_)
            | Statement::SwitchStatement(_)
            | Statement::TryStatement(_) => self.push_control_stmt(stmt)?,
            Statement::LabeledStatement(labeled) => {
                self.present.mark(Node::LabeledStatement);
                self.present.mark(Node::Identifier);
                self.stack.push(VisitTask::Stmt(&labeled.body, strict));
            }
            Statement::FunctionDeclaration(func) => {
                self.redecl.bind_function_decl(func, self.out)?;
                self.stack.push(VisitTask::Function(func, strict));
            }
            Statement::ClassDeclaration(class) => {
                self.redecl.bind_class_decl(class, self.out)?;
                self.stack.push(VisitTask::Class(class));
            }
            Statement::VariableDeclaration(var_decl) => {
                self.redecl.bind_var_decl(var_decl, self.out)?;
                self.push_var_decl_exprs(var_decl);
            }
            Statement::ExportDefaultDeclaration(exp) => {
                self.present.mark(Node::ExportDefaultDeclaration);
                self.push_export_default(&exp.declaration)?;
            }
            Statement::ExportNamedDeclaration(exp) => {
                self.present.mark_export_named(exp);
                if let Some(decl) = &exp.declaration {
                    self.stack
                        .push(VisitTask::Decl(decl, ScriptStrictness::Strict));
                }
            }
            Statement::ImportDeclaration(_)
            | Statement::TSImportEqualsDeclaration(_)
            | Statement::TSTypeAliasDeclaration(_)
            | Statement::TSInterfaceDeclaration(_)
            | Statement::TSEnumDeclaration(_)
            | Statement::TSModuleDeclaration(_)
            | Statement::TSGlobalDeclaration(_) => self.visit_ts_or_import_stmt(stmt)?,
            Statement::TSExportAssignment(exp) => {
                self.present.mark(Node::TSExportAssignment);
                self.stack.push(VisitTask::Expr(&exp.expression, strict));
            }
            Statement::BreakStatement(_)
            | Statement::ContinueStatement(_)
            | Statement::DebuggerStatement(_)
            | Statement::EmptyStatement(_)
            | Statement::ExportAllDeclaration(_)
            | Statement::TSNamespaceExportDeclaration(_) => self.mark_leaf_stmt(stmt),
        }
        Ok(())
    }

    /// Mark leaf/terminal statements that push no child tasks.
    fn mark_leaf_stmt(&mut self, stmt: &Statement<'_>) {
        match stmt {
            Statement::BreakStatement(brk) => {
                self.present.mark(Node::BreakStatement);
                if brk.label.is_some() {
                    self.present.mark(Node::Identifier);
                }
            }
            Statement::ContinueStatement(cont) => {
                self.present.mark(Node::ContinueStatement);
                if cont.label.is_some() {
                    self.present.mark(Node::Identifier);
                }
            }
            Statement::DebuggerStatement(_) => self.present.mark(Node::DebuggerStatement),
            Statement::EmptyStatement(_) => self.present.mark(Node::EmptyStatement),
            Statement::ExportAllDeclaration(exp) => self.present.mark_export_all(exp),
            Statement::TSNamespaceExportDeclaration(_) => {
                self.present.mark(Node::TSNamespaceExportDeclaration);
                self.present.mark(Node::Identifier);
            }
            Statement::BlockStatement(_)
            | Statement::DoWhileStatement(_)
            | Statement::ExpressionStatement(_)
            | Statement::ForInStatement(_)
            | Statement::ForOfStatement(_)
            | Statement::ForStatement(_)
            | Statement::IfStatement(_)
            | Statement::LabeledStatement(_)
            | Statement::ReturnStatement(_)
            | Statement::SwitchStatement(_)
            | Statement::ThrowStatement(_)
            | Statement::TryStatement(_)
            | Statement::WhileStatement(_)
            | Statement::WithStatement(_)
            | Statement::VariableDeclaration(_)
            | Statement::FunctionDeclaration(_)
            | Statement::ClassDeclaration(_)
            | Statement::TSTypeAliasDeclaration(_)
            | Statement::TSInterfaceDeclaration(_)
            | Statement::TSEnumDeclaration(_)
            | Statement::TSModuleDeclaration(_)
            | Statement::TSGlobalDeclaration(_)
            | Statement::TSImportEqualsDeclaration(_)
            | Statement::ImportDeclaration(_)
            | Statement::ExportDefaultDeclaration(_)
            | Statement::ExportNamedDeclaration(_)
            | Statement::TSExportAssignment(_) => {}
        }
    }

    /// Bind and traverse import or TypeScript-specific declaration statements.
    fn visit_ts_or_import_stmt(&mut self, stmt: &'a Statement<'a>) -> Result<(), WalkError> {
        let strict = self.strict;
        if let Statement::ImportDeclaration(imp) = stmt {
            self.present.mark_import_decl(imp);
            RedeclBinder(&mut self.redecl).bind_import_decl(imp, self.out)?;
        } else if let Statement::TSImportEqualsDeclaration(imp) = stmt {
            self.present.mark_ts_import_equals(imp);
            RedeclBinder(&mut self.redecl).bind_ts_import_equals(imp, self.out)?;
        } else if let Statement::TSTypeAliasDeclaration(alias) = stmt {
            self.present
                .mark_subtree(AstKind::TSTypeAliasDeclaration(alias));
            RedeclBinder(&mut self.redecl).bind_ts_type_alias(alias, self.out)?;
        } else if let Statement::TSInterfaceDeclaration(iface) = stmt {
            self.present
                .mark_subtree(AstKind::TSInterfaceDeclaration(iface));
            RedeclBinder(&mut self.redecl).bind_ts_interface(iface, self.out)?;
        } else if let Statement::TSEnumDeclaration(en) = stmt {
            self.present.mark_ts_enum(en);
            RedeclBinder(&mut self.redecl).bind_ts_enum(en, self.out)?;
            self.push_ts_enum_exprs(en, strict);
        } else if let Statement::TSModuleDeclaration(module_decl) = stmt {
            self.mark_ts_module_header(module_decl);
            RedeclBinder(&mut self.redecl).bind_ts_module(module_decl, self.out)?;
            self.stack.push(VisitTask::TsModule(module_decl, strict));
        } else if let Statement::TSGlobalDeclaration(global_decl) = stmt {
            self.present.mark(Node::TSModuleDeclaration);
            self.present.mark(Node::Identifier);
            self.present.mark(Node::TSModuleBlock);
            if !global_decl.body.directives.is_empty() {
                self.present.mark(Node::ExpressionStatement);
                self.present.mark(Node::Literal);
            }
            self.redecl.enter_scope(ScopeKind::TsModule, strict)?;
            self.stack.push(VisitTask::PopScope);
            self.stack
                .push(VisitTask::Stmts(&global_decl.body.body, strict));
        } else {
            // Unreachable for callers passing only TS/import declaration statements.
        }
        Ok(())
    }

    /// Mark the header kinds (`TSModuleDeclaration` + id) of a `TSModuleDeclaration`.
    #[inline]
    fn mark_ts_module_header(&mut self, module_decl: &TSModuleDeclaration<'_>) {
        self.present.mark(Node::TSModuleDeclaration);
        match &module_decl.id {
            TSModuleDeclarationName::Identifier(_) => self.present.mark(Node::Identifier),
            TSModuleDeclarationName::StringLiteral(_) => self.present.mark(Node::Literal),
        }
    }

    /// Push executable member expressions of a `TSEnumDeclaration` onto `self.stack` in reverse source order.
    pub(super) fn push_ts_enum_exprs(
        &mut self,
        en: &'a TSEnumDeclaration<'a>,
        strict: ScriptStrictness,
    ) {
        for member in en.body.members.iter().rev() {
            if let Some(init) = &member.initializer {
                self.stack.push(VisitTask::Expr(init, strict));
            }
            if let TSEnumMemberName::ComputedTemplateString(tpl) = &member.id {
                self.stack.extend(
                    tpl.expressions
                        .iter()
                        .rev()
                        .map(|expr| VisitTask::Expr(expr, strict)),
                );
            }
        }
    }

    /// Push decorator expressions onto `self.stack` in reverse source order.
    pub(super) fn push_decorators(
        &mut self,
        decorators: &'a [oxc_ast::ast::Decorator<'a>],
        strict: ScriptStrictness,
    ) {
        self.stack.extend(
            decorators
                .iter()
                .rev()
                .map(|dec| VisitTask::Expr(&dec.expression, strict)),
        );
    }

    /// Push child items of a `Class` and check its body for duplicate class elements.
    fn visit_class(&mut self, class: &'a Class<'a>) -> Result<(), WalkError> {
        self.present.mark_class_header(class);
        super::early_syntax_expr::ClassBodyHelper(self).check_class_body(&class.body);
        self.redecl
            .enter_scope(ScopeKind::Block, ScriptStrictness::Strict)?;
        self.stack.push(VisitTask::PopScope);
        super::early_syntax_expr::ClassBodyHelper(self).push_class_elements(&class.body);
        if let Some(super_class) = &class.super_class {
            self.stack
                .push(VisitTask::Expr(super_class, ScriptStrictness::Strict));
        }
        self.push_decorators(&class.decorators, ScriptStrictness::Strict);
        Ok(())
    }

    /// Bind and push child items of a `Declaration`.
    fn visit_decl(&mut self, decl: &'a Declaration<'a>) -> Result<(), WalkError> {
        let strict = self.strict;
        match decl {
            Declaration::FunctionDeclaration(func) => {
                self.redecl.bind_function_decl(func, self.out)?;
                self.stack.push(VisitTask::Function(func, strict));
            }
            Declaration::ClassDeclaration(class) => {
                self.redecl.bind_class_decl(class, self.out)?;
                self.stack.push(VisitTask::Class(class));
            }
            Declaration::VariableDeclaration(var_decl) => {
                self.redecl.bind_var_decl(var_decl, self.out)?;
                self.push_var_decl_exprs(var_decl);
            }
            Declaration::TSModuleDeclaration(module_decl) => {
                self.mark_ts_module_header(module_decl);
                RedeclBinder(&mut self.redecl).bind_ts_module(module_decl, self.out)?;
                self.stack.push(VisitTask::TsModule(module_decl, strict));
            }
            Declaration::TSGlobalDeclaration(global_decl) => {
                self.present.mark(Node::TSModuleDeclaration);
                self.present.mark(Node::Identifier);
                self.present.mark(Node::TSModuleBlock);
                if !global_decl.body.directives.is_empty() {
                    self.present.mark(Node::ExpressionStatement);
                    self.present.mark(Node::Literal);
                }
                self.redecl.enter_scope(ScopeKind::TsModule, strict)?;
                self.stack.push(VisitTask::PopScope);
                self.stack
                    .push(VisitTask::Stmts(&global_decl.body.body, strict));
            }
            Declaration::TSTypeAliasDeclaration(alias) => {
                self.present
                    .mark_subtree(AstKind::TSTypeAliasDeclaration(alias));
                RedeclBinder(&mut self.redecl).bind_ts_type_alias(alias, self.out)?;
            }
            Declaration::TSInterfaceDeclaration(iface) => {
                self.present
                    .mark_subtree(AstKind::TSInterfaceDeclaration(iface));
                RedeclBinder(&mut self.redecl).bind_ts_interface(iface, self.out)?;
            }
            Declaration::TSEnumDeclaration(en) => {
                self.present.mark_ts_enum(en);
                RedeclBinder(&mut self.redecl).bind_ts_enum(en, self.out)?;
                self.push_ts_enum_exprs(en, strict);
            }
            Declaration::TSImportEqualsDeclaration(imp) => {
                self.present.mark_ts_import_equals(imp);
                RedeclBinder(&mut self.redecl).bind_ts_import_equals(imp, self.out)?;
            }
        }
        Ok(())
    }

    /// Queue formal parameter default initializers and nested binding-pattern expressions.
    fn push_param_exprs(
        &mut self,
        params: &'a oxc_ast::ast::FormalParameters<'a>,
        strict: ScriptStrictness,
    ) {
        if let Some(rest) = &params.rest {
            if let Some(item) = rest.type_annotation.as_deref() {
                self.present.mark_subtree(AstKind::TSTypeAnnotation(item));
            }
            self.present.mark(Node::RestElement);
            if !rest.decorators.is_empty() {
                self.present.mark(Node::Decorator);
            }
            self.stack
                .push(VisitTask::BindingPat(&rest.rest.argument, strict));
            self.push_decorators(&rest.decorators, strict);
        }
        for param in params.items.iter().rev() {
            if super::child_stmt::parameter_property(param) == Flag::Raised {
                self.present.mark(Node::TSParameterProperty);
            }
            if let Some(item) = param.type_annotation.as_deref() {
                self.present.mark_subtree(AstKind::TSTypeAnnotation(item));
            }
            if let Some(init) = &param.initializer {
                self.present.mark(Node::AssignmentPattern);
                self.stack.push(VisitTask::Expr(init, strict));
            }
            if !param.decorators.is_empty() {
                self.present.mark(Node::Decorator);
            }
            self.stack
                .push(VisitTask::BindingPat(&param.pattern, strict));
            self.push_decorators(&param.decorators, strict);
        }
    }

    /// Enter a `Function` scope, check parameter bindings/defaults, and queue its body.
    fn visit_function(
        &mut self,
        func: &'a Function<'a>,
        strict: ScriptStrictness,
    ) -> Result<(), WalkError> {
        if func.is_typescript_syntax() {
            self.present.mark_subtree(AstKind::Function(func));
            return early_syntax_redecl::check_signature_params(&func.params, self.out);
        }
        self.present.mark_function_header(func);
        let inner_strict = if strict == ScriptStrictness::Strict
            || func
                .body
                .as_ref()
                .is_some_and(|body| has_use_strict(&body.directives) == Flag::Raised)
        {
            ScriptStrictness::Strict
        } else {
            ScriptStrictness::Sloppy
        };
        self.redecl.enter_scope(ScopeKind::Function, inner_strict)?;
        self.stack.push(VisitTask::PopScope);
        RedeclBinder(&mut self.redecl).bind_formal_params(&func.params, inner_strict, self.out)?;
        if let Some(body) = &func.body {
            self.stack
                .push(VisitTask::Stmts(&body.statements, inner_strict));
        }
        self.push_param_exprs(&func.params, inner_strict);
        Ok(())
    }

    /// Enter an `ArrowFunctionExpression` scope, check parameter bindings/defaults, and queue its body.
    fn visit_arrow(
        &mut self,
        arrow: &'a ArrowFunctionExpression<'a>,
        strict: ScriptStrictness,
    ) -> Result<(), WalkError> {
        self.present.mark_arrow_header(arrow);
        let inner_strict = if strict == ScriptStrictness::Strict
            || has_use_strict(&arrow.body.directives) == Flag::Raised
        {
            ScriptStrictness::Strict
        } else {
            ScriptStrictness::Sloppy
        };
        self.redecl.enter_scope(ScopeKind::Function, inner_strict)?;
        self.stack.push(VisitTask::PopScope);
        RedeclBinder(&mut self.redecl).bind_formal_params(&arrow.params, inner_strict, self.out)?;
        if let Some(expr) = arrow.get_expression() {
            self.stack.push(VisitTask::Expr(expr, inner_strict));
        } else {
            self.stack
                .push(VisitTask::Stmts(&arrow.body.statements, inner_strict));
        }
        self.push_param_exprs(&arrow.params, inner_strict);
        Ok(())
    }

    /// Process one popped `VisitTask` from `self.stack`.
    pub(super) fn step_task(&mut self, task: VisitTask<'a>) -> Result<(), WalkError> {
        match task {
            VisitTask::PopScope => self.redecl.pop_scope()?,
            VisitTask::Stmts(stmts, strict) => {
                self.stack
                    .extend(stmts.iter().rev().map(|stmt| VisitTask::Stmt(stmt, strict)));
            }
            VisitTask::Block(stmts, strict) => {
                self.redecl.enter_scope(ScopeKind::Block, strict)?;
                self.stack.push(VisitTask::PopScope);
                self.stack.push(VisitTask::Stmts(stmts, strict));
            }
            VisitTask::StaticBlock(stmts) => {
                self.redecl
                    .enter_scope(ScopeKind::StaticBlock, ScriptStrictness::Strict)?;
                self.stack.push(VisitTask::PopScope);
                self.stack
                    .push(VisitTask::Stmts(stmts, ScriptStrictness::Strict));
            }
            VisitTask::SwitchCases(cases, strict) => {
                self.redecl.enter_scope(ScopeKind::Block, strict)?;
                self.stack.push(VisitTask::PopScope);
                for case in cases.iter().rev() {
                    self.stack.push(VisitTask::Stmts(&case.consequent, strict));
                    if let Some(test) = &case.test {
                        self.stack.push(VisitTask::Expr(test, strict));
                    }
                }
            }
            VisitTask::Catch(handler, strict) => {
                self.redecl.enter_scope(ScopeKind::Catch, strict)?;
                self.stack.push(VisitTask::PopScope);
                self.stack
                    .push(VisitTask::Stmts(&handler.body.body, strict));
                if let Some(param) = &handler.param {
                    if let Some(item) = param.type_annotation.as_deref() {
                        self.present.mark_subtree(AstKind::TSTypeAnnotation(item));
                    }
                    RedeclBinder(&mut self.redecl).bind_catch_param(param, self.out)?;
                    self.stack
                        .push(VisitTask::BindingPat(&param.pattern, strict));
                }
            }
            VisitTask::TsModule(module_decl, strict) => {
                self.visit_ts_module(module_decl, strict)?;
            }
            VisitTask::Stmt(stmt, strict) => {
                self.strict = strict;
                self.visit_stmt(stmt)?;
            }
            VisitTask::Decl(decl, strict) => {
                self.strict = strict;
                self.visit_decl(decl)?;
            }
            VisitTask::Expr(expr, strict) => {
                self.strict = strict;
                EarlySyntaxExpr(self).push_expr_children(expr);
            }
            VisitTask::BindingPat(pat, strict) => {
                self.strict = strict;
                EarlySyntaxExpr(self).push_binding_pattern_children(pat);
            }
            VisitTask::AssignTarget(target, strict) => {
                self.strict = strict;
                EarlySyntaxExpr(self).push_assignment_target_children(target);
            }
            VisitTask::Class(class) => self.visit_class(class)?,
            VisitTask::Function(func, strict) => self.visit_function(func, strict)?,
            VisitTask::Arrow(arrow, strict) => self.visit_arrow(arrow, strict)?,
            VisitTask::JsxElement(elem, strict) => {
                self.strict = strict;
                EarlySyntaxExpr(self).visit_jsx_element(elem);
            }
            VisitTask::JsxFragment(frag, strict) => {
                self.present.mark(Node::JSXFragment);
                self.present.mark(Node::JSXOpeningFragment);
                self.present.mark(Node::JSXClosingFragment);
                self.strict = strict;
                EarlySyntaxExpr(self).push_jsx_children(&frag.children);
            }
        }
        Ok(())
    }

    /// Enter a `TsModule` scope for a namespace block or nested dotted namespace declaration.
    fn visit_ts_module(
        &mut self,
        module_decl: &'a TSModuleDeclaration<'a>,
        strict: ScriptStrictness,
    ) -> Result<(), WalkError> {
        let Some(body) = &module_decl.body else {
            return Ok(());
        };
        match body {
            TSModuleDeclarationBody::TSModuleBlock(block) => {
                self.present.mark(Node::TSModuleBlock);
                if !block.directives.is_empty() {
                    self.present.mark(Node::ExpressionStatement);
                    self.present.mark(Node::Literal);
                }
                let inner_strict = if strict == ScriptStrictness::Strict
                    || has_use_strict(&block.directives) == Flag::Raised
                {
                    ScriptStrictness::Strict
                } else {
                    ScriptStrictness::Sloppy
                };
                self.redecl.enter_scope(ScopeKind::TsModule, inner_strict)?;
                self.stack.push(VisitTask::PopScope);
                self.stack.push(VisitTask::Stmts(&block.body, inner_strict));
            }
            TSModuleDeclarationBody::TSModuleDeclaration(inner) => {
                self.mark_ts_module_header(inner);
                self.redecl.enter_scope(ScopeKind::TsModule, strict)?;
                self.stack.push(VisitTask::PopScope);
                RedeclBinder(&mut self.redecl).bind_ts_module(inner, self.out)?;
                self.stack.push(VisitTask::TsModule(inner, strict));
            }
        }
        Ok(())
    }
}

/// Collect pure-AST early syntax diagnostics into `out` and return the sound absent-node `KindMask`.
pub(in super::super) fn collect(
    program: &Program<'_>,
    out: &mut Vec<ByteSpan>,
) -> Result<KindMask, WalkError> {
    out.clear();
    let mut present = PresentNodes::empty(Offset::from(program.span.end));
    present.mark(Node::Program);
    if !program.directives.is_empty() {
        present.mark(Node::ExpressionStatement);
        present.mark(Node::Literal);
    }
    if program.body.is_empty() {
        return Ok(present.into_absent_mask());
    }
    let root_strict =
        if program.source_type.is_module() || has_use_strict(&program.directives) == Flag::Raised {
            ScriptStrictness::Strict
        } else {
            ScriptStrictness::Sloppy
        };
    let mut checker = EarlySyntaxChecker {
        source_type: program.source_type,
        strict: root_strict,
        redecl: RedeclTracker::new(program.source_type, root_strict),
        stack: Vec::with_capacity(32),
        present,
        out,
    };
    checker
        .stack
        .push(VisitTask::Stmts(&program.body, root_strict));
    while let Some(task) = checker.stack.pop() {
        checker.step_task(task)?;
    }
    Ok(checker.present.into_absent_mask())
}
