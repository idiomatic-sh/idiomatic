//! Pure-AST ECMAScript/TypeScript early syntax diagnostics without building `oxc_semantic`.
//!
//! Checks non-parser early syntax errors (`with` in strict mode/TypeScript, duplicate class
//! members, duplicate formal parameters, and lexical/binding redeclarations) iteratively with
//! zero `Scoping`, `SymbolTable`, `AstNodes`, or `ControlFlowGraph` construction.

use super::child_stmt;
use super::early_syntax_class_body;
use super::early_syntax_expr;
use super::early_syntax_nodes::PresentNodes;
use super::early_syntax_redecl::{RedeclTracker, ScopeKind, ScriptStrictness};
use super::early_syntax_redecl_bind;
use super::early_syntax_state::{self, EarlySyntaxChecker, VisitTask};
use crate::domain::nodes::types::Node;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    ArrowFunctionExpression, Class, Declaration, ExportDefaultDeclarationKind, ForStatementInit,
    ForStatementLeft, FormalParameters, Function, Program, Statement, TSModuleDeclaration,
    TSModuleDeclarationBody,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{ByteSpan, Flag, Offset};

/// Bind and push child items from an `ExportDefaultDeclarationKind`.
pub(super) fn push_export_default<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    kind: &'a ExportDefaultDeclarationKind<'a>,
) -> Result<(), WalkError> {
    if let ExportDefaultDeclarationKind::FunctionDeclaration(func) = kind {
        checker.redecl.bind_function_decl(func)?;
        checker
            .stack
            .push(VisitTask::Function(func, ScriptStrictness::Strict));
    } else if let ExportDefaultDeclarationKind::ClassDeclaration(class) = kind {
        checker.redecl.bind_class_decl(class)?;
        checker.stack.push(VisitTask::Class(class));
    } else if let ExportDefaultDeclarationKind::TSInterfaceDeclaration(iface) = kind {
        checker
            .present
            .mark_subtree(AstKind::TSInterfaceDeclaration(iface));
    } else if let Some(expr) = kind.as_expression() {
        checker
            .stack
            .push(VisitTask::Expr(expr, ScriptStrictness::Strict));
    } else {
        // Exhausted `ExportDefaultDeclarationKind` variants.
    }
    Ok(())
}

