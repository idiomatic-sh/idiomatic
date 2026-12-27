//! Iterative nested-root scanner and O(log N) reachability index supporting `flow_reach`.

use super::flow_reach::{BodyTask, ReachAnalyzer};
use oxc_allocator::{Address, GetAddress as _};
use oxc_ast::AstKind;
use oxc_ast::ast::{
    Argument, ArrayExpressionElement, BindingPattern, ChainElement, Class, ClassElement,
    Declaration, ExportDefaultDeclarationKind, Expression, ForStatement, ForStatementInit,
    Function, JSXAttributeItem, JSXAttributeValue, JSXChild, JSXElement, JSXExpression,
    JSXFragment, ObjectPropertyKind, Statement, TSModuleDeclarationBody,
};
use oxc_ast::match_expression;
use oxc_span::{GetSpan as _, Span};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::Flag;

/// Dense index into `ReachabilityMap::regions` for O(log N) laminar-region lookup.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RegionIdx {
    /// No enclosing region (top-level reachable code).
    None,
    /// Index into `ReachabilityMap::regions`.
    At(u32),
}

/// One dead statement or nested fresh-root interval in the laminar reachability hierarchy.
#[derive(Clone, Copy)]
struct ReachRegion {
    /// Source byte span of the dead statement or fresh reachable root.
    span: Span,
    /// Reachability verdict for nodes strictly inside this region (`Lowered` = dead, `Raised` = live).
    reachable: Flag,
    /// Tightest enclosing outer region in `ReachabilityMap::regions`.
    parent: RegionIdx,
}

/// Disjoint half-open source offset boundary mapping `[start, next_start)` to its tightest active region.
#[derive(Clone, Copy)]
struct ReachSegment {
    /// Inclusive starting byte offset of this segment.
    start: u32,
    /// Tightest active region covering `[start, next_start)`.
    region: RegionIdx,
}

/// Compact per-file reachability index populated lazily on first `FlowReachable` query.
///
/// Files with no unreachable code keep all collections empty (zero heap allocations).
pub(in super::super) struct ReachabilityMap {
    /// Arena addresses of unreachable statements for O(1) statement checks.
    unreachable_addrs: FxHashSet<Address>,
    /// Sorted laminar dead/fresh-root intervals with parent links.
    regions: Vec<ReachRegion>,
    /// Disjoint sorted offset segments enabling O(log N) binary-search lookups.
    segments: Vec<ReachSegment>,
}

/// Push or overwrite the boundary segment at `start` in strictly increasing offset order.
#[inline]
fn push_segment(segments: &mut Vec<ReachSegment>, start: u32, region: RegionIdx) {
    if let Some(last) = segments.last_mut()
        && last.start == start
    {
        last.region = region;
        return;
    }
    segments.push(ReachSegment { start, region });
}

/// Pop all active regions ending at or before `offset` and emit reopening boundary segments.
fn close_ended_regions(
    regions: &[ReachRegion],
    stack: &mut Vec<u32>,
    segments: &mut Vec<ReachSegment>,
    offset: u32,
) {
    while let Some(&top) = stack.last() {
        let top_idx = usize::try_from(top).unwrap_or(usize::MAX);
        let Some(top_end) = regions.get(top_idx).map(|reg| reg.span.end) else {
            break;
        };
        if top_end > offset {
            break;
        }
        if stack.pop().is_none() {
            break;
        }
        let next_region = stack.last().copied().map_or(RegionIdx::None, RegionIdx::At);
        push_segment(segments, top_end, next_region);
    }
}

/// Queue all initializer expressions of one `VariableDeclaration` onto `analyzer.work`.
fn push_var_inits<'a>(
    analyzer: &mut ReachAnalyzer<'a>,
    var_decl: &'a oxc_ast::ast::VariableDeclaration<'a>,
) {
    for decl in &var_decl.declarations {
        if let Some(init) = &decl.init {
            analyzer.push_expr(init);
        }
    }
}

