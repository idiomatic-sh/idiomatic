//! Iterative nested-root scanner supporting `flow_reach`.

use super::flow_reach_map::ReachabilityMap;
use oxc_ast::ast::{
    Argument, ArrayExpressionElement, AssignmentTarget, AssignmentTargetMaybeDefault,
    AssignmentTargetPattern, AssignmentTargetProperty, BindingPattern, ChainElement, Class,
    ClassElement, Declaration, Decorator, ExportDefaultDeclarationKind, Expression, ForStatement,
    ForStatementInit, ForStatementLeft, FormalParameters, Function, JSXElement, JSXFragment,
    MemberExpression, ObjectPropertyKind, SimpleAssignmentTarget, Statement, TSEnumDeclaration,
    TSEnumMemberName, TSModuleDeclaration, TSModuleDeclarationBody, VariableDeclaration,
};
use oxc_ast::{
    match_assignment_target_pattern, match_expression, match_member_expression,
    match_simple_assignment_target,
};
use oxc_span::{GetSpan as _, Span};
use ryo_language::Flag;

/// Pending executable body queued for fresh-root reachability analysis.
pub(super) enum BodyTask<'a> {
    /// Slice of statements starting freshly reachable.
    Stmts(&'a [Statement<'a>]),
    /// Expression scanned iteratively for nested functions, arrows, classes, and JSX (`in_dead`).
    Expr(&'a Expression<'a>, Flag),
    /// Binding pattern scanned for default initializers and computed property keys (`in_dead`).
    BindingPat(&'a BindingPattern<'a>, Flag),
    /// Formal-parameter binding pattern whose defaults/computed keys are fresh roots (`enclosing_dead`).
    FreshBindingPat(&'a BindingPattern<'a>, Flag),
    /// Assignment target scanned for defaults, computed keys, and member expressions (`in_dead`).
    AssignTarget(&'a AssignmentTarget<'a>, Flag),
    /// Class body scanned for methods, field initializers, and static blocks (`in_dead`).
    Class(&'a Class<'a>, Flag),
    /// Function body starting freshly reachable (`in_dead`).
    Func(&'a Function<'a>, Flag),
    /// JSX element scanned iteratively for attribute expressions and nested children (`in_dead`).
    JsxElement(&'a JSXElement<'a>, Flag),
    /// JSX fragment scanned iteratively for nested children (`in_dead`).
    JsxFragment(&'a JSXFragment<'a>, Flag),
    /// Dotted or block `TSModuleDeclaration` whose innermost block starts freshly reachable (`in_dead`).
    TsModuleFresh(&'a TSModuleDeclaration<'a>, Flag),
}

/// One worklist entry for scanning unreachable subtrees without nested loops.
enum DeadItem<'a> {
    /// Unreachable statement to scan for nested functions/classes/expressions.
    Stmt(&'a Statement<'a>),
    /// Dotted or block `TSModuleDeclaration` inside unreachable code.
    TsModule(&'a TSModuleDeclaration<'a>),
}

/// Shared worklist and reachability map state owned by `ReachAnalyzer`.
pub(super) struct ReachWorkState<'a> {
    /// Recorded unreachable statement addresses and spans.
    pub(super) map: ReachabilityMap,
    /// Worklist of nested functions, arrows, classes, and expressions to inspect.
    pub(super) work: Vec<BodyTask<'a>>,
    /// Whether we are currently walking inside an unreachable region.
    pub(super) in_dead: Flag,
}

impl<'a> ReachWorkState<'a> {
    /// Record a freshly reachable nested root span when discovered inside dead code.
    pub(super) fn record_fresh_root(&mut self, span: Span) {
        if self.in_dead == Flag::Raised {
            self.map.push_fresh_root(span);
        }
    }

