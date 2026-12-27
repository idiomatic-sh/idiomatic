//! Iterative nested-root scanner supporting `flow_reach`.

use super::flow_reach::{BodyTask, ReachAnalyzer};
pub(in super::super) use super::flow_reach_map::ReachabilityMap;
use oxc_ast::ast::{
    Argument, ArrayExpressionElement, AssignmentTarget, AssignmentTargetMaybeDefault,
    AssignmentTargetPattern, AssignmentTargetProperty, BindingPattern, ChainElement, Class,
    ClassElement, Declaration, Decorator, ExportDefaultDeclarationKind, Expression, ForStatement,
    ForStatementInit, ForStatementLeft, Function, JSXAttributeItem, JSXAttributeValue, JSXChild,
    JSXElement, JSXExpression, JSXFragment, MemberExpression, ObjectPropertyKind,
    SimpleAssignmentTarget, Statement, TSModuleBlock, TSModuleDeclaration, TSModuleDeclarationBody,
    VariableDeclaration,
};
use oxc_ast::{
    match_assignment_target_pattern, match_expression, match_member_expression,
    match_simple_assignment_target,
};
use oxc_span::GetSpan as _;
use ryo_language::Flag;

/// Queue binding-pattern expressions and initializers of one `VariableDeclaration`.
fn push_var_decls<'a>(analyzer: &mut ReachAnalyzer<'a>, var_decl: &'a VariableDeclaration<'a>) {
    let dead = analyzer.in_dead;
    for decl in &var_decl.declarations {
        analyzer.work.push(BodyTask::BindingPat(&decl.id, dead));
        if let Some(init) = &decl.init {
            analyzer.push_expr(init);
        }
    }
}

/// Static policy for queuing binding-pattern expressions and nested patterns.
trait BindingPatPolicy {
    /// Queue a default initializer or computed key expression encountered in a binding pattern.
    fn queue_expr<'a>(analyzer: &mut ReachAnalyzer<'a>, expr: &'a Expression<'a>);
    /// Queue a nested child binding pattern onto `analyzer.work`.
    fn queue_child<'a>(analyzer: &mut ReachAnalyzer<'a>, child: &'a BindingPattern<'a>);
}

/// Surrounding-context binding pattern policy (variable declarations, `catch` params).
struct SurroundingPat;

impl BindingPatPolicy for SurroundingPat {
    #[inline]
    fn queue_expr<'a>(analyzer: &mut ReachAnalyzer<'a>, expr: &'a Expression<'a>) {
        analyzer.push_expr(expr);
    }

    #[inline]
    fn queue_child<'a>(analyzer: &mut ReachAnalyzer<'a>, child: &'a BindingPattern<'a>) {
        analyzer
            .work
            .push(BodyTask::BindingPat(child, analyzer.in_dead));
    }
}

/// Fresh-root binding pattern policy (formal function/arrow parameters).
struct FreshRootPat;

impl BindingPatPolicy for FreshRootPat {
    #[inline]
    fn queue_expr<'a>(analyzer: &mut ReachAnalyzer<'a>, expr: &'a Expression<'a>) {
        analyzer.record_fresh_root(expr.span());
        analyzer.work.push(BodyTask::Expr(expr, Flag::Lowered));
    }

    #[inline]
    fn queue_child<'a>(analyzer: &mut ReachAnalyzer<'a>, child: &'a BindingPattern<'a>) {
        analyzer
            .work
            .push(BodyTask::FreshBindingPat(child, analyzer.in_dead));
    }
}

/// Queue child binding patterns, default initializers, and computed keys under static policy `P`.
fn scan_binding_pat_with<'a, P>(analyzer: &mut ReachAnalyzer<'a>, pat: &'a BindingPattern<'a>)
where
    P: BindingPatPolicy,
{
    match pat {
        BindingPattern::BindingIdentifier(_) => {}
        BindingPattern::AssignmentPattern(assign) => {
            P::queue_expr(analyzer, &assign.right);
            P::queue_child(analyzer, &assign.left);
        }
        BindingPattern::ObjectPattern(obj) => {
            for prop in &obj.properties {
                if prop.computed
                    && let Some(key_expr) = prop.key.as_expression()
                {
                    P::queue_expr(analyzer, key_expr);
                }
                P::queue_child(analyzer, &prop.value);
            }
            if let Some(rest) = &obj.rest {
                P::queue_child(analyzer, &rest.argument);
            }
        }
        BindingPattern::ArrayPattern(arr) => {
            for elem in arr.elements.iter().flatten() {
                P::queue_child(analyzer, elem);
            }
            if let Some(rest) = &arr.rest {
                P::queue_child(analyzer, &rest.argument);
            }
        }
    }
}

