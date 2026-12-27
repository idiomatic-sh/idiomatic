//! Iterative nested-root scanner supporting pure-AST statement reachability (`flow_reach`).

use super::flow_reach::{BodyTask, ReachAnalyzer};
use oxc_ast::ast::{
    Argument, ArrayExpressionElement, BindingPattern, ChainElement, Class, ClassElement,
    Declaration, ExportDefaultDeclarationKind, Expression, ForStatement, ForStatementInit,
    Function, ObjectPropertyKind, Statement, TSModuleDeclarationBody,
};
use oxc_span::GetSpan as _;
use ryo_language::Flag;

/// Queue any default initializer expressions inside a `BindingPattern`.
fn scan_binding_defaults<'a>(analyzer: &mut ReachAnalyzer<'a>, pat: &'a BindingPattern<'a>) {
    let mut stack = vec![pat];
    while let Some(cur) = stack.pop() {
        match cur {
            BindingPattern::BindingIdentifier(_) => {}
            BindingPattern::AssignmentPattern(assign) => {
                analyzer.work.push(BodyTask::Expr(&assign.right));
                stack.push(&assign.left);
            }
            BindingPattern::ObjectPattern(obj) => {
                stack.extend(obj.properties.iter().map(|prop| &prop.value));
                if let Some(rest) = &obj.rest {
                    stack.push(&rest.argument);
                }
            }
            BindingPattern::ArrayPattern(arr) => {
                stack.extend(arr.elements.iter().flatten());
                if let Some(rest) = &arr.rest {
                    stack.push(&rest.argument);
                }
            }
        }
    }
}

/// Queue a nested function body and parameter defaults as fresh reachable roots.
pub(super) fn queue_func<'a>(analyzer: &mut ReachAnalyzer<'a>, func: &'a Function<'a>) {
    if let Some(body) = &func.body {
        analyzer.queue_fresh_stmts(body.span, &body.statements);
    }
    for param in &func.params.items {
        scan_binding_defaults(analyzer, &param.pattern);
    }
}

/// Queue a nested class's methods, field initializers, and static blocks.
pub(super) fn queue_class<'a>(analyzer: &mut ReachAnalyzer<'a>, class: &'a Class<'a>) {
    if let Some(super_class) = &class.super_class {
        analyzer.work.push(BodyTask::Expr(super_class));
    }
    for elem in &class.body.body {
        match elem {
            ClassElement::MethodDefinition(method) => queue_func(analyzer, &method.value),
            ClassElement::PropertyDefinition(prop) => {
                if let Some(val) = &prop.value {
                    if analyzer.in_dead == Flag::Raised {
                        analyzer.map.fresh_roots.push(val.span());
                    }
                    analyzer.work.push(BodyTask::Expr(val));
                }
            }
            ClassElement::AccessorProperty(prop) => {
                if let Some(val) = &prop.value {
                    if analyzer.in_dead == Flag::Raised {
                        analyzer.map.fresh_roots.push(val.span());
                    }
                    analyzer.work.push(BodyTask::Expr(val));
                }
            }
            ClassElement::StaticBlock(block) => {
                analyzer.queue_fresh_stmts(block.span, &block.body);
            }
            ClassElement::TSIndexSignature(_) => {}
        }
    }
}

/// Queue `for (init; test; update)` expressions for nested-root scanning.
pub(super) fn queue_for_headers<'a>(
    analyzer: &mut ReachAnalyzer<'a>,
    for_stmt: &'a ForStatement<'a>,
) {
    if let Some(init) = &for_stmt.init {
        if let ForStatementInit::VariableDeclaration(var_decl) = init {
            for decl in &var_decl.declarations {
                if let Some(expr) = &decl.init {
                    analyzer.work.push(BodyTask::Expr(expr));
                }
            }
        } else if let Some(expr) = init.as_expression() {
            analyzer.work.push(BodyTask::Expr(expr));
        } else {
            // Other init forms contain no nested functions or classes.
        }
    }
    if let Some(test) = &for_stmt.test {
        analyzer.work.push(BodyTask::Expr(test));
    }
    if let Some(update) = &for_stmt.update {
        analyzer.work.push(BodyTask::Expr(update));
    }
}