    /// Record a freshly reachable nested root span and queue its statements for analysis.
    pub(super) fn queue_fresh_stmts(&mut self, span: Span, stmts: &'a [Statement<'a>]) {
        self.record_fresh_root(span);
        if !stmts.is_empty() {
            self.work.push(BodyTask::Stmts(stmts));
        }
    }

    /// Queue an expression carrying the current dead-region status.
    #[inline]
    pub(super) fn push_expr(&mut self, expr: &'a Expression<'a>) {
        self.work.push(BodyTask::Expr(expr, self.in_dead));
    }

    /// Queue binding-pattern expressions and initializers of one `VariableDeclaration`.
    fn push_var_decls(&mut self, var_decl: &'a VariableDeclaration<'a>) {
        let dead = self.in_dead;
        for decl in &var_decl.declarations {
            self.work.push(BodyTask::BindingPat(&decl.id, dead));
            if let Some(init) = &decl.init {
                self.push_expr(init);
            }
        }
    }

    /// Queue child binding patterns, default initializers, and computed keys in the surrounding context.
    pub(super) fn scan_binding_pat(&mut self, pat: &'a BindingPattern<'a>) {
        let dead = self.in_dead;
        match pat {
            BindingPattern::BindingIdentifier(_) => {}
            BindingPattern::AssignmentPattern(assign) => {
                self.push_expr(&assign.right);
                self.work.push(BodyTask::BindingPat(&assign.left, dead));
            }
            BindingPattern::ObjectPattern(obj) => {
                for prop in &obj.properties {
                    if prop.computed
                        && let Some(key_expr) = prop.key.as_expression()
                    {
                        self.push_expr(key_expr);
                    }
                    self.work.push(BodyTask::BindingPat(&prop.value, dead));
                }
                if let Some(rest) = &obj.rest {
                    self.work.push(BodyTask::BindingPat(&rest.argument, dead));
                }
            }
            BindingPattern::ArrayPattern(arr) => {
                for elem in arr.elements.iter().flatten() {
                    self.work.push(BodyTask::BindingPat(elem, dead));
                }
                if let Some(rest) = &arr.rest {
                    self.work.push(BodyTask::BindingPat(&rest.argument, dead));
                }
            }
        }
    }

    /// Queue formal-parameter child binding patterns, defaults, and computed keys as fresh roots.
    pub(super) fn scan_fresh_binding_pat(&mut self, pat: &'a BindingPattern<'a>) {
        let dead = self.in_dead;
        match pat {
            BindingPattern::BindingIdentifier(_) => {}
            BindingPattern::AssignmentPattern(assign) => {
                self.record_fresh_root(assign.right.span());
                self.work.push(BodyTask::Expr(&assign.right, Flag::Lowered));
                self.work
                    .push(BodyTask::FreshBindingPat(&assign.left, dead));
            }
            BindingPattern::ObjectPattern(obj) => {
                for prop in &obj.properties {
                    if prop.computed
                        && let Some(key_expr) = prop.key.as_expression()
                    {
                        self.record_fresh_root(key_expr.span());
                        self.work.push(BodyTask::Expr(key_expr, Flag::Lowered));
                    }
                    self.work.push(BodyTask::FreshBindingPat(&prop.value, dead));
                }
                if let Some(rest) = &obj.rest {
                    self.work
                        .push(BodyTask::FreshBindingPat(&rest.argument, dead));
                }
            }
            BindingPattern::ArrayPattern(arr) => {
                for elem in arr.elements.iter().flatten() {
                    self.work.push(BodyTask::FreshBindingPat(elem, dead));
                }
                if let Some(rest) = &arr.rest {
                    self.work
                        .push(BodyTask::FreshBindingPat(&rest.argument, dead));
                }
            }
        }
    }

    /// Queue child expressions of a `MemberExpression` inside an assignment target.
    fn scan_member_target(&mut self, mem: &'a MemberExpression<'a>) {
        match mem {
            MemberExpression::ComputedMemberExpression(comp) => {
                self.push_expr(&comp.object);
                self.push_expr(&comp.expression);
            }
            MemberExpression::StaticMemberExpression(stat) => self.push_expr(&stat.object),
            MemberExpression::PrivateFieldExpression(priv_mem) => {
                self.push_expr(&priv_mem.object);
            }
        }
    }

    /// Queue child tasks from an `AssignmentTargetMaybeDefault`.
    fn queue_target_maybe_default(&mut self, target: &'a AssignmentTargetMaybeDefault<'a>) {
        let dead = self.in_dead;
        if let AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(with_def) = target {
            self.work
                .push(BodyTask::AssignTarget(&with_def.binding, dead));
            self.push_expr(&with_def.init);
        } else if let Some(inner) = target.as_assignment_target() {
            self.work.push(BodyTask::AssignTarget(inner, dead));
        } else {
            // Exhausted `AssignmentTargetMaybeDefault` variants.
        }
    }

    /// Queue child expressions inside a `SimpleAssignmentTarget`.
    fn scan_simple_target(&mut self, simple: &'a SimpleAssignmentTarget<'a>) {
        match simple {
            SimpleAssignmentTarget::AssignmentTargetIdentifier(_) => {}
            SimpleAssignmentTarget::TSAsExpression(cast) => {
                self.push_expr(&cast.expression);
            }
            SimpleAssignmentTarget::TSSatisfiesExpression(cast) => {
                self.push_expr(&cast.expression);
            }
            SimpleAssignmentTarget::TSNonNullExpression(non_null) => {
                self.push_expr(&non_null.expression);
            }
            SimpleAssignmentTarget::TSTypeAssertion(cast) => {
                self.push_expr(&cast.expression);
            }
            match_member_expression!(SimpleAssignmentTarget) => {
                self.scan_member_target(simple.to_member_expression());
            }
        }
    }

    /// Queue default initializers, computed keys, and member expressions inside an `AssignmentTarget`.
    pub(super) fn scan_assign_target(&mut self, target: &'a AssignmentTarget<'a>) {
        let dead = self.in_dead;
        match target {
            match_simple_assignment_target!(AssignmentTarget) => {
                self.scan_simple_target(target.to_simple_assignment_target());
            }
            match_assignment_target_pattern!(AssignmentTarget) => {
                match target.to_assignment_target_pattern() {
                    AssignmentTargetPattern::ArrayAssignmentTarget(arr) => {
                        for elem in arr.elements.iter().flatten() {
                            self.queue_target_maybe_default(elem);
                        }
                        if let Some(rest) = &arr.rest {
                            self.work.push(BodyTask::AssignTarget(&rest.target, dead));
                        }
                    }
                    AssignmentTargetPattern::ObjectAssignmentTarget(obj) => {
                        for prop in &obj.properties {
                            match prop {
                                AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(
                                    item,
                                ) => {
                                    if let Some(init) = &item.init {
                                        self.push_expr(init);
                                    }
                                }
                                AssignmentTargetProperty::AssignmentTargetPropertyProperty(
                                    item,
                                ) => {
                                    if item.computed
                                        && let Some(key_expr) = item.name.as_expression()
                                    {
                                        self.push_expr(key_expr);
                                    }
                                    self.queue_target_maybe_default(&item.binding);
                                }
                            }
                        }
                        if let Some(rest) = &obj.rest {
                            self.work.push(BodyTask::AssignTarget(&rest.target, dead));
                        }
                    }
                }
            }
        }
    }

    /// Queue decorator expressions onto `self.work` in the surrounding context.
    fn push_decorators(&mut self, decorators: &'a [Decorator<'a>]) {
        for dec in decorators {
            self.push_expr(&dec.expression);
        }
    }

    /// Queue formal parameter decorators, initializers, and binding-pattern expressions.
    fn queue_params(&mut self, params: &'a FormalParameters<'a>) {
        let dead = self.in_dead;
        for param in &params.items {
            self.push_decorators(&param.decorators);
            if let Some(init) = &param.initializer {
                self.record_fresh_root(init.span());
                self.work.push(BodyTask::Expr(init, Flag::Lowered));
            }
            self.work
                .push(BodyTask::FreshBindingPat(&param.pattern, dead));
        }
        if let Some(rest) = &params.rest {
            self.push_decorators(&rest.decorators);
            self.work
                .push(BodyTask::FreshBindingPat(&rest.rest.argument, dead));
        }
    }

    /// Queue a nested function body and parameter defaults as fresh reachable roots.
    pub(super) fn queue_func(&mut self, func: &'a Function<'a>) {
        if let Some(body) = &func.body {
            self.queue_fresh_stmts(body.span, &body.statements);
        }
        self.queue_params(&func.params);
    }

    /// Queue a nested class's decorators, methods, computed keys, field initializers, and static blocks.
    pub(super) fn queue_class(&mut self, class: &'a Class<'a>) {
        self.push_decorators(&class.decorators);
        if let Some(super_class) = &class.super_class {
            self.push_expr(super_class);
        }
        for elem in &class.body.body {
            match elem {
                ClassElement::MethodDefinition(method) => {
                    self.push_decorators(&method.decorators);
                    if method.computed
                        && let Some(key_expr) = method.key.as_expression()
                    {
                        self.push_expr(key_expr);
                    }
                    self.queue_func(&method.value);
                }
                ClassElement::PropertyDefinition(prop) => {
                    self.push_decorators(&prop.decorators);
                    if prop.computed
                        && let Some(key_expr) = prop.key.as_expression()
                    {
                        self.push_expr(key_expr);
                    }
                    if let Some(val) = &prop.value {
                        self.record_fresh_root(val.span());
                        self.work.push(BodyTask::Expr(val, Flag::Lowered));
                    }
                }
                ClassElement::AccessorProperty(prop) => {
                    self.push_decorators(&prop.decorators);
                    if prop.computed
                        && let Some(key_expr) = prop.key.as_expression()
                    {
                        self.push_expr(key_expr);
                    }
                    if let Some(val) = &prop.value {
                        self.record_fresh_root(val.span());
                        self.work.push(BodyTask::Expr(val, Flag::Lowered));
                    }
                }
                ClassElement::StaticBlock(block) => {
                    self.queue_fresh_stmts(block.span, &block.body);
                }
                ClassElement::TSIndexSignature(_) => {}
            }
        }
    }

    /// Queue `for-in` / `for-of` left-hand binding pattern or assignment target expressions.
    pub(super) fn queue_for_left(&mut self, left: &'a ForStatementLeft<'a>) {
        if let ForStatementLeft::VariableDeclaration(var_decl) = left {
            self.push_var_decls(var_decl);
        } else if let Some(target) = left.as_assignment_target() {
            self.work.push(BodyTask::AssignTarget(target, self.in_dead));
        } else {
            // Exhausted `ForStatementLeft` variants.
        }
    }

    /// Queue `for (init; test; update)` expressions for nested-root scanning.
    pub(super) fn queue_for_headers(&mut self, for_stmt: &'a ForStatement<'a>) {
        if let Some(init) = &for_stmt.init {
            if let ForStatementInit::VariableDeclaration(var_decl) = init {
                self.push_var_decls(var_decl);
            } else if let Some(expr) = init.as_expression() {
                self.push_expr(expr);
            } else {
                // Other init forms contain no nested functions or classes.
            }
        }
        if let Some(test) = &for_stmt.test {
            self.push_expr(test);
        }
        if let Some(update) = &for_stmt.update {
            self.push_expr(update);
        }
    }

    /// Queue expressions/functions/classes inside an `ExportDefaultDeclarationKind`.
    pub(super) fn queue_export_default(&mut self, kind: &'a ExportDefaultDeclarationKind<'a>) {
        if let ExportDefaultDeclarationKind::FunctionDeclaration(func) = kind {
            self.queue_func(func);
        } else if let ExportDefaultDeclarationKind::ClassDeclaration(class) = kind {
            self.queue_class(class);
        } else if let Some(expr) = kind.as_expression() {
            self.push_expr(expr);
        } else {
            // Type-only default exports have no executable bodies.
        }
    }

    /// Queue executable member expressions of a `TSEnumDeclaration`.
    fn queue_ts_enum(&mut self, en: &'a TSEnumDeclaration<'a>) {
        let dead = self.in_dead;
        for member in &en.body.members {
            if let TSEnumMemberName::ComputedTemplateString(tpl) = &member.id {
                self.work.extend(
                    tpl.expressions
                        .iter()
                        .map(|expr| BodyTask::Expr(expr, dead)),
                );
            }
            if let Some(init) = &member.initializer {
                self.push_expr(init);
            }
        }
    }

    /// Queue nested roots from a declaration/export/module statement.
    pub(super) fn queue_stmt_decl(&mut self, stmt: &'a Statement<'a>) {
        if let Statement::VariableDeclaration(var_decl) = stmt {
            self.push_var_decls(var_decl);
        } else if let Statement::FunctionDeclaration(func) = stmt {
            self.queue_func(func);
        } else if let Statement::ClassDeclaration(class) = stmt {
            self.queue_class(class);
        } else if let Statement::ExportDefaultDeclaration(exp) = stmt {
            self.queue_export_default(&exp.declaration);
        } else if let Statement::ExportNamedDeclaration(exp) = stmt {
            if let Some(decl) = &exp.declaration {
                self.queue_declaration(decl);
            }
        } else if let Statement::TSEnumDeclaration(en) = stmt {
            self.queue_ts_enum(en);
        } else if let Statement::TSModuleDeclaration(module_decl) = stmt {
            self.work
                .push(BodyTask::TsModuleFresh(module_decl, self.in_dead));
        } else {
            // Unreachable for callers passing only declaration/export/module statements.
        }
    }

    /// Queue nested roots inside a `Declaration`.
    pub(super) fn queue_declaration(&mut self, decl: &'a Declaration<'a>) {
        match decl {
            Declaration::FunctionDeclaration(func) => self.queue_func(func),
            Declaration::ClassDeclaration(class) => self.queue_class(class),
            Declaration::VariableDeclaration(var_decl) => self.push_var_decls(var_decl),
            Declaration::TSEnumDeclaration(en) => self.queue_ts_enum(en),
            Declaration::TSModuleDeclaration(module_decl) => {
                self.work
                    .push(BodyTask::TsModuleFresh(module_decl, self.in_dead));
            }
            Declaration::TSTypeAliasDeclaration(_)
            | Declaration::TSInterfaceDeclaration(_)
            | Declaration::TSGlobalDeclaration(_)
            | Declaration::TSImportEqualsDeclaration(_) => {}
        }
    }

    /// Queue loop or switch child expressions/statements while scanning unreachable code.
    fn scan_loop_or_switch(&mut self, stmt: &'a Statement<'a>, items: &mut Vec<DeadItem<'a>>) {
        if let Statement::WhileStatement(whl) = stmt {
            self.push_expr(&whl.test);
            items.push(DeadItem::Stmt(&whl.body));
        } else if let Statement::DoWhileStatement(dowhl) = stmt {
            self.push_expr(&dowhl.test);
            items.push(DeadItem::Stmt(&dowhl.body));
        } else if let Statement::ForStatement(for_stmt) = stmt {
            self.queue_for_headers(for_stmt);
            items.push(DeadItem::Stmt(&for_stmt.body));
        } else if let Statement::ForInStatement(for_in) = stmt {
            self.queue_for_left(&for_in.left);
            self.push_expr(&for_in.right);
            items.push(DeadItem::Stmt(&for_in.body));
        } else if let Statement::ForOfStatement(for_of) = stmt {
            self.queue_for_left(&for_of.left);
            self.push_expr(&for_of.right);
            items.push(DeadItem::Stmt(&for_of.body));
        } else if let Statement::SwitchStatement(sw) = stmt {
            self.push_expr(&sw.discriminant);
            for case in &sw.cases {
                if let Some(test) = &case.test {
                    self.push_expr(test);
                }
            }
            items.extend(
                sw.cases
                    .iter()
                    .flat_map(|case| case.consequent.iter().map(DeadItem::Stmt)),
            );
        } else {
            // Unreachable for callers passing only loop or switch statements.
        }
    }

    /// Scan statements inside an unreachable subtree for nested reachable functions/classes.
    pub(super) fn scan_stmt_for_nested_roots(&mut self, root_stmt: &'a Statement<'a>) {
        let mut items = vec![DeadItem::Stmt(root_stmt)];
        while let Some(item) = items.pop() {
            let stmt = match item {
                DeadItem::Stmt(stmt) => stmt,
                DeadItem::TsModule(module_decl) => {
                    if let Some(body) = &module_decl.body {
                        match body {
                            TSModuleDeclarationBody::TSModuleBlock(block) => {
                                items.extend(block.body.iter().map(DeadItem::Stmt));
                            }
                            TSModuleDeclarationBody::TSModuleDeclaration(inner) => {
                                items.push(DeadItem::TsModule(inner));
                            }
                        }
                    }
                    continue;
                }
            };
            match stmt {
                Statement::FunctionDeclaration(func) => self.queue_func(func),
                Statement::ClassDeclaration(class) => self.queue_class(class),
                Statement::BlockStatement(block) => {
                    items.extend(block.body.iter().map(DeadItem::Stmt));
                }
                Statement::ExpressionStatement(expr) => self.push_expr(&expr.expression),
                Statement::ReturnStatement(ret) => {
                    if let Some(arg) = &ret.argument {
                        self.push_expr(arg);
                    }
                }
                Statement::ThrowStatement(throw_stmt) => self.push_expr(&throw_stmt.argument),
                Statement::IfStatement(if_stmt) => {
                    self.push_expr(&if_stmt.test);
                    items.push(DeadItem::Stmt(&if_stmt.consequent));
                    if let Some(alt) = &if_stmt.alternate {
                        items.push(DeadItem::Stmt(alt));
                    }
                }
                Statement::WhileStatement(_)
                | Statement::DoWhileStatement(_)
                | Statement::ForStatement(_)
                | Statement::ForInStatement(_)
                | Statement::ForOfStatement(_)
                | Statement::SwitchStatement(_) => self.scan_loop_or_switch(stmt, &mut items),
                Statement::TryStatement(try_stmt) => {
                    items.extend(try_stmt.block.body.iter().map(DeadItem::Stmt));
                    if let Some(handler) = &try_stmt.handler {
                        if let Some(param) = &handler.param {
                            self.work
                                .push(BodyTask::BindingPat(&param.pattern, self.in_dead));
                        }
                        items.extend(handler.body.body.iter().map(DeadItem::Stmt));
                    }
                    if let Some(fin) = &try_stmt.finalizer {
                        items.extend(fin.body.iter().map(DeadItem::Stmt));
                    }
                }
                Statement::LabeledStatement(labeled) => items.push(DeadItem::Stmt(&labeled.body)),
                Statement::WithStatement(with_stmt) => {
                    self.push_expr(&with_stmt.object);
                    items.push(DeadItem::Stmt(&with_stmt.body));
                }
                Statement::VariableDeclaration(var_decl) => self.push_var_decls(var_decl),
                Statement::ExportDefaultDeclaration(exp) => {
                    self.queue_export_default(&exp.declaration);
                }
                Statement::ExportNamedDeclaration(exp) => {
                    if let Some(decl) = &exp.declaration {
                        self.queue_declaration(decl);
                    }
                }
                Statement::TSEnumDeclaration(en) => self.queue_ts_enum(en),
                Statement::TSModuleDeclaration(module_decl) => {
                    items.push(DeadItem::TsModule(module_decl));
                }
                Statement::TSExportAssignment(exp) => self.push_expr(&exp.expression),
                Statement::BreakStatement(_)
                | Statement::ContinueStatement(_)
                | Statement::DebuggerStatement(_)
                | Statement::EmptyStatement(_)
                | Statement::TSTypeAliasDeclaration(_)
                | Statement::TSInterfaceDeclaration(_)
                | Statement::TSGlobalDeclaration(_)
                | Statement::TSImportEqualsDeclaration(_)
                | Statement::ImportDeclaration(_)
                | Statement::ExportAllDeclaration(_)
                | Statement::TSNamespaceExportDeclaration(_) => {}
            }
        }
    }

    /// Push call/new argument expressions (including spread arguments) onto `self.work`.
    fn push_args(&mut self, args: &'a [Argument<'a>]) {
        for arg in args {
            let expr = match arg {
                Argument::SpreadElement(spread) => &spread.argument,
                match_expression!(Argument) => arg.to_expression(),
            };
            self.push_expr(expr);
        }
    }

    /// Scan collection, member, chain, or template expressions for nested functions/classes.
    fn scan_compound_expr(&mut self, expr: &'a Expression<'a>) {
        if let Expression::ArrayExpression(arr) = expr {
            for elem in &arr.elements {
                match elem {
                    ArrayExpressionElement::SpreadElement(spread) => {
                        self.push_expr(&spread.argument);
                    }
                    ArrayExpressionElement::Elision(_) => {}
                    match_expression!(ArrayExpressionElement) => {
                        self.push_expr(elem.to_expression());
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
                            self.push_expr(key_expr);
                        }
                        self.push_expr(&item.value);
                    }
                    ObjectPropertyKind::SpreadProperty(spread) => {
                        self.push_expr(&spread.argument);
                    }
                }
            }
        } else if let Expression::ChainExpression(chain) = expr {
            match &chain.expression {
                ChainElement::CallExpression(call) => {
                    self.push_expr(&call.callee);
                    self.push_args(&call.arguments);
                }
                ChainElement::ComputedMemberExpression(mem) => {
                    self.push_expr(&mem.object);
                    self.push_expr(&mem.expression);
                }
                ChainElement::StaticMemberExpression(mem) => self.push_expr(&mem.object),
                ChainElement::PrivateFieldExpression(mem) => self.push_expr(&mem.object),
                ChainElement::TSNonNullExpression(non_null) => {
                    self.push_expr(&non_null.expression);
                }
            }
        } else if let Expression::ComputedMemberExpression(mem) = expr {
            self.push_expr(&mem.object);
            self.push_expr(&mem.expression);
        } else if let Expression::StaticMemberExpression(mem) = expr {
            self.push_expr(&mem.object);
        } else if let Expression::PrivateFieldExpression(mem) = expr {
            self.push_expr(&mem.object);
        } else if let Expression::TemplateLiteral(tpl) = expr {
            for item in &tpl.expressions {
                self.push_expr(item);
            }
        } else if let Expression::TaggedTemplateExpression(tagged) = expr {
            self.push_expr(&tagged.tag);
            for item in &tagged.quasi.expressions {
                self.push_expr(item);
            }
        } else {
            // Unreachable for callers passing only compound expression variants.
        }
    }

    /// Scan an expression iteratively for nested functions, arrow functions, classes, and JSX callbacks.
    pub(super) fn scan_expr(&mut self, expr: &'a Expression<'a>) {
        let dead = self.in_dead;
        match expr {
            Expression::FunctionExpression(func) => self.work.push(BodyTask::Func(func, dead)),
            Expression::ClassExpression(class) => self.work.push(BodyTask::Class(class, dead)),
            Expression::ArrowFunctionExpression(arrow) => {
                self.queue_fresh_stmts(arrow.body.span, &arrow.body.statements);
                self.queue_params(&arrow.params);
            }
            Expression::JSXElement(elem) => self.work.push(BodyTask::JsxElement(elem, dead)),
            Expression::JSXFragment(frag) => self.work.push(BodyTask::JsxFragment(frag, dead)),
            Expression::ParenthesizedExpression(paren) => self.push_expr(&paren.expression),
            Expression::UnaryExpression(unary) => self.push_expr(&unary.argument),
            Expression::AwaitExpression(await_expr) => self.push_expr(&await_expr.argument),
            Expression::YieldExpression(yield_expr) => {
                if let Some(arg) = &yield_expr.argument {
                    self.push_expr(arg);
                }
            }
            Expression::BinaryExpression(bin) => {
                self.push_expr(&bin.left);
                self.push_expr(&bin.right);
            }
            Expression::LogicalExpression(log) => {
                self.push_expr(&log.left);
                self.push_expr(&log.right);
            }
            Expression::ConditionalExpression(cond) => {
                self.push_expr(&cond.test);
                self.push_expr(&cond.consequent);
                self.push_expr(&cond.alternate);
            }
            Expression::AssignmentExpression(assign) => {
                self.work.push(BodyTask::AssignTarget(&assign.left, dead));
                self.push_expr(&assign.right);
            }
            Expression::SequenceExpression(seq) => {
                for item in &seq.expressions {
                    self.push_expr(item);
                }
            }
            Expression::CallExpression(call) => {
                self.push_expr(&call.callee);
                self.push_args(&call.arguments);
            }
            Expression::NewExpression(call) => {
                self.push_expr(&call.callee);
                self.push_args(&call.arguments);
            }
            Expression::ArrayExpression(_)
            | Expression::ObjectExpression(_)
            | Expression::ChainExpression(_)
            | Expression::ComputedMemberExpression(_)
            | Expression::StaticMemberExpression(_)
            | Expression::PrivateFieldExpression(_)
            | Expression::TemplateLiteral(_)
            | Expression::TaggedTemplateExpression(_) => self.scan_compound_expr(expr),
            Expression::TSAsExpression(cast) => self.push_expr(&cast.expression),
            Expression::TSSatisfiesExpression(cast) => self.push_expr(&cast.expression),
            Expression::TSTypeAssertion(cast) => self.push_expr(&cast.expression),
            Expression::TSNonNullExpression(non_null) => self.push_expr(&non_null.expression),
            Expression::TSInstantiationExpression(inst) => self.push_expr(&inst.expression),
            Expression::ImportExpression(imp) => {
                self.push_expr(&imp.source);
                if let Some(options) = &imp.options {
                    self.push_expr(options);
                }
            }
            Expression::UpdateExpression(upd) => self.scan_simple_target(&upd.argument),
            Expression::PrivateInExpression(priv_in) => self.push_expr(&priv_in.right),
            Expression::V8IntrinsicExpression(v8) => self.push_args(&v8.arguments),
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
}