/// Push child statements/expressions of a loop, `switch`, or `try` statement.
pub(super) fn push_control_stmt<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    stmt: &'a Statement<'a>,
) -> Result<(), WalkError> {
    let strict = checker.strict;
    if let Statement::WhileStatement(whl) = stmt {
        checker.present.mark(Node::WhileStatement);
        checker.stack.push(VisitTask::Stmt(&whl.body, strict));
        checker.stack.push(VisitTask::Expr(&whl.test, strict));
    } else if let Statement::DoWhileStatement(dowhl) = stmt {
        checker.present.mark(Node::DoWhileStatement);
        checker.stack.push(VisitTask::Expr(&dowhl.test, strict));
        checker.stack.push(VisitTask::Stmt(&dowhl.body, strict));
    } else if let Statement::ForStatement(for_stmt) = stmt {
        checker.present.mark(Node::ForStatement);
        checker.redecl.enter_scope(ScopeKind::Block, strict)?;
        checker.stack.push(VisitTask::PopScope);
        checker.stack.push(VisitTask::Stmt(&for_stmt.body, strict));
        if let Some(update) = &for_stmt.update {
            checker.stack.push(VisitTask::Expr(update, strict));
        }
        if let Some(test) = &for_stmt.test {
            checker.stack.push(VisitTask::Expr(test, strict));
        }
        if let Some(init) = &for_stmt.init {
            if let ForStatementInit::VariableDeclaration(var_decl) = init {
                checker.redecl.bind_var_decl(var_decl)?;
                checker.push_var_decl_exprs(var_decl);
            } else if let Some(init_expr) = init.as_expression() {
                checker.stack.push(VisitTask::Expr(init_expr, strict));
            } else {
                // Other init forms carry no nested classes or functions.
            }
        }
    } else if let Statement::ForInStatement(for_in) = stmt {
        checker.present.mark(Node::ForInStatement);
        checker.redecl.enter_scope(ScopeKind::Block, strict)?;
        checker.stack.push(VisitTask::PopScope);
        checker.stack.push(VisitTask::Stmt(&for_in.body, strict));
        checker.stack.push(VisitTask::Expr(&for_in.right, strict));
        if let ForStatementLeft::VariableDeclaration(var_decl) = &for_in.left {
            checker.redecl.bind_var_decl(var_decl)?;
            checker.push_var_decl_exprs(var_decl);
        } else if let Some(target) = for_in.left.as_assignment_target() {
            checker.stack.push(VisitTask::AssignTarget(target, strict));
        } else {
            // Exhausted `ForStatementLeft` forms.
        }
    } else if let Statement::ForOfStatement(for_of) = stmt {
        checker.present.mark(Node::ForOfStatement);
        checker.redecl.enter_scope(ScopeKind::Block, strict)?;
        checker.stack.push(VisitTask::PopScope);
        checker.stack.push(VisitTask::Stmt(&for_of.body, strict));
        checker.stack.push(VisitTask::Expr(&for_of.right, strict));
        if let ForStatementLeft::VariableDeclaration(var_decl) = &for_of.left {
            checker.redecl.bind_var_decl(var_decl)?;
            checker.push_var_decl_exprs(var_decl);
        } else if let Some(target) = for_of.left.as_assignment_target() {
            checker.stack.push(VisitTask::AssignTarget(target, strict));
        } else {
            // Exhausted `ForStatementLeft` forms.
        }
    } else if let Statement::SwitchStatement(sw) = stmt {
        checker.present.mark(Node::SwitchStatement);
        if !sw.cases.is_empty() {
            checker.present.mark(Node::SwitchCase);
        }
        checker
            .stack
            .push(VisitTask::SwitchCases(&sw.cases, strict));
        checker
            .stack
            .push(VisitTask::Expr(&sw.discriminant, strict));
    } else if let Statement::TryStatement(try_stmt) = stmt {
        checker.present.mark(Node::TryStatement);
        checker.present.mark(Node::BlockStatement);
        if let Some(fin) = &try_stmt.finalizer {
            checker.stack.push(VisitTask::Block(&fin.body, strict));
        }
        if let Some(handler) = &try_stmt.handler {
            checker.present.mark(Node::CatchClause);
            checker.stack.push(VisitTask::Catch(handler, strict));
        }
        checker
            .stack
            .push(VisitTask::Block(&try_stmt.block.body, strict));
    } else {
        // Unreachable for callers passing only loop, switch, or try statements.
    }
    Ok(())
}

/// Push a direct branch of an `IfStatement`, handling Annex B sloppy-mode `if (c) function f() {}`.
pub(super) fn push_if_branch<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    branch: &'a Statement<'a>,
) -> Result<(), WalkError> {
    let strict = checker.strict;
    if let Statement::FunctionDeclaration(func) = branch {
        checker.redecl.bind_if_branch_function_decl(func)?;
        checker.stack.push(VisitTask::Function(func, strict));
        return Ok(());
    }
    checker.stack.push(VisitTask::Stmt(branch, strict));
    Ok(())
}