/// Queue child binding patterns, default initializers, and computed keys in the surrounding context.
pub(super) fn scan_binding_pat<'a>(analyzer: &mut ReachAnalyzer<'a>, pat: &'a BindingPattern<'a>) {
    scan_binding_pat_with::<SurroundingPat>(analyzer, pat);
}

/// Queue formal-parameter child binding patterns, defaults, and computed keys as fresh roots.
pub(super) fn scan_fresh_binding_pat<'a>(
    analyzer: &mut ReachAnalyzer<'a>,
    pat: &'a BindingPattern<'a>,
) {
    scan_binding_pat_with::<FreshRootPat>(analyzer, pat);
}

/// Queue child expressions of a `MemberExpression` inside an assignment target.
fn scan_member_target<'a>(analyzer: &mut ReachAnalyzer<'a>, mem: &'a MemberExpression<'a>) {
    match mem {
        MemberExpression::ComputedMemberExpression(comp) => {
            analyzer.push_expr(&comp.object);
            analyzer.push_expr(&comp.expression);
        }
        MemberExpression::StaticMemberExpression(stat) => analyzer.push_expr(&stat.object),
        MemberExpression::PrivateFieldExpression(priv_mem) => analyzer.push_expr(&priv_mem.object),
    }
}

/// Queue child tasks from an `AssignmentTargetMaybeDefault`.
fn queue_target_maybe_default<'a>(
    analyzer: &mut ReachAnalyzer<'a>,
    target: &'a AssignmentTargetMaybeDefault<'a>,
) {
    let dead = analyzer.in_dead;
    if let AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(with_def) = target {
        analyzer
            .work
            .push(BodyTask::AssignTarget(&with_def.binding, dead));
        analyzer.push_expr(&with_def.init);
    } else if let Some(inner) = target.as_assignment_target() {
        analyzer.work.push(BodyTask::AssignTarget(inner, dead));
    } else {
        // Exhausted `AssignmentTargetMaybeDefault` variants.
    }
}

/// Queue child expressions inside a `SimpleAssignmentTarget`.
fn scan_simple_target<'a>(
    analyzer: &mut ReachAnalyzer<'a>,
    simple: &'a SimpleAssignmentTarget<'a>,
) {
    match simple {
        SimpleAssignmentTarget::AssignmentTargetIdentifier(_) => {}
        SimpleAssignmentTarget::TSAsExpression(cast) => {
            analyzer.push_expr(&cast.expression);
        }
        SimpleAssignmentTarget::TSSatisfiesExpression(cast) => {
            analyzer.push_expr(&cast.expression);
        }
        SimpleAssignmentTarget::TSNonNullExpression(non_null) => {
            analyzer.push_expr(&non_null.expression);
        }
        SimpleAssignmentTarget::TSTypeAssertion(cast) => {
            analyzer.push_expr(&cast.expression);
        }
        match_member_expression!(SimpleAssignmentTarget) => {
            scan_member_target(analyzer, simple.to_member_expression());
        }
    }
}