/// Queue expressions/functions/classes inside an `ExportDefaultDeclarationKind`.
pub(super) fn queue_export_default<'a>(
    analyzer: &mut ReachAnalyzer<'a>,
    kind: &'a ExportDefaultDeclarationKind<'a>,
) {
    if let ExportDefaultDeclarationKind::FunctionDeclaration(func) = kind {
        queue_func(analyzer, func);
    } else if let ExportDefaultDeclarationKind::ClassDeclaration(class) = kind {
        queue_class(analyzer, class);
    } else if let Some(expr) = kind.as_expression() {
        analyzer.work.push(BodyTask::Expr(expr));
    } else {
        // Type-only default exports have no executable bodies.
    }
}

/// Queue nested roots from a declaration/export/module statement.
pub(super) fn queue_stmt_decl<'a>(analyzer: &mut ReachAnalyzer<'a>, stmt: &'a Statement<'a>) {
    if let Statement::VariableDeclaration(var_decl) = stmt {
        for decl in &var_decl.declarations {
            if let Some(init) = &decl.init {
                analyzer.work.push(BodyTask::Expr(init));
            }
        }
    } else if let Statement::FunctionDeclaration(func) = stmt {
        queue_func(analyzer, func);
    } else if let Statement::ClassDeclaration(class) = stmt {
        queue_class(analyzer, class);
    } else if let Statement::ExportDefaultDeclaration(exp) = stmt {
        queue_export_default(analyzer, &exp.declaration);
    } else if let Statement::ExportNamedDeclaration(exp) = stmt {
        if let Some(decl) = &exp.declaration {
            queue_declaration(analyzer, decl);
        }
    } else if let Statement::TSModuleDeclaration(module_decl) = stmt {
        if let Some(TSModuleDeclarationBody::TSModuleBlock(block)) = &module_decl.body {
            analyzer.queue_fresh_stmts(block.span, &block.body);
        }
    } else {
        // Unreachable for callers passing only declaration/export/module statements.
    }
}

/// Queue nested roots inside a `Declaration`.
pub(super) fn queue_declaration<'a>(analyzer: &mut ReachAnalyzer<'a>, decl: &'a Declaration<'a>) {
    match decl {
        Declaration::FunctionDeclaration(func) => queue_func(analyzer, func),
        Declaration::ClassDeclaration(class) => queue_class(analyzer, class),
        Declaration::VariableDeclaration(var_decl) => {
            for item in &var_decl.declarations {
                if let Some(init) = &item.init {
                    analyzer.work.push(BodyTask::Expr(init));
                }
            }
        }
        Declaration::TSModuleDeclaration(module_decl) => {
            if let Some(TSModuleDeclarationBody::TSModuleBlock(block)) = &module_decl.body {
                analyzer.queue_fresh_stmts(block.span, &block.body);
            }
        }
        Declaration::TSTypeAliasDeclaration(_)
        | Declaration::TSInterfaceDeclaration(_)
        | Declaration::TSEnumDeclaration(_)
        | Declaration::TSGlobalDeclaration(_)
        | Declaration::TSImportEqualsDeclaration(_) => {}
    }
}