/// Mark leaf/terminal statements that push no child tasks.
pub(super) fn mark_leaf_stmt(checker: &mut EarlySyntaxChecker<'_, '_>, stmt: &Statement<'_>) {
    match stmt {
        Statement::BreakStatement(brk) => {
            checker.present.mark(Node::BreakStatement);
            if brk.label.is_some() {
                checker.present.mark(Node::Identifier);
            }
        }
        Statement::ContinueStatement(cont) => {
            checker.present.mark(Node::ContinueStatement);
            if cont.label.is_some() {
                checker.present.mark(Node::Identifier);
            }
        }
        Statement::DebuggerStatement(_) => checker.present.mark(Node::DebuggerStatement),
        Statement::EmptyStatement(_) => checker.present.mark(Node::EmptyStatement),
        Statement::ExportAllDeclaration(exp) => checker.present.mark_export_all(exp),
        Statement::TSNamespaceExportDeclaration(_) => {
            checker.present.mark(Node::TSNamespaceExportDeclaration);
            checker.present.mark(Node::Identifier);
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
pub(super) fn visit_ts_or_import_stmt<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    stmt: &'a Statement<'a>,
) -> Result<(), WalkError> {
    let strict = checker.strict;
    if let Statement::ImportDeclaration(imp) = stmt {
        checker.present.mark_import_decl(imp);
        early_syntax_redecl_bind::bind_import_decl(&mut checker.redecl, imp)?;
    } else if let Statement::TSImportEqualsDeclaration(imp) = stmt {
        checker.present.mark_ts_import_equals(imp);
        early_syntax_redecl_bind::bind_ts_import_equals(&mut checker.redecl, imp)?;
    } else if let Statement::TSTypeAliasDeclaration(alias) = stmt {
        checker
            .present
            .mark_subtree(AstKind::TSTypeAliasDeclaration(alias));
        early_syntax_redecl_bind::bind_ts_type_alias(&mut checker.redecl, alias)?;
    } else if let Statement::TSInterfaceDeclaration(iface) = stmt {
        checker
            .present
            .mark_subtree(AstKind::TSInterfaceDeclaration(iface));
        early_syntax_redecl_bind::bind_ts_interface(&mut checker.redecl, iface)?;
    } else if let Statement::TSEnumDeclaration(en) = stmt {
        checker.present.mark_ts_enum(en);
        early_syntax_redecl_bind::bind_ts_enum(&mut checker.redecl, en)?;
        checker.push_ts_enum_exprs(en, strict);
    } else if let Statement::TSModuleDeclaration(module_decl) = stmt {
        checker.mark_ts_module_header(module_decl);
        early_syntax_redecl_bind::bind_ts_module(&mut checker.redecl, module_decl)?;
        checker.stack.push(VisitTask::TsModule(module_decl, strict));
    } else if let Statement::TSGlobalDeclaration(global_decl) = stmt {
        checker.present.mark(Node::TSModuleDeclaration);
        checker.present.mark(Node::Identifier);
        checker.present.mark(Node::TSModuleBlock);
        if !global_decl.body.directives.is_empty() {
            checker.present.mark(Node::ExpressionStatement);
            checker.present.mark(Node::Literal);
        }
        checker.redecl.enter_scope(ScopeKind::TsModule, strict)?;
        checker.stack.push(VisitTask::PopScope);
        checker
            .stack
            .push(VisitTask::Stmts(&global_decl.body.body, strict));
    } else {
        // Unreachable for callers passing only TS/import declaration statements.
    }
    Ok(())
}

/// Push child statements/expressions of `stmt` and check bindings + strict-mode `with`.
pub(super) fn visit_stmt<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    stmt: &'a Statement<'a>,
) -> Result<(), WalkError> {
    let strict = checker.strict;
    match stmt {
        Statement::WithStatement(with_stmt) => {
            checker.present.mark(Node::WithStatement);
            if strict == ScriptStrictness::Strict || checker.source_type.is_typescript() {
                checker.redecl.push_byte_span(ByteSpan {
                    start: Offset::from(with_stmt.span.start),
                    end: Offset::from(with_stmt.span.start.saturating_add(4)),
                });
            }
            checker.stack.push(VisitTask::Stmt(&with_stmt.body, strict));
            checker
                .stack
                .push(VisitTask::Expr(&with_stmt.object, strict));
        }
        Statement::BlockStatement(block) => {
            checker.present.mark(Node::BlockStatement);
            checker.stack.push(VisitTask::Block(&block.body, strict));
        }
        Statement::ExpressionStatement(expr_stmt) => {
            checker.present.mark(Node::ExpressionStatement);
            checker
                .stack
                .push(VisitTask::Expr(&expr_stmt.expression, strict));
        }
        Statement::ReturnStatement(ret) => {
            checker.present.mark(Node::ReturnStatement);
            if let Some(arg) = &ret.argument {
                checker.stack.push(VisitTask::Expr(arg, strict));
            }
        }
        Statement::ThrowStatement(throw_stmt) => {
            checker.present.mark(Node::ThrowStatement);
            checker
                .stack
                .push(VisitTask::Expr(&throw_stmt.argument, strict));
        }
        Statement::IfStatement(if_stmt) => {
            checker.present.mark(Node::IfStatement);
            if let Some(alt) = &if_stmt.alternate {
                push_if_branch(checker, alt)?;
            }
            push_if_branch(checker, &if_stmt.consequent)?;
            checker.stack.push(VisitTask::Expr(&if_stmt.test, strict));
        }
        Statement::WhileStatement(_)
        | Statement::DoWhileStatement(_)
        | Statement::ForStatement(_)
        | Statement::ForInStatement(_)
        | Statement::ForOfStatement(_)
        | Statement::SwitchStatement(_)
        | Statement::TryStatement(_) => push_control_stmt(checker, stmt)?,
        Statement::LabeledStatement(labeled) => {
            checker.present.mark(Node::LabeledStatement);
            checker.present.mark(Node::Identifier);
            checker.stack.push(VisitTask::Stmt(&labeled.body, strict));
        }
        Statement::FunctionDeclaration(func) => {
            checker.redecl.bind_function_decl(func)?;
            checker.stack.push(VisitTask::Function(func, strict));
        }
        Statement::ClassDeclaration(class) => {
            checker.redecl.bind_class_decl(class)?;
            checker.stack.push(VisitTask::Class(class));
        }
        Statement::VariableDeclaration(var_decl) => {
            checker.redecl.bind_var_decl(var_decl)?;
            checker.push_var_decl_exprs(var_decl);
        }
        Statement::ExportDefaultDeclaration(exp) => {
            checker.present.mark(Node::ExportDefaultDeclaration);
            push_export_default(checker, &exp.declaration)?;
        }
        Statement::ExportNamedDeclaration(exp) => {
            checker.present.mark_export_named(exp);
            if let Some(decl) = &exp.declaration {
                checker
                    .stack
                    .push(VisitTask::Decl(decl, ScriptStrictness::Strict));
            }
        }
        Statement::ImportDeclaration(_)
        | Statement::TSImportEqualsDeclaration(_)
        | Statement::TSTypeAliasDeclaration(_)
        | Statement::TSInterfaceDeclaration(_)
        | Statement::TSEnumDeclaration(_)
        | Statement::TSModuleDeclaration(_)
        | Statement::TSGlobalDeclaration(_) => visit_ts_or_import_stmt(checker, stmt)?,
        Statement::TSExportAssignment(exp) => {
            checker.present.mark(Node::TSExportAssignment);
            checker.stack.push(VisitTask::Expr(&exp.expression, strict));
        }
        Statement::BreakStatement(_)
        | Statement::ContinueStatement(_)
        | Statement::DebuggerStatement(_)
        | Statement::EmptyStatement(_)
        | Statement::ExportAllDeclaration(_)
        | Statement::TSNamespaceExportDeclaration(_) => mark_leaf_stmt(checker, stmt),
    }
    Ok(())
}

/// Push child items of a `Class` and check its body for duplicate class elements.
pub(super) fn visit_class<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    class: &'a Class<'a>,
) -> Result<(), WalkError> {
    checker.present.mark_class_header(class);
    early_syntax_class_body::check_class_body(checker, &class.body);
    checker
        .redecl
        .enter_scope(ScopeKind::Block, ScriptStrictness::Strict)?;
    checker.stack.push(VisitTask::PopScope);
    early_syntax_class_body::push_class_elements(checker, &class.body);
    if let Some(super_class) = &class.super_class {
        checker
            .stack
            .push(VisitTask::Expr(super_class, ScriptStrictness::Strict));
    }
    checker.push_decorators(&class.decorators, ScriptStrictness::Strict);
    Ok(())
}

