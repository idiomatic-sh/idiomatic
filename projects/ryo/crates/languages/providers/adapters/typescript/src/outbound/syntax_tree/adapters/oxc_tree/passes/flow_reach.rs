//! Pure-AST structured statement reachability for `SyntaxProperty::FlowReachable`.
//!
//! Computes exact ECMAScript/TypeScript reachability iteratively over the live Oxc AST without
//! constructing `oxc_semantic::AstNodes` or a `ControlFlowGraph`.

use super::flow_reach_jumps::{JumpTracker, NO_NODE, TargetKind, TargetLabel};
use super::flow_reach_map::ReachabilityMap;
use super::flow_reach_scan::ReachScanner;
use oxc_allocator::GetAddress as _;
use oxc_ast::ast::{
    AssignmentTarget, BindingPattern, Class, Expression, Function, JSXAttributeItem,
    JSXAttributeValue, JSXChild, JSXElement, JSXExpression, JSXFragment, Program, Statement,
    SwitchCase, SwitchStatement, TSModuleDeclaration, TSModuleDeclarationBody, TryStatement,
};
use oxc_ast::match_expression;
use oxc_span::{GetSpan as _, Span};
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;

/// Bounded retained capacity for the control stack in `ReachAnalyzer`.
const CTRL_CAP: usize = 128_usize;

/// Optional statement slice for `try`/`catch`/`finally` continuations.
#[derive(Clone, Copy)]
pub(super) enum StmtSlice<'a> {
    /// No clause present.
    Absent,
    /// Present clause statement slice.
    Present(&'a [Statement<'a>]),
}

/// Continuation payload for `try` after its `try` block finishes.
#[derive(Clone, Copy)]
pub(super) struct TryBlockStep<'a> {
    /// Optional `catch` block body.
    catch_body: StmtSlice<'a>,
    /// Optional `finally` block body.
    fin_body: StmtSlice<'a>,
    /// Guard `TcNode` index for this `try ... finally`, or `NO_NODE` when no `finally` exists.
    tc_id: u32,
}

/// Continuation payload for `try` after its `catch` block finishes.
#[derive(Clone, Copy)]
pub(super) struct TryCatchStep<'a> {
    /// Reachability at the end of the `try` block.
    try_reach: Flag,
    /// Optional `finally` block body.
    fin_body: StmtSlice<'a>,
    /// Guard `TcNode` index for this `try ... finally`, or `NO_NODE` when no `finally` exists.
    tc_id: u32,
}

/// Continuation payload for `try` after its `finally` block finishes.
pub(super) struct TryFinallyStep {
    /// Combined reachability at the end of `try`/`catch`.
    after_try_catch: Flag,
    /// Guard `TcNode` index finalized when this `finally` finishes.
    tc_id: u32,
}

/// Explicit control-stack step for zero-recursion iterative reachability evaluation.
pub(super) enum EvalStep<'a> {
    /// Evaluate remaining statements in a block/case/program slice.
    Stmts(&'a [Statement<'a>]),
    /// Evaluate one reachable statement.
    Stmt(&'a Statement<'a>),
    /// After `if` consequent completes, evaluate `alternate` freshly and join.
    IfRunAlt(&'a Statement<'a>),
    /// Join `then_reach` with current `reachable` from `alternate`.
    IfJoin(Flag),
    /// Restore `reachable` to `Flag::Raised` after an `if` without `else`.
    ForceReachable,
    /// Pop a `while`/`for`/`for-in`/`for-of` loop target and compute exit reachability.
    LoopEnd(Flag),
    /// Pop a finite `do-while` loop target and compute exit reachability.
    DoWhileEndFinite,
    /// Pop an infinite (`do ... while (true)`) loop target and compute exit reachability.
    DoWhileEndInfinite,
    /// Evaluate remaining `switch` cases.
    SwitchCases(&'a [SwitchCase<'a>]),
    /// Pop a `switch` target and compute exit reachability.
    SwitchEnd,
    /// Unwrap one layer of a `LabeledStatement` chain carrying `labels_start`.
    LabeledBody(&'a Statement<'a>, usize),
    /// After `try` body finishes, run `catch` (if present) and then `finally` (if present).
    TryAfterBlock(TryBlockStep<'a>),
    /// After `catch` body finishes, join with `try_reach` and run `finally` if present.
    TryAfterCatch(TryCatchStep<'a>),
    /// After `finally` body finishes, apply `finally` override semantics.
    TryAfterFinally(TryFinallyStep),
    /// Pop a non-loop label target and join `frame.broke`.
    LabelEnd,
}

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

/// Mutable state threaded through iterative pure-AST statement reachability analysis.
pub(super) struct ReachAnalyzer<'a> {
    /// Recorded unreachable statement addresses and spans.
    pub(super) map: ReachabilityMap,
    /// Sparse O(D + K + J) jump target, label, and `try ... finally` guard tracker.
    jumps: JumpTracker<'a>,
    /// Explicit control stack for iterative statement reachability evaluation.
    ctrl: Vec<EvalStep<'a>>,
    /// Current reachability register for the active statement sequence.
    reachable: Flag,
    /// Worklist of nested functions, arrows, classes, and expressions to inspect.
    pub(super) work: Vec<BodyTask<'a>>,
    /// Whether we are currently walking inside an unreachable region.
    pub(super) in_dead: Flag,
}