/// Queue default initializers, computed keys, and member expressions inside an `AssignmentTarget`.
pub(super) fn scan_assign_target<'a>(
    analyzer: &mut ReachAnalyzer<'a>,
    target: &'a AssignmentTarget<'a>,
) {
    let dead = analyzer.in_dead;
    match target {
        match_simple_assignment_target!(AssignmentTarget) => {
            scan_simple_target(analyzer, target.to_simple_assignment_target());
        }
        match_assignment_target_pattern!(AssignmentTarget) => {
            match target.to_assignment_target_pattern() {
                AssignmentTargetPattern::ArrayAssignmentTarget(arr) => {
                    for elem in arr.elements.iter().flatten() {
                        queue_target_maybe_default(analyzer, elem);
                    }
                    if let Some(rest) = &arr.rest {
                        analyzer
                            .work
                            .push(BodyTask::AssignTarget(&rest.target, dead));
                    }
                }
                AssignmentTargetPattern::ObjectAssignmentTarget(obj) => {
                    for prop in &obj.properties {
                        match prop {
                            AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(item) => {
                                if let Some(init) = &item.init {
                                    analyzer.push_expr(init);
                                }
                            }
                            AssignmentTargetProperty::AssignmentTargetPropertyProperty(item) => {
                                if item.computed
                                    && let Some(key_expr) = item.name.as_expression()
                                {
                                    analyzer.push_expr(key_expr);
                                }
                                queue_target_maybe_default(analyzer, &item.binding);
                            }
                        }
                    }
                    if let Some(rest) = &obj.rest {
                        analyzer
                            .work
                            .push(BodyTask::AssignTarget(&rest.target, dead));
                    }
                }
            }
        }
    }
}

/// Queue decorator expressions onto `analyzer.work` in the surrounding context.
fn push_decorators<'a>(analyzer: &mut ReachAnalyzer<'a>, decorators: &'a [Decorator<'a>]) {
    for dec in decorators {
        analyzer.push_expr(&dec.expression);
    }
}

/// Queue formal parameter decorators, initializers, and binding-pattern expressions.
fn queue_params<'a>(
    analyzer: &mut ReachAnalyzer<'a>,
    params: &'a oxc_ast::ast::FormalParameters<'a>,
) {
    let dead = analyzer.in_dead;
    for param in &params.items {
        push_decorators(analyzer, &param.decorators);
        if let Some(init) = &param.initializer {
            analyzer.record_fresh_root(init.span());
            analyzer.work.push(BodyTask::Expr(init, Flag::Lowered));
        }
        analyzer
            .work
            .push(BodyTask::FreshBindingPat(&param.pattern, dead));
    }
    if let Some(rest) = &params.rest {
        push_decorators(analyzer, &rest.decorators);
        analyzer
            .work
            .push(BodyTask::FreshBindingPat(&rest.rest.argument, dead));
    }
}

/// Queue a nested function body and parameter defaults as fresh reachable roots.
pub(super) fn queue_func<'a>(analyzer: &mut ReachAnalyzer<'a>, func: &'a Function<'a>) {
    if let Some(body) = &func.body {
        analyzer.queue_fresh_stmts(body.span, &body.statements);
    }
    queue_params(analyzer, &func.params);
}

/// Queue a nested class's decorators, methods, computed keys, field initializers, and static blocks.
pub(super) fn queue_class<'a>(analyzer: &mut ReachAnalyzer<'a>, class: &'a Class<'a>) {
    push_decorators(analyzer, &class.decorators);
    if let Some(super_class) = &class.super_class {
        analyzer.push_expr(super_class);
    }
    for elem in &class.body.body {
        match elem {
            ClassElement::MethodDefinition(method) => {
                push_decorators(analyzer, &method.decorators);
                if method.computed
                    && let Some(key_expr) = method.key.as_expression()
                {
                    analyzer.push_expr(key_expr);
                }
                queue_func(analyzer, &method.value);
            }
            ClassElement::PropertyDefinition(prop) => {
                push_decorators(analyzer, &prop.decorators);
                if prop.computed
                    && let Some(key_expr) = prop.key.as_expression()
                {
                    analyzer.push_expr(key_expr);
                }
                if let Some(val) = &prop.value {
                    analyzer.record_fresh_root(val.span());
                    analyzer.work.push(BodyTask::Expr(val, Flag::Lowered));
                }
            }
            ClassElement::AccessorProperty(prop) => {
                push_decorators(analyzer, &prop.decorators);
                if prop.computed
                    && let Some(key_expr) = prop.key.as_expression()
                {
                    analyzer.push_expr(key_expr);
                }
                if let Some(val) = &prop.value {
                    analyzer.record_fresh_root(val.span());
                    analyzer.work.push(BodyTask::Expr(val, Flag::Lowered));
                }
            }
            ClassElement::StaticBlock(block) => {
                analyzer.queue_fresh_stmts(block.span, &block.body);
            }
            ClassElement::TSIndexSignature(_) => {}
        }
    }
}