/// Bind and push child items of a `Declaration`.
pub(super) fn visit_decl<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    decl: &'a Declaration<'a>,
) -> Result<(), WalkError> {
    let strict = checker.strict;
    match decl {
        Declaration::FunctionDeclaration(func) => {
            checker.redecl.bind_function_decl(func)?;
            checker.stack.push(VisitTask::Function(func, strict));
        }
        Declaration::ClassDeclaration(class) => {
            checker.redecl.bind_class_decl(class)?;
            checker.stack.push(VisitTask::Class(class));
        }
        Declaration::VariableDeclaration(var_decl) => {
            checker.redecl.bind_var_decl(var_decl)?;
            checker.push_var_decl_exprs(var_decl);
        }
        Declaration::TSModuleDeclaration(module_decl) => {
            checker.mark_ts_module_header(module_decl);
            early_syntax_redecl_bind::bind_ts_module(&mut checker.redecl, module_decl)?;
            checker.stack.push(VisitTask::TsModule(module_decl, strict));
        }
        Declaration::TSGlobalDeclaration(global_decl) => {
            checker.present.mark(Node::TSModuleDeclaration);
            checker.present.mark(Node::Identifier);
            checker.present.mark(Node::TSModuleBlock);
            if !global_decl.body.directives.is_empty() {
                checker.present.mark(Node::ExpressionStatement);
                checker.present.mark(Node::Literal);
            }
            checker.redecl.enter_scope(ScopeKind::TsModule, strict)?;
            checker.stack.push(VisitTask::PopScope);
            checker
                .stack
                .push(VisitTask::Stmts(&global_decl.body.body, strict));
        }
        Declaration::TSTypeAliasDeclaration(alias) => {
            checker
                .present
                .mark_subtree(AstKind::TSTypeAliasDeclaration(alias));
            early_syntax_redecl_bind::bind_ts_type_alias(&mut checker.redecl, alias)?;
        }
        Declaration::TSInterfaceDeclaration(iface) => {
            checker
                .present
                .mark_subtree(AstKind::TSInterfaceDeclaration(iface));
            early_syntax_redecl_bind::bind_ts_interface(&mut checker.redecl, iface)?;
        }
        Declaration::TSEnumDeclaration(en) => {
            checker.present.mark_ts_enum(en);
            early_syntax_redecl_bind::bind_ts_enum(&mut checker.redecl, en)?;
            checker.push_ts_enum_exprs(en, strict);
        }
        Declaration::TSImportEqualsDeclaration(imp) => {
            checker.present.mark_ts_import_equals(imp);
            early_syntax_redecl_bind::bind_ts_import_equals(&mut checker.redecl, imp)?;
        }
    }
    Ok(())
}