impl<'a> ReachAnalyzer<'a> {
    /// Record an unreachable statement and scan its subtrees for nested reachable functions/classes.
    fn mark_dead_stmt(&mut self, stmt: &'a Statement<'a>) {
        self.map.push_dead(stmt.address(), stmt.span());
        let prev_dead = self.in_dead;
        self.in_dead = Flag::Raised;
        ReachScanner(self).scan_stmt_for_nested_roots(stmt);
        self.in_dead = prev_dead;
    }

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

    /// Schedule a loop statement on `self.ctrl` with labels starting at `labels_start`.
    fn schedule_loop(&mut self, stmt: &'a Statement<'a>, labels_start: usize) {
        if let Statement::WhileStatement(whl) = stmt {
            self.push_expr(&whl.test);
            let always_true = if matches!(
                whl.test.without_parentheses(),
                Expression::BooleanLiteral(lit) if lit.value
            ) {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            self.jumps.push_target(TargetKind::Loop, labels_start);
            self.ctrl.push(EvalStep::LoopEnd(always_true));
            self.ctrl.push(EvalStep::Stmt(&whl.body));
        } else if let Statement::DoWhileStatement(dowhl) = stmt {
            self.push_expr(&dowhl.test);
            let end_step = if matches!(
                dowhl.test.without_parentheses(),
                Expression::BooleanLiteral(lit) if lit.value
            ) {
                EvalStep::DoWhileEndInfinite
            } else {
                EvalStep::DoWhileEndFinite
            };
            self.jumps.push_target(TargetKind::Loop, labels_start);
            self.ctrl.push(end_step);
            self.ctrl.push(EvalStep::Stmt(&dowhl.body));
        } else if let Statement::ForStatement(for_stmt) = stmt {
            ReachScanner(self).queue_for_headers(for_stmt);
            let always_true = if for_stmt.test.as_ref().is_none_or(|test| {
                matches!(
                    test.without_parentheses(),
                    Expression::BooleanLiteral(lit) if lit.value
                )
            }) {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            self.jumps.push_target(TargetKind::Loop, labels_start);
            self.ctrl.push(EvalStep::LoopEnd(always_true));
            self.ctrl.push(EvalStep::Stmt(&for_stmt.body));
        } else if let Statement::ForInStatement(for_in) = stmt {
            ReachScanner(self).queue_for_left(&for_in.left);
            self.push_expr(&for_in.right);
            self.jumps.push_target(TargetKind::Loop, labels_start);
            self.ctrl.push(EvalStep::LoopEnd(Flag::Lowered));
            self.ctrl.push(EvalStep::Stmt(&for_in.body));
        } else if let Statement::ForOfStatement(for_of) = stmt {
            ReachScanner(self).queue_for_left(&for_of.left);
            self.push_expr(&for_of.right);
            self.jumps.push_target(TargetKind::Loop, labels_start);
            self.ctrl.push(EvalStep::LoopEnd(Flag::Lowered));
            self.ctrl.push(EvalStep::Stmt(&for_of.body));
        } else {
            // Unreachable for callers passing only loop statements.
        }
    }

    /// Schedule a `switch` statement with labels starting at `labels_start`.
    fn schedule_switch(&mut self, sw: &'a SwitchStatement<'a>, labels_start: usize) {
        self.push_expr(&sw.discriminant);
        self.jumps.push_target(TargetKind::Switch, labels_start);
        self.reachable = Flag::Lowered;
        self.ctrl.push(EvalStep::SwitchEnd);
        self.ctrl.push(EvalStep::SwitchCases(&sw.cases));
    }

    /// Schedule one `LabeledBody` step on `self.ctrl` without an inner `while` loop.
    fn step_labeled_body(&mut self, cur: &'a Statement<'a>, labels_start: usize) {
        if let Statement::LabeledStatement(labeled) = cur {
            self.jumps.push_label_name(labeled.label.name.as_str());
            self.ctrl
                .push(EvalStep::LabeledBody(&labeled.body, labels_start));
        } else if matches!(
            cur,
            Statement::WhileStatement(_)
                | Statement::DoWhileStatement(_)
                | Statement::ForStatement(_)
                | Statement::ForInStatement(_)
                | Statement::ForOfStatement(_)
        ) {
            self.schedule_loop(cur, labels_start);
        } else if let Statement::SwitchStatement(sw) = cur {
            self.schedule_switch(sw, labels_start);
        } else {
            self.jumps.push_target(TargetKind::Label, labels_start);
            self.ctrl.push(EvalStep::LabelEnd);
            self.ctrl.push(EvalStep::Stmt(cur));
        }
    }

    /// Schedule a `try`/`catch`/`finally` statement onto `self.ctrl`.
    fn schedule_try(&mut self, try_stmt: &'a TryStatement<'a>) -> Result<(), WalkError> {
        if let Some(handler) = &try_stmt.handler
            && let Some(param) = &handler.param
        {
            self.work
                .push(BodyTask::BindingPat(&param.pattern, self.in_dead));
        }
        let fin_body = try_stmt
            .finalizer
            .as_ref()
            .map_or(StmtSlice::Absent, |fin| StmtSlice::Present(&fin.body));
        let catch_body = try_stmt
            .handler
            .as_ref()
            .map_or(StmtSlice::Absent, |hdl| StmtSlice::Present(&hdl.body.body));
        let tc_id = if matches!(fin_body, StmtSlice::Present(_)) {
            self.jumps.open_try_guard()?
        } else {
            NO_NODE
        };
        self.ctrl.push(EvalStep::TryAfterBlock(TryBlockStep {
            catch_body,
            fin_body,
            tc_id,
        }));
        self.ctrl.push(EvalStep::Stmts(&try_stmt.block.body));
        Ok(())
    }

    /// Schedule one reachable statement on `self.ctrl` or update `self.reachable` directly.
    fn step_stmt(&mut self, stmt: &'a Statement<'a>) -> Result<(), WalkError> {
        match stmt {
            Statement::ReturnStatement(ret) => {
                if let Some(arg) = &ret.argument {
                    self.push_expr(arg);
                }
                self.reachable = Flag::Lowered;
            }
            Statement::ThrowStatement(throw_stmt) => {
                self.push_expr(&throw_stmt.argument);
                self.reachable = Flag::Lowered;
            }
            Statement::BreakStatement(brk) => {
                let target = brk
                    .label
                    .as_ref()
                    .map_or(TargetLabel::None, |id| TargetLabel::Named(id.name.as_str()));
                self.jumps.record_break(target)?;
                self.reachable = Flag::Lowered;
            }
            Statement::ContinueStatement(cont) => {
                let target = cont
                    .label
                    .as_ref()
                    .map_or(TargetLabel::None, |id| TargetLabel::Named(id.name.as_str()));
                self.jumps.record_continue(target)?;
                self.reachable = Flag::Lowered;
            }
            Statement::BlockStatement(block) => self.ctrl.push(EvalStep::Stmts(&block.body)),
            Statement::IfStatement(if_stmt) => {
                self.push_expr(&if_stmt.test);
                if let Some(alt) = &if_stmt.alternate {
                    self.ctrl.push(EvalStep::IfRunAlt(alt));
                } else {
                    self.ctrl.push(EvalStep::ForceReachable);
                }
                self.ctrl.push(EvalStep::Stmt(&if_stmt.consequent));
            }
            Statement::SwitchStatement(sw) => {
                let labels_start = self.jumps.label_mark();
                self.schedule_switch(sw, labels_start);
            }
            Statement::TryStatement(try_stmt) => self.schedule_try(try_stmt)?,
            Statement::LabeledStatement(labeled) => {
                let labels_start = self.jumps.label_mark();
                self.jumps.push_label_name(labeled.label.name.as_str());
                self.ctrl
                    .push(EvalStep::LabeledBody(&labeled.body, labels_start));
            }
            Statement::WhileStatement(_)
            | Statement::DoWhileStatement(_)
            | Statement::ForStatement(_)
            | Statement::ForInStatement(_)
            | Statement::ForOfStatement(_) => {
                let labels_start = self.jumps.label_mark();
                self.schedule_loop(stmt, labels_start);
            }
            Statement::WithStatement(with_stmt) => {
                self.push_expr(&with_stmt.object);
                self.ctrl.push(EvalStep::Stmt(&with_stmt.body));
            }
            Statement::ExpressionStatement(expr) => {
                self.push_expr(&expr.expression);
            }
            Statement::TSExportAssignment(exp) => {
                self.push_expr(&exp.expression);
            }
            Statement::VariableDeclaration(_)
            | Statement::FunctionDeclaration(_)
            | Statement::ClassDeclaration(_)
            | Statement::ExportDefaultDeclaration(_)
            | Statement::ExportNamedDeclaration(_)
            | Statement::TSEnumDeclaration(_)
            | Statement::TSModuleDeclaration(_) => ReachScanner(self).queue_stmt_decl(stmt),
            Statement::DebuggerStatement(_)
            | Statement::EmptyStatement(_)
            | Statement::TSTypeAliasDeclaration(_)
            | Statement::TSInterfaceDeclaration(_)
            | Statement::TSGlobalDeclaration(_)
            | Statement::TSImportEqualsDeclaration(_)
            | Statement::ImportDeclaration(_)
            | Statement::ExportAllDeclaration(_)
            | Statement::TSNamespaceExportDeclaration(_) => {}
        }
        Ok(())
    }

    /// Dispatch one popped `EvalStep` from `self.ctrl`.
    pub(super) fn execute_step(&mut self, step: EvalStep<'a>) -> Result<(), WalkError> {
        match step {
            EvalStep::Stmts(stmts) => {
                if let Some((first, rest)) = stmts.split_first() {
                    if !rest.is_empty() {
                        self.ctrl.push(EvalStep::Stmts(rest));
                    }
                    if self.reachable == Flag::Lowered {
                        self.mark_dead_stmt(first);
                    } else {
                        self.ctrl.push(EvalStep::Stmt(first));
                    }
                }
            }
            EvalStep::Stmt(stmt) => self.step_stmt(stmt)?,
            EvalStep::LabeledBody(cur, labels_start) => self.step_labeled_body(cur, labels_start),
            EvalStep::IfRunAlt(alt) => {
                let then_reach = self.reachable;
                self.reachable = Flag::Raised;
                self.ctrl.push(EvalStep::IfJoin(then_reach));
                self.ctrl.push(EvalStep::Stmt(alt));
            }
            EvalStep::IfJoin(then_reach) => {
                if then_reach == Flag::Raised {
                    self.reachable = Flag::Raised;
                }
            }
            EvalStep::ForceReachable => self.reachable = Flag::Raised,
            EvalStep::LoopEnd(always_true) => {
                let outcome = self.jumps.pop_target()?;
                self.reachable = if always_true == Flag::Raised {
                    outcome.broke
                } else {
                    Flag::Raised
                };
            }
            EvalStep::DoWhileEndInfinite => {
                let outcome = self.jumps.pop_target()?;
                self.reachable = outcome.broke;
            }
            EvalStep::DoWhileEndFinite => {
                let outcome = self.jumps.pop_target()?;
                if outcome.continued == Flag::Raised || outcome.broke == Flag::Raised {
                    self.reachable = Flag::Raised;
                }
            }
            EvalStep::SwitchCases(cases) => {
                if let Some((first, rest)) = cases.split_first() {
                    if let Some(test) = &first.test {
                        self.push_expr(test);
                    } else {
                        self.jumps.mark_switch_default()?;
                    }
                    if !rest.is_empty() {
                        self.ctrl.push(EvalStep::SwitchCases(rest));
                    }
                    self.reachable = Flag::Raised;
                    self.ctrl.push(EvalStep::Stmts(&first.consequent));
                }
            }
            EvalStep::SwitchEnd => {
                let outcome = self.jumps.pop_target()?;
                if outcome.has_default == Flag::Lowered || outcome.broke == Flag::Raised {
                    self.reachable = Flag::Raised;
                }
            }
            EvalStep::TryAfterBlock(try_step) => self.step_try_after_block(try_step)?,
            EvalStep::TryAfterCatch(catch_step) => self.step_try_after_catch(catch_step)?,
            EvalStep::TryAfterFinally(fin_step) => {
                if self.reachable == Flag::Raised {
                    self.jumps.finish_finally_normal(fin_step.tc_id)?;
                    self.reachable = fin_step.after_try_catch;
                } else {
                    self.jumps.finish_finally_abrupt(fin_step.tc_id)?;
                }
            }
            EvalStep::LabelEnd => {
                let outcome = self.jumps.pop_target()?;
                if outcome.broke == Flag::Raised {
                    self.reachable = Flag::Raised;
                }
            }
        }
        Ok(())
    }

    /// Enter a `finally` block using `self.reachable` as `after_try_catch` in O(1) time.
    fn enter_finally(
        &mut self,
        tc_id: u32,
        fin_stmts: &'a [Statement<'a>],
    ) -> Result<(), WalkError> {
        let after_try_catch = self.reachable;
        self.jumps.enter_finally_guard(tc_id)?;
        self.reachable = Flag::Raised;
        self.ctrl.push(EvalStep::TryAfterFinally(TryFinallyStep {
            after_try_catch,
            tc_id,
        }));
        self.ctrl.push(EvalStep::Stmts(fin_stmts));
        Ok(())
    }

    /// Continue a `TryStatement` after its `try` block completes.
    fn step_try_after_block(&mut self, step: TryBlockStep<'a>) -> Result<(), WalkError> {
        let try_reach = self.reachable;
        match step.catch_body {
            StmtSlice::Present(catch_stmts) => {
                self.reachable = Flag::Raised;
                self.ctrl.push(EvalStep::TryAfterCatch(TryCatchStep {
                    try_reach,
                    fin_body: step.fin_body,
                    tc_id: step.tc_id,
                }));
                self.ctrl.push(EvalStep::Stmts(catch_stmts));
            }
            StmtSlice::Absent => match step.fin_body {
                StmtSlice::Present(fin_stmts) => {
                    self.reachable = try_reach;
                    self.enter_finally(step.tc_id, fin_stmts)?;
                }
                StmtSlice::Absent => self.reachable = try_reach,
            },
        }
        Ok(())
    }

    /// Continue a `TryStatement` after its `catch` block completes.
    fn step_try_after_catch(&mut self, step: TryCatchStep<'a>) -> Result<(), WalkError> {
        let after_try_catch = if step.try_reach == Flag::Raised || self.reachable == Flag::Raised {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        match step.fin_body {
            StmtSlice::Present(fin_stmts) => {
                self.reachable = after_try_catch;
                self.enter_finally(step.tc_id, fin_stmts)?;
            }
            StmtSlice::Absent => self.reachable = after_try_catch,
        }
        Ok(())
    }

    /// Execute `self.ctrl` iteratively until the current body slice finishes.
    fn drain_ctrl(&mut self, root_stmts: &'a [Statement<'a>]) -> Result<(), WalkError> {
        self.jumps.reset();
        self.ctrl.clear();
        if self.ctrl.capacity() > CTRL_CAP {
            self.ctrl.shrink_to(CTRL_CAP);
        }
        self.reachable = Flag::Raised;
        self.ctrl.push(EvalStep::Stmts(root_stmts));
        while let Some(step) = self.ctrl.pop() {
            self.execute_step(step)?;
        }
        Ok(())
    }

    /// Queue any executable expression inside a `JSXExpression`.
    fn push_jsx_expression(&mut self, expr: &'a JSXExpression<'a>) {
        match expr {
            JSXExpression::EmptyExpression(_) => {}
            match_expression!(JSXExpression) => self.push_expr(expr.to_expression()),
        }
    }

    /// Queue nested JSX elements, fragments, and expression containers from `children`.
    fn scan_jsx_children(&mut self, children: &'a [JSXChild<'a>]) {
        let dead = self.in_dead;
        for child in children {
            match child {
                JSXChild::Element(elem) => self.work.push(BodyTask::JsxElement(elem, dead)),
                JSXChild::Fragment(frag) => self.work.push(BodyTask::JsxFragment(frag, dead)),
                JSXChild::ExpressionContainer(container) => {
                    self.push_jsx_expression(&container.expression);
                }
                JSXChild::Spread(spread) => self.push_expr(&spread.expression),
                JSXChild::Text(_) => {}
            }
        }
    }