impl ReachabilityMap {
    /// Construct an empty reachability map with zero heap allocations.
    pub(super) fn empty() -> Self {
        Self {
            unreachable_addrs: FxHashSet::with_hasher(FxBuildHasher),
            regions: Vec::new(),
            segments: Vec::new(),
        }
    }

    /// Record an unreachable statement's address and byte span.
    pub(super) fn push_dead(&mut self, addr: Address, span: Span) {
        self.unreachable_addrs.extend([addr]);
        self.regions.push(ReachRegion {
            span,
            reachable: Flag::Lowered,
            parent: RegionIdx::None,
        });
    }

    /// Record a freshly reachable nested root span discovered inside unreachable code.
    pub(super) fn push_fresh_root(&mut self, span: Span) {
        self.regions.push(ReachRegion {
            span,
            reachable: Flag::Raised,
            parent: RegionIdx::None,
        });
    }

    /// Sort collected dead/fresh-root regions and build O(log N) lookup segments in one linear sweep.
    pub(super) fn finalize(&mut self) {
        if self.regions.is_empty() {
            return;
        }
        self.regions.sort_unstable_by(|left, right| {
            left.span
                .start
                .cmp(&right.span.start)
                .then_with(|| right.span.end.cmp(&left.span.end))
                .then_with(|| {
                    (left.reachable == Flag::Raised).cmp(&(right.reachable == Flag::Raised))
                })
        });
        self.regions
            .dedup_by(|right, left| left.span == right.span && left.reachable == right.reachable);
        let mut stack: Vec<u32> = Vec::new();
        self.segments.reserve(self.regions.len().saturating_mul(2));
        for idx in 0..self.regions.len() {
            let Some(cur_span) = self.regions.get(idx).map(|reg| reg.span) else {
                break;
            };
            close_ended_regions(
                &self.regions,
                &mut stack,
                &mut self.segments,
                cur_span.start,
            );
            if let Some(slot) = self.regions.get_mut(idx) {
                slot.parent = stack.last().copied().map_or(RegionIdx::None, RegionIdx::At);
            }
            if cur_span.start < cur_span.end
                && let Ok(raw) = u32::try_from(idx)
            {
                push_segment(&mut self.segments, cur_span.start, RegionIdx::At(raw));
                stack.push(raw);
            }
        }
        while let Some(top) = stack.pop() {
            let top_idx = usize::try_from(top).unwrap_or(usize::MAX);
            if let Some(top_end) = self.regions.get(top_idx).map(|reg| reg.span.end) {
                let next_region = stack.last().copied().map_or(RegionIdx::None, RegionIdx::At);
                push_segment(&mut self.segments, top_end, next_region);
            }
        }
    }

    /// Whether `kind` is reachable (`Flag::Raised`) or unreachable (`Flag::Lowered`) in O(log N) time.
    #[inline]
    pub(in super::super) fn is_reachable(&self, kind: AstKind<'_>) -> Flag {
        if self.segments.is_empty() && self.unreachable_addrs.is_empty() {
            return Flag::Raised;
        }
        if self.unreachable_addrs.contains(&kind.address()) {
            return Flag::Lowered;
        }
        if self.segments.is_empty() {
            return Flag::Raised;
        }
        let span = kind.span();
        let pos = self.segments.partition_point(|seg| seg.start <= span.start);
        let Some(seg) = pos.checked_sub(1).and_then(|idx| self.segments.get(idx)) else {
            return Flag::Raised;
        };
        let mut cursor = seg.region;
        while let RegionIdx::At(raw) = cursor {
            let Some(region) = self.regions.get(usize::try_from(raw).unwrap_or(usize::MAX)) else {
                break;
            };
            if region.span.start <= span.start && span.end <= region.span.end {
                return region.reachable;
            }
            cursor = region.parent;
        }
        Flag::Raised
    }
}