/// Queue loop or switch child expressions/statements while scanning unreachable code.
fn scan_loop_or_switch<'a>(
    analyzer: &mut ReachAnalyzer<'a>,
    stmt: &'a Statement<'a>,
    stmts: &mut Vec<&'a Statement<'a>>,
) {
    if let Statement::WhileStatement(whl) = stmt {
        analyzer.work.push(BodyTask::Expr(&whl.test));
        stmts.push(&whl.body);
    } else if let Statement::DoWhileStatement(dowhl) = stmt {
        analyzer.work.push(BodyTask::Expr(&dowhl.test));
        stmts.push(&dowhl.body);
    } else if let Statement::ForStatement(for_stmt) = stmt {
        queue_for_headers(analyzer, for_stmt);
        stmts.push(&for_stmt.body);
    } else if let Statement::ForInStatement(for_in) = stmt {
        analyzer.work.push(BodyTask::Expr(&for_in.right));
        stmts.push(&for_in.body);
    } else if let Statement::ForOfStatement(for_of) = stmt {
        analyzer.work.push(BodyTask::Expr(&for_of.right));
        stmts.push(&for_of.body);
    } else if let Statement::SwitchStatement(sw) = stmt {
        analyzer.work.push(BodyTask::Expr(&sw.discriminant));
        analyzer.work.extend(
            sw.cases
                .iter()
                .filter_map(|case| case.test.as_ref())
                .map(BodyTask::Expr),
        );
        stmts.extend(sw.cases.iter().flat_map(|case| case.consequent.iter()));
    } else {
        // Unreachable for callers passing only loop or switch statements.
    }
}

/// Scan statements inside an unreachable subtree for nested reachable functions/classes.
pub(super) fn scan_stmt_for_nested_roots<'a>(
    analyzer: &mut ReachAnalyzer<'a>,
    root_stmt: &'a Statement<'a>,
) {
    let mut stmts = vec![root_stmt];
    while let Some(stmt) = stmts.pop() {
        match stmt {
            Statement::FunctionDeclaration(func) => queue_func(analyzer, func),
            Statement::ClassDeclaration(class) => queue_class(analyzer, class),
            Statement::BlockStatement(block) => stmts.extend(block.body.iter()),
            Statement::ExpressionStatement(expr) => {
                analyzer.work.push(BodyTask::Expr(&expr.expression));
            }
            Statement::ReturnStatement(ret) => {
                if let Some(arg) = &ret.argument {
                    analyzer.work.push(BodyTask::Expr(arg));
                }
            }
            Statement::ThrowStatement(thr) => analyzer.work.push(BodyTask::Expr(&thr.argument)),
            Statement::IfStatement(if_stmt) => {
                analyzer.work.push(BodyTask::Expr(&if_stmt.test));
                stmts.push(&if_stmt.consequent);
                if let Some(alt) = &if_stmt.alternate {
                    stmts.push(alt);
                }
            }
            Statement::WhileStatement(_)
            | Statement::DoWhileStatement(_)
            | Statement::ForStatement(_)
            | Statement::ForInStatement(_)
            | Statement::ForOfStatement(_)
            | Statement::SwitchStatement(_) => scan_loop_or_switch(analyzer, stmt, &mut stmts),
            Statement::TryStatement(try_stmt) => {
                stmts.extend(try_stmt.block.body.iter());
                if let Some(handler) = &try_stmt.handler {
                    stmts.extend(handler.body.body.iter());
                }
                if let Some(fin) = &try_stmt.finalizer {
                    stmts.extend(fin.body.iter());
                }
            }
            Statement::LabeledStatement(labeled) => stmts.push(&labeled.body),
            Statement::WithStatement(with_stmt) => {
                analyzer.work.push(BodyTask::Expr(&with_stmt.object));
                stmts.push(&with_stmt.body);
            }
            Statement::VariableDeclaration(var_decl) => {
                analyzer.work.extend(
                    var_decl
                        .declarations
                        .iter()
                        .filter_map(|decl| decl.init.as_ref())
                        .map(BodyTask::Expr),
                );
            }
            Statement::ExportDefaultDeclaration(exp) => {
                queue_export_default(analyzer, &exp.declaration);
            }
            Statement::ExportNamedDeclaration(exp) => {
                if let Some(decl) = &exp.declaration {
                    queue_declaration(analyzer, decl);
                }
            }
            Statement::TSModuleDeclaration(module_decl) => {
                if let Some(TSModuleDeclarationBody::TSModuleBlock(block)) = &module_decl.body {
                    stmts.extend(block.body.iter());
                }
            }
            Statement::BreakStatement(_)
            | Statement::ContinueStatement(_)
            | Statement::DebuggerStatement(_)
            | Statement::EmptyStatement(_)
            | Statement::TSTypeAliasDeclaration(_)
            | Statement::TSInterfaceDeclaration(_)
            | Statement::TSEnumDeclaration(_)
            | Statement::TSGlobalDeclaration(_)
            | Statement::TSImportEqualsDeclaration(_)
            | Statement::ImportDeclaration(_)
            | Statement::ExportAllDeclaration(_)
            | Statement::TSExportAssignment(_)
            | Statement::TSNamespaceExportDeclaration(_) => {}
        }
    }
}