/// Queue `for-in` / `for-of` left-hand binding pattern or assignment target expressions.
pub(super) fn queue_for_left<'a>(analyzer: &mut ReachAnalyzer<'a>, left: &'a ForStatementLeft<'a>) {
    if let ForStatementLeft::VariableDeclaration(var_decl) = left {
        push_var_decls(analyzer, var_decl);
    } else if let Some(target) = left.as_assignment_target() {
        analyzer
            .work
            .push(BodyTask::AssignTarget(target, analyzer.in_dead));
    } else {
        // Exhausted `ForStatementLeft` variants.
    }
}

/// Queue `for (init; test; update)` expressions for nested-root scanning.
pub(super) fn queue_for_headers<'a>(
    analyzer: &mut ReachAnalyzer<'a>,
    for_stmt: &'a ForStatement<'a>,
) {
    if let Some(init) = &for_stmt.init {
        if let ForStatementInit::VariableDeclaration(var_decl) = init {
            push_var_decls(analyzer, var_decl);
        } else if let Some(expr) = init.as_expression() {
            analyzer.push_expr(expr);
        } else {
            // Other init forms contain no nested functions or classes.
        }
    }
    if let Some(test) = &for_stmt.test {
        analyzer.push_expr(test);
    }
    if let Some(update) = &for_stmt.update {
        analyzer.push_expr(update);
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
        analyzer.push_expr(expr);
    } else {
        // Type-only default exports have no executable bodies.
    }
}

/// Result of iteratively unwrapping a dotted `TSModuleDeclaration` chain to its body block.
enum ModuleBlockLookup<'a> {
    /// Ambient module declaration with no body (`declare module "x";`).
    Absent,
    /// Innermost `TSModuleBlock` body of the namespace chain.
    Present(&'a TSModuleBlock<'a>),
}

/// Iteratively unwrap a dotted `TSModuleDeclaration` chain (`namespace A.B.C { ... }`) to its block.
fn unwrap_ts_module_block<'a>(mut decl: &'a TSModuleDeclaration<'a>) -> ModuleBlockLookup<'a> {
    loop {
        let Some(body) = &decl.body else {
            return ModuleBlockLookup::Absent;
        };
        match body {
            TSModuleDeclarationBody::TSModuleBlock(block) => {
                return ModuleBlockLookup::Present(block);
            }
            TSModuleDeclarationBody::TSModuleDeclaration(inner) => decl = inner,
        }
    }
}

/// Queue the innermost body block of a `TSModuleDeclaration` (including dotted chains) as fresh statements.
fn queue_ts_module<'a>(analyzer: &mut ReachAnalyzer<'a>, decl: &'a TSModuleDeclaration<'a>) {
    if let ModuleBlockLookup::Present(block) = unwrap_ts_module_block(decl) {
        analyzer.queue_fresh_stmts(block.span, &block.body);
    }
}

/// Queue nested roots from a declaration/export/module statement.
pub(super) fn queue_stmt_decl<'a>(analyzer: &mut ReachAnalyzer<'a>, stmt: &'a Statement<'a>) {
    if let Statement::VariableDeclaration(var_decl) = stmt {
        push_var_decls(analyzer, var_decl);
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
        queue_ts_module(analyzer, module_decl);
    } else {
        // Unreachable for callers passing only declaration/export/module statements.
    }
}