/// Queue formal parameter default initializers and nested binding-pattern expressions.
pub(super) fn push_param_exprs<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    params: &'a FormalParameters<'a>,
    strict: ScriptStrictness,
) {
    if let Some(rest) = &params.rest {
        if let Some(item) = rest.type_annotation.as_deref() {
            checker
                .present
                .mark_subtree(AstKind::TSTypeAnnotation(item));
        }
        checker.present.mark(Node::RestElement);
        if !rest.decorators.is_empty() {
            checker.present.mark(Node::Decorator);
        }
        checker
            .stack
            .push(VisitTask::BindingPat(&rest.rest.argument, strict));
        checker.push_decorators(&rest.decorators, strict);
    }
    for param in params.items.iter().rev() {
        if child_stmt::parameter_property(param) == Flag::Raised {
            checker.present.mark(Node::TSParameterProperty);
        }
        if let Some(item) = param.type_annotation.as_deref() {
            checker
                .present
                .mark_subtree(AstKind::TSTypeAnnotation(item));
        }
        if let Some(init) = &param.initializer {
            checker.present.mark(Node::AssignmentPattern);
            checker.stack.push(VisitTask::Expr(init, strict));
        }
        if !param.decorators.is_empty() {
            checker.present.mark(Node::Decorator);
        }
        checker
            .stack
            .push(VisitTask::BindingPat(&param.pattern, strict));
        checker.push_decorators(&param.decorators, strict);
    }
}