/// Push call/new argument expressions onto `analyzer.work`.
fn push_args<'a>(analyzer: &mut ReachAnalyzer<'a>, args: &'a [Argument<'a>]) {
    for arg in args {
        if let Some(expr) = arg.as_expression() {
            analyzer.work.push(BodyTask::Expr(expr));
        }
    }
}

/// Scan collection, member, chain, or template expressions for nested functions/classes.
fn scan_compound_expr<'a>(analyzer: &mut ReachAnalyzer<'a>, expr: &'a Expression<'a>) {
    if let Expression::ArrayExpression(arr) = expr {
        for elem in &arr.elements {
            if let ArrayExpressionElement::SpreadElement(spread) = elem {
                analyzer.work.push(BodyTask::Expr(&spread.argument));
            } else if let Some(item) = elem.as_expression() {
                analyzer.work.push(BodyTask::Expr(item));
            } else {
                // Array elision hole.
            }
        }
    } else if let Expression::ObjectExpression(obj) = expr {
        for prop in &obj.properties {
            match prop {
                ObjectPropertyKind::ObjectProperty(item) => {
                    analyzer.work.push(BodyTask::Expr(&item.value));
                }
                ObjectPropertyKind::SpreadProperty(spread) => {
                    analyzer.work.push(BodyTask::Expr(&spread.argument));
                }
            }
        }
    } else if let Expression::ChainExpression(chain) = expr {
        match &chain.expression {
            ChainElement::CallExpression(call) => {
                analyzer.work.push(BodyTask::Expr(&call.callee));
                push_args(analyzer, &call.arguments);
            }
            ChainElement::ComputedMemberExpression(mem) => {
                analyzer.work.push(BodyTask::Expr(&mem.object));
                analyzer.work.push(BodyTask::Expr(&mem.expression));
            }
            ChainElement::StaticMemberExpression(mem) => {
                analyzer.work.push(BodyTask::Expr(&mem.object));
            }
            ChainElement::PrivateFieldExpression(mem) => {
                analyzer.work.push(BodyTask::Expr(&mem.object));
            }
            ChainElement::TSNonNullExpression(non_null) => {
                analyzer.work.push(BodyTask::Expr(&non_null.expression));
            }
        }
    } else if let Expression::ComputedMemberExpression(mem) = expr {
        analyzer.work.push(BodyTask::Expr(&mem.object));
        analyzer.work.push(BodyTask::Expr(&mem.expression));
    } else if let Expression::StaticMemberExpression(mem) = expr {
        analyzer.work.push(BodyTask::Expr(&mem.object));
    } else if let Expression::PrivateFieldExpression(mem) = expr {
        analyzer.work.push(BodyTask::Expr(&mem.object));
    } else if let Expression::TemplateLiteral(tpl) = expr {
        for item in &tpl.expressions {
            analyzer.work.push(BodyTask::Expr(item));
        }
    } else if let Expression::TaggedTemplateExpression(tagged) = expr {
        analyzer.work.push(BodyTask::Expr(&tagged.tag));
        for item in &tagged.quasi.expressions {
            analyzer.work.push(BodyTask::Expr(item));
        }
    } else {
        // Unreachable for callers passing only compound expression variants.
    }
}

