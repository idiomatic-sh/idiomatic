//! Pure-AST ECMAScript/TypeScript early syntax diagnostics without building `oxc_semantic`.
//!
//! Checks non-parser early syntax errors (`with` in strict mode/TypeScript, duplicate class
//! members, duplicate formal parameters, and lexical/binding redeclarations) iteratively with
//! zero `Scoping`, `SymbolTable`, `AstNodes`, or `ControlFlowGraph` construction.

use super::early_syntax_expr;
use super::early_syntax_redecl::{self, RedeclTracker, ScopeKind, ScriptStrictness};
use super::early_syntax_redecl_bind::{self, ModuleInstCache};
use oxc_ast::ast::{
    ArrowFunctionExpression, AssignmentTarget, BindingPattern, CatchClause, Class, ClassElement,
    Declaration, ExportDefaultDeclarationKind, Expression, ForStatementInit, ForStatementLeft,
    Function, JSXElement, JSXFragment, Program, Statement, SwitchCase, TSModuleDeclaration,
    TSModuleDeclarationBody, VariableDeclaration,
};
use oxc_span::SourceType;
use ryo_language::connection::errors::WalkError;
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
    /// Memoized `TSModuleDeclaration` value-instantiation cache keyed by arena address (O(N) total).
    module_instantiated: ModuleInstCache,
    /// Active iterative traversal worklist.
    pub(super) stack: Vec<VisitTask<'a>>,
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
    fn push_var_decl_exprs(&mut self, var_decl: &'a VariableDeclaration<'a>) {
        let strict = self.strict;
        for decl in var_decl.declarations.iter().rev() {
            if let Some(init) = &decl.init {
                self.stack.push(VisitTask::Expr(init, strict));
            }
            self.stack.push(VisitTask::BindingPat(&decl.id, strict));
        }
    }

    /// Bind and push child expressions from a `ForStatementInit`.
    fn push_for_init(&mut self, init: &'a ForStatementInit<'a>) -> Result<(), WalkError> {
        let strict = self.strict;
        if let ForStatementInit::VariableDeclaration(var_decl) = init {
            self.redecl.bind_var_decl(var_decl, self.out)?;
            self.push_var_decl_exprs(var_decl);
        } else if let Some(init_expr) = init.as_expression() {
            self.stack.push(VisitTask::Expr(init_expr, strict));
        } else {
            // Other init forms carry no nested classes or functions.
        }
        Ok(())
    }

    /// Bind and push child items from a `ForStatementLeft`.
    fn bind_for_left(&mut self, left: &'a ForStatementLeft<'a>) -> Result<(), WalkError> {
        let strict = self.strict;
        if let ForStatementLeft::VariableDeclaration(var_decl) = left {
            self.redecl.bind_var_decl(var_decl, self.out)?;
            self.push_var_decl_exprs(var_decl);
        } else if let Some(target) = left.as_assignment_target() {
            self.stack.push(VisitTask::AssignTarget(target, strict));
        } else {
            // Exhausted `ForStatementLeft` forms.
        }
        Ok(())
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
        } else if let Some(expr) = kind.as_expression() {
            self.stack
                .push(VisitTask::Expr(expr, ScriptStrictness::Strict));
        } else {
            // Type-only default exports carry no executable statements or class bodies.
        }
        Ok(())
    }

    /// Push child statements/expressions of a loop, `switch`, or `try` statement.
    fn push_control_stmt(&mut self, stmt: &'a Statement<'a>) -> Result<(), WalkError> {
        let strict = self.strict;
        if let Statement::WhileStatement(whl) = stmt {
            self.stack.push(VisitTask::Stmt(&whl.body, strict));
            self.stack.push(VisitTask::Expr(&whl.test, strict));
        } else if let Statement::DoWhileStatement(dowhl) = stmt {
            self.stack.push(VisitTask::Expr(&dowhl.test, strict));
            self.stack.push(VisitTask::Stmt(&dowhl.body, strict));
        } else if let Statement::ForStatement(for_stmt) = stmt {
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
                self.push_for_init(init)?;
            }
        } else if let Statement::ForInStatement(for_in) = stmt {
            self.redecl.enter_scope(ScopeKind::Block, strict)?;
            self.stack.push(VisitTask::PopScope);
            self.stack.push(VisitTask::Stmt(&for_in.body, strict));
            self.stack.push(VisitTask::Expr(&for_in.right, strict));
            self.bind_for_left(&for_in.left)?;
        } else if let Statement::ForOfStatement(for_of) = stmt {
            self.redecl.enter_scope(ScopeKind::Block, strict)?;
            self.stack.push(VisitTask::PopScope);
            self.stack.push(VisitTask::Stmt(&for_of.body, strict));
            self.stack.push(VisitTask::Expr(&for_of.right, strict));
            self.bind_for_left(&for_of.left)?;
        } else if let Statement::SwitchStatement(sw) = stmt {
            self.stack.push(VisitTask::SwitchCases(&sw.cases, strict));
            self.stack.push(VisitTask::Expr(&sw.discriminant, strict));
        } else if let Statement::TryStatement(try_stmt) = stmt {
            if let Some(fin) = &try_stmt.finalizer {
                self.stack.push(VisitTask::Block(&fin.body, strict));
            }
            if let Some(handler) = &try_stmt.handler {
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
                self.stack.push(VisitTask::Block(&block.body, strict));
            }
            Statement::ExpressionStatement(expr_stmt) => {
                self.stack
                    .push(VisitTask::Expr(&expr_stmt.expression, strict));
            }
            Statement::ReturnStatement(ret) => {
                if let Some(arg) = &ret.argument {
                    self.stack.push(VisitTask::Expr(arg, strict));
                }
            }
            Statement::ThrowStatement(throw_stmt) => {
                self.stack
                    .push(VisitTask::Expr(&throw_stmt.argument, strict));
            }
            Statement::IfStatement(if_stmt) => {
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
                self.push_export_default(&exp.declaration)?;
            }
            Statement::ExportNamedDeclaration(exp) => {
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
                self.stack.push(VisitTask::Expr(&exp.expression, strict));
            }
            Statement::BreakStatement(_)
            | Statement::ContinueStatement(_)
            | Statement::DebuggerStatement(_)
            | Statement::EmptyStatement(_)
            | Statement::ExportAllDeclaration(_)
            | Statement::TSNamespaceExportDeclaration(_) => {}
        }
        Ok(())
    }

    /// Bind and traverse import or TypeScript-specific declaration statements.
    fn visit_ts_or_import_stmt(&mut self, stmt: &'a Statement<'a>) -> Result<(), WalkError> {
        let strict = self.strict;
        if let Statement::ImportDeclaration(imp) = stmt {
            early_syntax_redecl_bind::bind_import_decl(&mut self.redecl, imp, self.out)?;
        } else if let Statement::TSImportEqualsDeclaration(imp) = stmt {
            early_syntax_redecl_bind::bind_ts_import_equals(&mut self.redecl, imp, self.out)?;
        } else if let Statement::TSTypeAliasDeclaration(alias) = stmt {
            early_syntax_redecl_bind::bind_ts_type_alias(&mut self.redecl, alias, self.out)?;
        } else if let Statement::TSInterfaceDeclaration(iface) = stmt {
            early_syntax_redecl_bind::bind_ts_interface(&mut self.redecl, iface, self.out)?;
        } else if let Statement::TSEnumDeclaration(en) = stmt {
            early_syntax_redecl_bind::bind_ts_enum(&mut self.redecl, en, self.out)?;
        } else if let Statement::TSModuleDeclaration(module_decl) = stmt {
            early_syntax_redecl_bind::bind_ts_module(
                &mut self.redecl,
                module_decl,
                &mut self.module_instantiated,
                self.out,
            )?;
            self.stack.push(VisitTask::TsModule(module_decl, strict));
        } else if let Statement::TSGlobalDeclaration(global_decl) = stmt {
            self.redecl.enter_scope(ScopeKind::TsModule, strict)?;
            self.stack.push(VisitTask::PopScope);
            self.stack
                .push(VisitTask::Stmts(&global_decl.body.body, strict));
        } else {
            // Unreachable for callers passing only TS/import declaration statements.
        }
        Ok(())
    }

    /// Push decorator expressions onto `self.stack` in reverse source order.
    fn push_decorators(
        &mut self,
        decorators: &'a [oxc_ast::ast::Decorator<'a>],
        strict: ScriptStrictness,
    ) {
        for dec in decorators.iter().rev() {
            self.stack.push(VisitTask::Expr(&dec.expression, strict));
        }
    }

    /// Push child items of a `Class` and check its body for duplicate class elements.
    fn visit_class(&mut self, class: &'a Class<'a>) -> Result<(), WalkError> {
        early_syntax_expr::check_class_body(self, &class.body);
        self.redecl
            .enter_scope(ScopeKind::Block, ScriptStrictness::Strict)?;
        self.stack.push(VisitTask::PopScope);
        for elem in class.body.body.iter().rev() {
            match elem {
                ClassElement::MethodDefinition(method) => {
                    self.stack
                        .push(VisitTask::Function(&method.value, ScriptStrictness::Strict));
                    if method.computed
                        && let Some(key_expr) = method.key.as_expression()
                    {
                        self.stack
                            .push(VisitTask::Expr(key_expr, ScriptStrictness::Strict));
                    }
                    self.push_decorators(&method.decorators, ScriptStrictness::Strict);
                }
                ClassElement::PropertyDefinition(prop) => {
                    if let Some(val) = &prop.value {
                        self.stack
                            .push(VisitTask::Expr(val, ScriptStrictness::Strict));
                    }
                    if prop.computed
                        && let Some(key_expr) = prop.key.as_expression()
                    {
                        self.stack
                            .push(VisitTask::Expr(key_expr, ScriptStrictness::Strict));
                    }
                    self.push_decorators(&prop.decorators, ScriptStrictness::Strict);
                }
                ClassElement::AccessorProperty(prop) => {
                    if let Some(val) = &prop.value {
                        self.stack
                            .push(VisitTask::Expr(val, ScriptStrictness::Strict));
                    }
                    if prop.computed
                        && let Some(key_expr) = prop.key.as_expression()
                    {
                        self.stack
                            .push(VisitTask::Expr(key_expr, ScriptStrictness::Strict));
                    }
                    self.push_decorators(&prop.decorators, ScriptStrictness::Strict);
                }
                ClassElement::StaticBlock(block) => {
                    self.stack.push(VisitTask::StaticBlock(&block.body));
                }
                ClassElement::TSIndexSignature(_) => {}
            }
        }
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
                early_syntax_redecl_bind::bind_ts_module(
                    &mut self.redecl,
                    module_decl,
                    &mut self.module_instantiated,
                    self.out,
                )?;
                self.stack.push(VisitTask::TsModule(module_decl, strict));
            }
            Declaration::TSGlobalDeclaration(global_decl) => {
                self.redecl.enter_scope(ScopeKind::TsModule, strict)?;
                self.stack.push(VisitTask::PopScope);
                self.stack
                    .push(VisitTask::Stmts(&global_decl.body.body, strict));
            }
            Declaration::TSTypeAliasDeclaration(alias) => {
                early_syntax_redecl_bind::bind_ts_type_alias(&mut self.redecl, alias, self.out)?;
            }
            Declaration::TSInterfaceDeclaration(iface) => {
                early_syntax_redecl_bind::bind_ts_interface(&mut self.redecl, iface, self.out)?;
            }
            Declaration::TSEnumDeclaration(en) => {
                early_syntax_redecl_bind::bind_ts_enum(&mut self.redecl, en, self.out)?;
            }
            Declaration::TSImportEqualsDeclaration(imp) => {
                early_syntax_redecl_bind::bind_ts_import_equals(&mut self.redecl, imp, self.out)?;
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
            self.stack
                .push(VisitTask::BindingPat(&rest.rest.argument, strict));
            self.push_decorators(&rest.decorators, strict);
        }
        for param in params.items.iter().rev() {
            if let Some(init) = &param.initializer {
                self.stack.push(VisitTask::Expr(init, strict));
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
            return early_syntax_redecl::check_signature_params(&func.params, self.out);
        }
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
        early_syntax_redecl_bind::bind_formal_params(
            &mut self.redecl,
            &func.params,
            inner_strict,
            self.out,
        )?;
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
        let inner_strict = if strict == ScriptStrictness::Strict
            || has_use_strict(&arrow.body.directives) == Flag::Raised
        {
            ScriptStrictness::Strict
        } else {
            ScriptStrictness::Sloppy
        };
        self.redecl.enter_scope(ScopeKind::Function, inner_strict)?;
        self.stack.push(VisitTask::PopScope);
        early_syntax_redecl_bind::bind_formal_params(
            &mut self.redecl,
            &arrow.params,
            inner_strict,
            self.out,
        )?;
        self.stack
            .push(VisitTask::Stmts(&arrow.body.statements, inner_strict));
        self.push_param_exprs(&arrow.params, inner_strict);
        Ok(())
    }

    /// Process one popped `VisitTask` from `self.stack`.
    fn step_task(&mut self, task: VisitTask<'a>) -> Result<(), WalkError> {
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
                    early_syntax_redecl_bind::bind_catch_param(&mut self.redecl, param, self.out)?;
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
                early_syntax_expr::push_expr_children(self, expr);
            }
            VisitTask::BindingPat(pat, strict) => {
                self.strict = strict;
                early_syntax_expr::push_binding_pattern_children(self, pat);
            }
            VisitTask::AssignTarget(target, strict) => {
                self.strict = strict;
                early_syntax_expr::push_assignment_target_children(self, target);
            }
            VisitTask::Class(class) => self.visit_class(class)?,
            VisitTask::Function(func, strict) => self.visit_function(func, strict)?,
            VisitTask::Arrow(arrow, strict) => self.visit_arrow(arrow, strict)?,
            VisitTask::JsxElement(elem, strict) => {
                self.strict = strict;
                early_syntax_expr::visit_jsx_element(self, elem);
            }
            VisitTask::JsxFragment(frag, strict) => {
                self.strict = strict;
                early_syntax_expr::push_jsx_children(self, &frag.children);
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
                self.redecl.enter_scope(ScopeKind::TsModule, strict)?;
                self.stack.push(VisitTask::PopScope);
                early_syntax_redecl_bind::bind_ts_module(
                    &mut self.redecl,
                    inner,
                    &mut self.module_instantiated,
                    self.out,
                )?;
                self.stack.push(VisitTask::TsModule(inner, strict));
            }
        }
        Ok(())
    }
}

/// Collect pure-AST early syntax diagnostics into `out` without building `oxc_semantic`.
pub(in super::super) fn collect(
    program: &Program<'_>,
    out: &mut Vec<ByteSpan>,
) -> Result<(), WalkError> {
    out.clear();
    if program.body.is_empty() {
        return Ok(());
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
        module_instantiated: ModuleInstCache::empty(),
        stack: Vec::with_capacity(32),
        out,
    };
    checker
        .stack
        .push(VisitTask::Stmts(&program.body, root_strict));
    while let Some(task) = checker.stack.pop() {
        checker.step_task(task)?;
    }
    Ok(())
}