/// Enter a `Function` scope, check parameter bindings/defaults, and queue its body.
pub(super) fn visit_function<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    func: &'a Function<'a>,
    strict: ScriptStrictness,
) -> Result<(), WalkError> {
    if func.is_typescript_syntax() {
        checker.present.mark_subtree(AstKind::Function(func));
        return early_syntax_redecl_bind::check_signature_params(&func.params, checker.redecl.out);
    }
    checker.present.mark_function_header(func);
    let inner_strict = if strict == ScriptStrictness::Strict
        || func.body.as_ref().is_some_and(|body| {
            early_syntax_state::has_use_strict(&body.directives) == Flag::Raised
        }) {
        ScriptStrictness::Strict
    } else {
        ScriptStrictness::Sloppy
    };
    checker
        .redecl
        .enter_scope(ScopeKind::Function, inner_strict)?;
    checker.stack.push(VisitTask::PopScope);
    early_syntax_redecl_bind::bind_formal_params(&mut checker.redecl, &func.params, inner_strict)?;
    if let Some(body) = &func.body {
        checker
            .stack
            .push(VisitTask::Stmts(&body.statements, inner_strict));
    }
    push_param_exprs(checker, &func.params, inner_strict);
    Ok(())
}

/// Enter an `ArrowFunctionExpression` scope, check parameter bindings/defaults, and queue its body.
pub(super) fn visit_arrow<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    arrow: &'a ArrowFunctionExpression<'a>,
    strict: ScriptStrictness,
) -> Result<(), WalkError> {
    checker.present.mark_arrow_header(arrow);
    let inner_strict = if strict == ScriptStrictness::Strict
        || early_syntax_state::has_use_strict(&arrow.body.directives) == Flag::Raised
    {
        ScriptStrictness::Strict
    } else {
        ScriptStrictness::Sloppy
    };
    checker
        .redecl
        .enter_scope(ScopeKind::Function, inner_strict)?;
    checker.stack.push(VisitTask::PopScope);
    early_syntax_redecl_bind::bind_formal_params(&mut checker.redecl, &arrow.params, inner_strict)?;
    if let Some(expr) = arrow.get_expression() {
        checker.stack.push(VisitTask::Expr(expr, inner_strict));
    } else {
        checker
            .stack
            .push(VisitTask::Stmts(&arrow.body.statements, inner_strict));
    }
    push_param_exprs(checker, &arrow.params, inner_strict);
    Ok(())
}

/// Enter a `TsModule` scope for a namespace block or nested dotted namespace declaration.
pub(super) fn visit_ts_module<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    module_decl: &'a TSModuleDeclaration<'a>,
    strict: ScriptStrictness,
) -> Result<(), WalkError> {
    let Some(body) = &module_decl.body else {
        return Ok(());
    };
    match body {
        TSModuleDeclarationBody::TSModuleBlock(block) => {
            checker.present.mark(Node::TSModuleBlock);
            if !block.directives.is_empty() {
                checker.present.mark(Node::ExpressionStatement);
                checker.present.mark(Node::Literal);
            }
            let inner_strict = if strict == ScriptStrictness::Strict
                || early_syntax_state::has_use_strict(&block.directives) == Flag::Raised
            {
                ScriptStrictness::Strict
            } else {
                ScriptStrictness::Sloppy
            };
            checker
                .redecl
                .enter_scope(ScopeKind::TsModule, inner_strict)?;
            checker.stack.push(VisitTask::PopScope);
            checker
                .stack
                .push(VisitTask::Stmts(&block.body, inner_strict));
        }
        TSModuleDeclarationBody::TSModuleDeclaration(inner) => {
            checker.mark_ts_module_header(inner);
            checker.redecl.enter_scope(ScopeKind::TsModule, strict)?;
            checker.stack.push(VisitTask::PopScope);
            early_syntax_redecl_bind::bind_ts_module(&mut checker.redecl, inner)?;
            checker.stack.push(VisitTask::TsModule(inner, strict));
        }
    }
    Ok(())
}