/// Scan an expression iteratively for nested functions, arrow functions, and classes.
pub(super) fn scan_expr<'a>(analyzer: &mut ReachAnalyzer<'a>, expr: &'a Expression<'a>) {
    match expr {
        Expression::FunctionExpression(func) => analyzer.work.push(BodyTask::Func(func)),
        Expression::ClassExpression(class) => analyzer.work.push(BodyTask::Class(class)),
        Expression::ArrowFunctionExpression(arrow) => {
            analyzer.queue_fresh_stmts(arrow.body.span, &arrow.body.statements);
        }
        Expression::ParenthesizedExpression(paren) => {
            analyzer.work.push(BodyTask::Expr(&paren.expression));
        }
        Expression::UnaryExpression(unary) => analyzer.work.push(BodyTask::Expr(&unary.argument)),
        Expression::AwaitExpression(await_expr) => {
            analyzer.work.push(BodyTask::Expr(&await_expr.argument));
        }
        Expression::YieldExpression(yield_expr) => {
            if let Some(arg) = &yield_expr.argument {
                analyzer.work.push(BodyTask::Expr(arg));
            }
        }
        Expression::BinaryExpression(bin) => {
            analyzer.work.push(BodyTask::Expr(&bin.left));
            analyzer.work.push(BodyTask::Expr(&bin.right));
        }
        Expression::LogicalExpression(log) => {
            analyzer.work.push(BodyTask::Expr(&log.left));
            analyzer.work.push(BodyTask::Expr(&log.right));
        }
        Expression::ConditionalExpression(cond) => {
            analyzer.work.push(BodyTask::Expr(&cond.test));
            analyzer.work.push(BodyTask::Expr(&cond.consequent));
            analyzer.work.push(BodyTask::Expr(&cond.alternate));
        }
        Expression::AssignmentExpression(assign) => {
            analyzer.work.push(BodyTask::Expr(&assign.right));
        }
        Expression::SequenceExpression(seq) => {
            for item in &seq.expressions {
                analyzer.work.push(BodyTask::Expr(item));
            }
        }
        Expression::CallExpression(call) => {
            analyzer.work.push(BodyTask::Expr(&call.callee));
            push_args(analyzer, &call.arguments);
        }
        Expression::NewExpression(call) => {
            analyzer.work.push(BodyTask::Expr(&call.callee));
            push_args(analyzer, &call.arguments);
        }
        Expression::ArrayExpression(_)
        | Expression::ObjectExpression(_)
        | Expression::ChainExpression(_)
        | Expression::ComputedMemberExpression(_)
        | Expression::StaticMemberExpression(_)
        | Expression::PrivateFieldExpression(_)
        | Expression::TemplateLiteral(_)
        | Expression::TaggedTemplateExpression(_) => scan_compound_expr(analyzer, expr),
        Expression::TSAsExpression(cast) => analyzer.work.push(BodyTask::Expr(&cast.expression)),
        Expression::TSSatisfiesExpression(cast) => {
            analyzer.work.push(BodyTask::Expr(&cast.expression));
        }
        Expression::TSTypeAssertion(cast) => analyzer.work.push(BodyTask::Expr(&cast.expression)),
        Expression::TSNonNullExpression(non_null) => {
            analyzer.work.push(BodyTask::Expr(&non_null.expression));
        }
        Expression::TSInstantiationExpression(inst) => {
            analyzer.work.push(BodyTask::Expr(&inst.expression));
        }
        Expression::BooleanLiteral(_)
        | Expression::NullLiteral(_)
        | Expression::NumericLiteral(_)
        | Expression::BigIntLiteral(_)
        | Expression::RegExpLiteral(_)
        | Expression::StringLiteral(_)
        | Expression::Identifier(_)
        | Expression::Super(_)
        | Expression::ImportExpression(_)
        | Expression::ThisExpression(_)
        | Expression::UpdateExpression(_)
        | Expression::PrivateInExpression(_)
        | Expression::ImportMeta(_)
        | Expression::NewTarget(_)
        | Expression::JSXElement(_)
        | Expression::JSXFragment(_)
        | Expression::V8IntrinsicExpression(_) => {}
    }
}