    /// Scan a `JSXElement`'s attribute expressions and children iteratively.
    pub(super) fn scan_jsx_element(&mut self, elem: &'a JSXElement<'a>) {
        let dead = self.in_dead;
        for attr in &elem.opening_element.attributes {
            match attr {
                JSXAttributeItem::Attribute(item) => {
                    if let Some(val) = &item.value {
                        match val {
                            JSXAttributeValue::ExpressionContainer(container) => {
                                self.push_jsx_expression(&container.expression);
                            }
                            JSXAttributeValue::Element(child) => {
                                self.work.push(BodyTask::JsxElement(child, dead));
                            }
                            JSXAttributeValue::Fragment(child) => {
                                self.work.push(BodyTask::JsxFragment(child, dead));
                            }
                            JSXAttributeValue::StringLiteral(_) => {}
                        }
                    }
                }
                JSXAttributeItem::SpreadAttribute(spread) => self.push_expr(&spread.argument),
            }
        }
        self.scan_jsx_children(&elem.children);
    }

    /// Scan a `JSXFragment`'s children iteratively.
    pub(super) fn scan_jsx_fragment(&mut self, frag: &'a JSXFragment<'a>) {
        self.scan_jsx_children(&frag.children);
    }
}

/// Analyze statement reachability across `program` without building `oxc_semantic` or a CFG.
pub(in super::super) fn analyze(program: &Program<'_>) -> Result<ReachabilityMap, WalkError> {
    let mut analyzer = ReachAnalyzer {
        map: ReachabilityMap::empty(),
        jumps: JumpTracker::empty(),
        ctrl: Vec::new(),
        reachable: Flag::Raised,
        work: Vec::new(),
        in_dead: Flag::Lowered,
    };
    if !program.body.is_empty() {
        analyzer.work.push(BodyTask::Stmts(&program.body));
    }
    while let Some(task) = analyzer.work.pop() {
        match task {
            BodyTask::Stmts(stmts) => {
                analyzer.in_dead = Flag::Lowered;
                analyzer.drain_ctrl(stmts)?;
            }
            BodyTask::Expr(expr, dead) => {
                analyzer.in_dead = dead;
                ReachScanner(&mut analyzer).scan_expr(expr);
            }
            BodyTask::BindingPat(pat, dead) => {
                analyzer.in_dead = dead;
                ReachScanner(&mut analyzer).scan_binding_pat(pat);
            }
            BodyTask::FreshBindingPat(pat, dead) => {
                analyzer.in_dead = dead;
                ReachScanner(&mut analyzer).scan_fresh_binding_pat(pat);
            }
            BodyTask::AssignTarget(target, dead) => {
                analyzer.in_dead = dead;
                ReachScanner(&mut analyzer).scan_assign_target(target);
            }
            BodyTask::Class(class, dead) => {
                analyzer.in_dead = dead;
                ReachScanner(&mut analyzer).queue_class(class);
            }
            BodyTask::Func(func, dead) => {
                analyzer.in_dead = dead;
                ReachScanner(&mut analyzer).queue_func(func);
            }
            BodyTask::JsxElement(elem, dead) => {
                analyzer.in_dead = dead;
                analyzer.scan_jsx_element(elem);
            }
            BodyTask::JsxFragment(frag, dead) => {
                analyzer.in_dead = dead;
                analyzer.scan_jsx_fragment(frag);
            }
            BodyTask::TsModuleFresh(decl, dead) => {
                analyzer.in_dead = dead;
                if let Some(body) = &decl.body {
                    match body {
                        TSModuleDeclarationBody::TSModuleBlock(block) => {
                            analyzer.queue_fresh_stmts(block.span, &block.body);
                        }
                        TSModuleDeclarationBody::TSModuleDeclaration(inner) => {
                            analyzer.work.push(BodyTask::TsModuleFresh(inner, dead));
                        }
                    }
                }
            }
        }
    }
    analyzer.map.finalize();
    Ok(analyzer.map)
}