/// Queue nested roots inside a `Declaration`.
pub(super) fn queue_declaration<'a>(analyzer: &mut ReachAnalyzer<'a>, decl: &'a Declaration<'a>) {
    match decl {
        Declaration::FunctionDeclaration(func) => queue_func(analyzer, func),
        Declaration::ClassDeclaration(class) => queue_class(analyzer, class),
        Declaration::VariableDeclaration(var_decl) => push_var_decls(analyzer, var_decl),
        Declaration::TSModuleDeclaration(module_decl) => queue_ts_module(analyzer, module_decl),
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
        analyzer.push_expr(&whl.test);
        stmts.push(&whl.body);
    } else if let Statement::DoWhileStatement(dowhl) = stmt {
        analyzer.push_expr(&dowhl.test);
        stmts.push(&dowhl.body);
    } else if let Statement::ForStatement(for_stmt) = stmt {
        queue_for_headers(analyzer, for_stmt);
        stmts.push(&for_stmt.body);
    } else if let Statement::ForInStatement(for_in) = stmt {
        queue_for_left(analyzer, &for_in.left);
        analyzer.push_expr(&for_in.right);
        stmts.push(&for_in.body);
    } else if let Statement::ForOfStatement(for_of) = stmt {
        queue_for_left(analyzer, &for_of.left);
        analyzer.push_expr(&for_of.right);
        stmts.push(&for_of.body);
    } else if let Statement::SwitchStatement(sw) = stmt {
        analyzer.push_expr(&sw.discriminant);
        for case in &sw.cases {
            if let Some(test) = &case.test {
                analyzer.push_expr(test);
            }
        }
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
            Statement::ExpressionStatement(expr) => analyzer.push_expr(&expr.expression),
            Statement::ReturnStatement(ret) => {
                if let Some(arg) = &ret.argument {
                    analyzer.push_expr(arg);
                }
            }
            Statement::ThrowStatement(throw_stmt) => analyzer.push_expr(&throw_stmt.argument),
            Statement::IfStatement(if_stmt) => {
                analyzer.push_expr(&if_stmt.test);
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
                    if let Some(param) = &handler.param {
                        analyzer
                            .work
                            .push(BodyTask::BindingPat(&param.pattern, analyzer.in_dead));
                    }
                    stmts.extend(handler.body.body.iter());
                }
                if let Some(fin) = &try_stmt.finalizer {
                    stmts.extend(fin.body.iter());
                }
            }
            Statement::LabeledStatement(labeled) => stmts.push(&labeled.body),
            Statement::WithStatement(with_stmt) => {
                analyzer.push_expr(&with_stmt.object);
                stmts.push(&with_stmt.body);
            }
            Statement::VariableDeclaration(var_decl) => push_var_decls(analyzer, var_decl),
            Statement::ExportDefaultDeclaration(exp) => {
                queue_export_default(analyzer, &exp.declaration);
            }
            Statement::ExportNamedDeclaration(exp) => {
                if let Some(decl) = &exp.declaration {
                    queue_declaration(analyzer, decl);
                }
            }
            Statement::TSModuleDeclaration(module_decl) => {
                if let ModuleBlockLookup::Present(block) = unwrap_ts_module_block(module_decl) {
                    stmts.extend(block.body.iter());
                }
            }
            Statement::TSExportAssignment(exp) => analyzer.push_expr(&exp.expression),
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
            | Statement::TSNamespaceExportDeclaration(_) => {}
        }
    }
}

/// Push call/new argument expressions (including spread arguments) onto `analyzer.work`.
fn push_args<'a>(analyzer: &mut ReachAnalyzer<'a>, args: &'a [Argument<'a>]) {
    for arg in args {
        let expr = match arg {
            Argument::SpreadElement(spread) => &spread.argument,
            match_expression!(Argument) => arg.to_expression(),
        };
        analyzer.push_expr(expr);
    }
}

/// Queue any executable expression inside a `JSXExpression`.
fn push_jsx_expression<'a>(analyzer: &mut ReachAnalyzer<'a>, expr: &'a JSXExpression<'a>) {
    match expr {
        JSXExpression::EmptyExpression(_) => {}
        match_expression!(JSXExpression) => analyzer.push_expr(expr.to_expression()),
    }
}