/// Process one popped `VisitTask` from `checker.stack`.
pub(super) fn step_task<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    task: VisitTask<'a>,
) -> Result<(), WalkError> {
    match task {
        VisitTask::PopScope => checker.redecl.pop_scope()?,
        VisitTask::Stmts(stmts, strict) => {
            checker
                .stack
                .extend(stmts.iter().rev().map(|stmt| VisitTask::Stmt(stmt, strict)));
        }
        VisitTask::Block(stmts, strict) => {
            checker.redecl.enter_scope(ScopeKind::Block, strict)?;
            checker.stack.push(VisitTask::PopScope);
            checker.stack.push(VisitTask::Stmts(stmts, strict));
        }
        VisitTask::StaticBlock(stmts) => {
            checker
                .redecl
                .enter_scope(ScopeKind::StaticBlock, ScriptStrictness::Strict)?;
            checker.stack.push(VisitTask::PopScope);
            checker
                .stack
                .push(VisitTask::Stmts(stmts, ScriptStrictness::Strict));
        }
        VisitTask::SwitchCases(switch_cases, strict) => {
            checker.redecl.enter_scope(ScopeKind::Block, strict)?;
            checker.stack.push(VisitTask::PopScope);
            for case in switch_cases.iter().rev() {
                checker
                    .stack
                    .push(VisitTask::Stmts(&case.consequent, strict));
                if let Some(test) = &case.test {
                    checker.stack.push(VisitTask::Expr(test, strict));
                }
            }
        }
        VisitTask::Catch(handler, strict) => {
            checker.redecl.enter_scope(ScopeKind::Catch, strict)?;
            checker.stack.push(VisitTask::PopScope);
            checker
                .stack
                .push(VisitTask::Stmts(&handler.body.body, strict));
            if let Some(param) = &handler.param {
                if let Some(item) = param.type_annotation.as_deref() {
                    checker
                        .present
                        .mark_subtree(AstKind::TSTypeAnnotation(item));
                }
                early_syntax_redecl_bind::bind_catch_param(&mut checker.redecl, param)?;
                checker
                    .stack
                    .push(VisitTask::BindingPat(&param.pattern, strict));
            }
        }
        VisitTask::TsModule(module_decl, strict) => visit_ts_module(checker, module_decl, strict)?,
        VisitTask::Stmt(stmt, strict) => {
            checker.strict = strict;
            visit_stmt(checker, stmt)?;
        }
        VisitTask::Decl(decl, strict) => {
            checker.strict = strict;
            visit_decl(checker, decl)?;
        }
        VisitTask::Expr(expr, strict) => {
            checker.strict = strict;
            early_syntax_expr::push_expr_children(checker, expr);
        }
        VisitTask::BindingPat(pat, strict) => {
            checker.strict = strict;
            early_syntax_expr::push_binding_pattern_children(checker, pat);
        }
        VisitTask::AssignTarget(target, strict) => {
            checker.strict = strict;
            early_syntax_expr::push_assignment_target_children(checker, target);
        }
        VisitTask::Class(class) => visit_class(checker, class)?,
        VisitTask::Function(func, strict) => visit_function(checker, func, strict)?,
        VisitTask::Arrow(arrow, strict) => visit_arrow(checker, arrow, strict)?,
        VisitTask::JsxElement(elem, strict) => {
            checker.strict = strict;
            early_syntax_expr::visit_jsx_element(checker, elem);
        }
        VisitTask::JsxFragment(frag, strict) => {
            checker.present.mark(Node::JSXFragment);
            checker.present.mark(Node::JSXOpeningFragment);
            checker.present.mark(Node::JSXClosingFragment);
            checker.strict = strict;
            early_syntax_expr::push_jsx_children(checker, &frag.children);
        }
    }
    Ok(())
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
    let root_strict = if program.source_type.is_module()
        || early_syntax_state::has_use_strict(&program.directives) == Flag::Raised
    {
        ScriptStrictness::Strict
    } else {
        ScriptStrictness::Sloppy
    };
    let mut checker = EarlySyntaxChecker {
        source_type: program.source_type,
        strict: root_strict,
        redecl: RedeclTracker::new(program.source_type, root_strict, out),
        stack: Vec::with_capacity(32),
        present,
    };
    checker
        .stack
        .push(VisitTask::Stmts(&program.body, root_strict));
    while let Some(task) = checker.stack.pop() {
        step_task(&mut checker, task)?;
    }
    Ok(checker.present.into_absent_mask())
}