/// Queue any default initializer expressions inside a `BindingPattern`.
fn scan_binding_defaults<'a>(analyzer: &mut ReachAnalyzer<'a>, pat: &'a BindingPattern<'a>) {
    let mut stack = vec![pat];
    while let Some(cur) = stack.pop() {
        match cur {
            BindingPattern::BindingIdentifier(_) => {}
            BindingPattern::AssignmentPattern(assign) => {
                analyzer.record_fresh_root(assign.right.span());
                analyzer
                    .work
                    .push(BodyTask::Expr(&assign.right, Flag::Lowered));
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
        if let Some(init) = &param.initializer {
            analyzer.record_fresh_root(init.span());
            analyzer.work.push(BodyTask::Expr(init, Flag::Lowered));
        }
        scan_binding_defaults(analyzer, &param.pattern);
    }
}

/// Queue a nested class's methods, field initializers, and static blocks.
pub(super) fn queue_class<'a>(analyzer: &mut ReachAnalyzer<'a>, class: &'a Class<'a>) {
    if let Some(super_class) = &class.super_class {
        analyzer.push_expr(super_class);
    }
    for elem in &class.body.body {
        match elem {
            ClassElement::MethodDefinition(method) => queue_func(analyzer, &method.value),
            ClassElement::PropertyDefinition(prop) => {
                if let Some(val) = &prop.value {
                    analyzer.record_fresh_root(val.span());
                    analyzer.work.push(BodyTask::Expr(val, Flag::Lowered));
                }
            }
            ClassElement::AccessorProperty(prop) => {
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

/// Queue `for (init; test; update)` expressions for nested-root scanning.
pub(super) fn queue_for_headers<'a>(
    analyzer: &mut ReachAnalyzer<'a>,
    for_stmt: &'a ForStatement<'a>,
) {
    if let Some(init) = &for_stmt.init {
        if let ForStatementInit::VariableDeclaration(var_decl) = init {
            for decl in &var_decl.declarations {
                if let Some(expr) = &decl.init {
                    analyzer.push_expr(expr);
                }
            }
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

/// Queue nested roots from a declaration/export/module statement.
pub(super) fn queue_stmt_decl<'a>(analyzer: &mut ReachAnalyzer<'a>, stmt: &'a Statement<'a>) {
    if let Statement::VariableDeclaration(var_decl) = stmt {
        for decl in &var_decl.declarations {
            if let Some(init) = &decl.init {
                analyzer.push_expr(init);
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
                    analyzer.push_expr(init);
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
        analyzer.push_expr(&whl.test);
        stmts.push(&whl.body);
    } else if let Statement::DoWhileStatement(dowhl) = stmt {
        analyzer.push_expr(&dowhl.test);
        stmts.push(&dowhl.body);
    } else if let Statement::ForStatement(for_stmt) = stmt {
        queue_for_headers(analyzer, for_stmt);
        stmts.push(&for_stmt.body);
    } else if let Statement::ForInStatement(for_in) = stmt {
        analyzer.push_expr(&for_in.right);
        stmts.push(&for_in.body);
    } else if let Statement::ForOfStatement(for_of) = stmt {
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
            Statement::ThrowStatement(thr) => analyzer.push_expr(&thr.argument),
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
            Statement::VariableDeclaration(var_decl) => push_var_inits(analyzer, var_decl),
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
            analyzer.push_expr(expr);
        }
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
            if let ArrayExpressionElement::SpreadElement(spread) = elem {
                analyzer.push_expr(&spread.argument);
            } else if let Some(item) = elem.as_expression() {
                analyzer.push_expr(item);
            } else {
                // Array elision hole.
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
            for param in &arrow.params.items {
                if let Some(init) = &param.initializer {
                    analyzer.record_fresh_root(init.span());
                    analyzer.work.push(BodyTask::Expr(init, Flag::Lowered));
                }
                scan_binding_defaults(analyzer, &param.pattern);
            }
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
        Expression::AssignmentExpression(assign) => analyzer.push_expr(&assign.right),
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
        | Expression::V8IntrinsicExpression(_) => {}
    }
}