/// Queue nested JSX elements, fragments, and expression containers from `children`.
fn scan_jsx_children<'a>(analyzer: &mut ReachAnalyzer<'a>, children: &'a [JSXChild<'a>]) {
    let dead = analyzer.in_dead;
    for child in children {
        match child {
            JSXChild::Element(elem) => analyzer.work.push(BodyTask::JsxElement(elem, dead)),
            JSXChild::Fragment(frag) => analyzer.work.push(BodyTask::JsxFragment(frag, dead)),
            JSXChild::ExpressionContainer(container) => {
                push_jsx_expression(analyzer, &container.expression);
            }
            JSXChild::Spread(spread) => analyzer.push_expr(&spread.expression),
            JSXChild::Text(_) => {}
        }
    }
}

/// Scan a `JSXElement`'s attribute expressions and children iteratively.
pub(super) fn scan_jsx_element<'a>(analyzer: &mut ReachAnalyzer<'a>, elem: &'a JSXElement<'a>) {
    let dead = analyzer.in_dead;
    for attr in &elem.opening_element.attributes {
        match attr {
            JSXAttributeItem::Attribute(item) => {
                if let Some(val) = &item.value {
                    match val {
                        JSXAttributeValue::ExpressionContainer(container) => {
                            push_jsx_expression(analyzer, &container.expression);
                        }
                        JSXAttributeValue::Element(child) => {
                            analyzer.work.push(BodyTask::JsxElement(child, dead));
                        }
                        JSXAttributeValue::Fragment(child) => {
                            analyzer.work.push(BodyTask::JsxFragment(child, dead));
                        }
                        JSXAttributeValue::StringLiteral(_) => {}
                    }
                }
            }
            JSXAttributeItem::SpreadAttribute(spread) => analyzer.push_expr(&spread.argument),
        }
    }
    scan_jsx_children(analyzer, &elem.children);
}

/// Scan a `JSXFragment`'s children iteratively.
pub(super) fn scan_jsx_fragment<'a>(analyzer: &mut ReachAnalyzer<'a>, frag: &'a JSXFragment<'a>) {
    scan_jsx_children(analyzer, &frag.children);
}

/// Scan collection, member, chain, or template expressions for nested functions/classes.
fn scan_compound_expr<'a>(analyzer: &mut ReachAnalyzer<'a>, expr: &'a Expression<'a>) {
    if let Expression::ArrayExpression(arr) = expr {
        for elem in &arr.elements {
            match elem {
                ArrayExpressionElement::SpreadElement(spread) => {
                    analyzer.push_expr(&spread.argument);
                }
                ArrayExpressionElement::Elision(_) => {}
                match_expression!(ArrayExpressionElement) => {
                    analyzer.push_expr(elem.to_expression());
                }
            }
        }
    } else if let Expression::ObjectExpression(obj) = expr {
        for prop in &obj.properties {
            match prop {
                ObjectPropertyKind::ObjectProperty(item) => {
                    if item.computed
                        && let Some(key_expr) = item.key.as_expression()
                    {
                        analyzer.push_expr(key_expr);
                    }
                    analyzer.push_expr(&item.value);
                }
                ObjectPropertyKind::SpreadProperty(spread) => analyzer.push_expr(&spread.argument),
            }
        }
    } else if let Expression::ChainExpression(chain) = expr {
        match &chain.expression {
            ChainElement::CallExpression(call) => {
                analyzer.push_expr(&call.callee);
                push_args(analyzer, &call.arguments);
            }
            ChainElement::ComputedMemberExpression(mem) => {
                analyzer.push_expr(&mem.object);
                analyzer.push_expr(&mem.expression);
            }
            ChainElement::StaticMemberExpression(mem) => analyzer.push_expr(&mem.object),
            ChainElement::PrivateFieldExpression(mem) => analyzer.push_expr(&mem.object),
            ChainElement::TSNonNullExpression(non_null) => analyzer.push_expr(&non_null.expression),
        }
    } else if let Expression::ComputedMemberExpression(mem) = expr {
        analyzer.push_expr(&mem.object);
        analyzer.push_expr(&mem.expression);
    } else if let Expression::StaticMemberExpression(mem) = expr {
        analyzer.push_expr(&mem.object);
    } else if let Expression::PrivateFieldExpression(mem) = expr {
        analyzer.push_expr(&mem.object);
    } else if let Expression::TemplateLiteral(tpl) = expr {
        for item in &tpl.expressions {
            analyzer.push_expr(item);
        }
    } else if let Expression::TaggedTemplateExpression(tagged) = expr {
        analyzer.push_expr(&tagged.tag);
        for item in &tagged.quasi.expressions {
            analyzer.push_expr(item);
        }
    } else {
        // Unreachable for callers passing only compound expression variants.
    }
}

/// Scan an expression iteratively for nested functions, arrow functions, classes, and JSX callbacks.
pub(super) fn scan_expr<'a>(analyzer: &mut ReachAnalyzer<'a>, expr: &'a Expression<'a>) {
    let dead = analyzer.in_dead;
    match expr {
        Expression::FunctionExpression(func) => analyzer.work.push(BodyTask::Func(func, dead)),
        Expression::ClassExpression(class) => analyzer.work.push(BodyTask::Class(class, dead)),
        Expression::ArrowFunctionExpression(arrow) => {
            analyzer.queue_fresh_stmts(arrow.body.span, &arrow.body.statements);
            queue_params(analyzer, &arrow.params);
        }
        Expression::JSXElement(elem) => analyzer.work.push(BodyTask::JsxElement(elem, dead)),
        Expression::JSXFragment(frag) => analyzer.work.push(BodyTask::JsxFragment(frag, dead)),
        Expression::ParenthesizedExpression(paren) => analyzer.push_expr(&paren.expression),
        Expression::UnaryExpression(unary) => analyzer.push_expr(&unary.argument),
        Expression::AwaitExpression(await_expr) => analyzer.push_expr(&await_expr.argument),
        Expression::YieldExpression(yield_expr) => {
            if let Some(arg) = &yield_expr.argument {
                analyzer.push_expr(arg);
            }
        }
        Expression::BinaryExpression(bin) => {
            analyzer.push_expr(&bin.left);
            analyzer.push_expr(&bin.right);
        }
        Expression::LogicalExpression(log) => {
            analyzer.push_expr(&log.left);
            analyzer.push_expr(&log.right);
        }
        Expression::ConditionalExpression(cond) => {
            analyzer.push_expr(&cond.test);
            analyzer.push_expr(&cond.consequent);
            analyzer.push_expr(&cond.alternate);
        }
        Expression::AssignmentExpression(assign) => {
            analyzer
                .work
                .push(BodyTask::AssignTarget(&assign.left, dead));
            analyzer.push_expr(&assign.right);
        }
        Expression::SequenceExpression(seq) => {
            for item in &seq.expressions {
                analyzer.push_expr(item);
            }
        }
        Expression::CallExpression(call) => {
            analyzer.push_expr(&call.callee);
            push_args(analyzer, &call.arguments);
        }
        Expression::NewExpression(call) => {
            analyzer.push_expr(&call.callee);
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
        Expression::TSAsExpression(cast) => analyzer.push_expr(&cast.expression),
        Expression::TSSatisfiesExpression(cast) => analyzer.push_expr(&cast.expression),
        Expression::TSTypeAssertion(cast) => analyzer.push_expr(&cast.expression),
        Expression::TSNonNullExpression(non_null) => analyzer.push_expr(&non_null.expression),
        Expression::TSInstantiationExpression(inst) => analyzer.push_expr(&inst.expression),
        Expression::ImportExpression(imp) => {
            analyzer.push_expr(&imp.source);
            if let Some(options) = &imp.options {
                analyzer.push_expr(options);
            }
        }
        Expression::UpdateExpression(upd) => scan_simple_target(analyzer, &upd.argument),
        Expression::PrivateInExpression(priv_in) => analyzer.push_expr(&priv_in.right),
        Expression::V8IntrinsicExpression(v8) => push_args(analyzer, &v8.arguments),
        Expression::BooleanLiteral(_)
        | Expression::NullLiteral(_)
        | Expression::NumericLiteral(_)
        | Expression::BigIntLiteral(_)
        | Expression::RegExpLiteral(_)
        | Expression::StringLiteral(_)
        | Expression::Identifier(_)
        | Expression::Super(_)
        | Expression::ThisExpression(_)
        | Expression::ImportMeta(_)
        | Expression::NewTarget(_) => {}
    }
}
