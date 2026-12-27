//! Pure-AST structured statement reachability for `SyntaxProperty::FlowReachable`.
//!
//! Computes exact ECMAScript/TypeScript reachability iteratively over the live Oxc AST without
//! constructing `oxc_semantic::AstNodes` or a `ControlFlowGraph`.

use super::flow_reach_scan;
use oxc_allocator::{Address, GetAddress as _};
use oxc_ast::AstKind;
use oxc_ast::ast::{Class, Expression, Function, Program, Statement, SwitchCase};
use oxc_span::{GetSpan as _, Span};
use rustc_hash::FxHashSet;
use ryo_language::Flag;

/// Compact per-file reachability index populated lazily on first `FlowReachable` query.
///
/// Files with no unreachable code keep all collections empty (zero heap allocations).
pub(in super::super) struct ReachabilityMap {
    /// Arena addresses of unreachable statements for O(1) statement checks.
    pub(super) unreachable_addrs: FxHashSet<Address>,
    /// Byte spans of unreachable statements (used for sub-expression queries inside dead code).
    pub(super) unreachable_spans: Vec<Span>,
    /// Byte spans of nested reachable roots (functions, arrows, static blocks) inside dead code.
    pub(super) fresh_roots: Vec<Span>,
}

/// Tightest enclosing unreachable statement span found during a lookup.
#[derive(Clone, Copy)]
enum EnclosingDead {
    /// No unreachable statement encloses the queried span.
    None,
    /// Tightest enclosing unreachable statement span.
    At(Span),
}

impl ReachabilityMap {
    /// Whether `kind` is reachable (`Flag::Raised`) or unreachable (`Flag::Lowered`).
    #[inline]
    pub(in super::super) fn is_reachable(&self, kind: AstKind<'_>) -> Flag {
        if self.unreachable_spans.is_empty() {
            return Flag::Raised;
        }
        if self.unreachable_addrs.contains(&kind.address()) {
            return Flag::Lowered;
        }
        let span = kind.span();
        let mut enclosing_dead = EnclosingDead::None;
        for &dead in &self.unreachable_spans {
            if dead.start <= span.start && span.end <= dead.end {
                let tighter = match enclosing_dead {
                    EnclosingDead::None => true,
                    EnclosingDead::At(prev) => prev.start <= dead.start && dead.end <= prev.end,
                };
                if tighter {
                    enclosing_dead = EnclosingDead::At(dead);
                }
            }
        }
        let EnclosingDead::At(dead) = enclosing_dead else {
            return Flag::Raised;
        };
        if self.fresh_roots.iter().any(|&root| {
            dead.start <= root.start
                && root.end <= dead.end
                && root.start <= span.start
                && span.end <= root.end
        }) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Kind of structured jump target on the active break/continue stack.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TargetKind {
    /// Loop statement (`while`, `do-while`, `for`, `for-in`, `for-of`).
    Loop,
    /// `switch` statement (accepts unlabeled `break`, not `continue`).
    Switch,
    /// Labeled non-loop/non-switch statement (accepts only matching labeled `break`).
    Label,
}

/// Optional label name attached to an enclosing jump target.
#[derive(Clone, Copy)]
enum TargetLabel<'a> {
    /// Target has no label.
    None,
    /// Target is labeled with `name`.
    Named(&'a str),
}

/// Active enclosing jump target frame for structured `break`/`continue` tracking.
#[derive(Clone, Copy)]
struct TargetFrame<'a> {
    /// Optional statement label.
    label: TargetLabel<'a>,
    /// Target construct category.
    kind: TargetKind,
    /// Whether a reachable `break` exited this target.
    broke: Flag,
    /// Whether a reachable `continue` re-entered this loop's test/update.
    continued: Flag,
}

/// Optional statement slice for `try`/`catch`/`finally` continuations.
#[derive(Clone, Copy)]
enum StmtSlice<'a> {
    /// No clause present.
    Absent,
    /// Present clause statement slice.
    Present(&'a [Statement<'a>]),
}

/// Saved break/continue flags for one enclosing jump target prior to a `try` with `finally`.
#[derive(Clone, Copy)]
struct TargetSnapshot {
    /// Saved `broke` flag.
    broke: Flag,
    /// Saved `continued` flag.
    continued: Flag,
}

/// Continuation payload for `try` after its `try` block finishes.
struct TryBlockStep<'a> {
    /// Optional `catch` block body.
    catch_body: StmtSlice<'a>,
    /// Optional `finally` block body.
    fin_body: StmtSlice<'a>,
    /// Saved outer jump-target states prior to the `try` statement.
    saved: Vec<TargetSnapshot>,
}

/// Continuation payload for `try` after its `catch` block finishes.
struct TryCatchStep<'a> {
    /// Reachability at the end of the `try` block.
    try_reach: Flag,
    /// Optional `finally` block body.
    fin_body: StmtSlice<'a>,
    /// Saved outer jump-target states prior to the `try` statement.
    saved: Vec<TargetSnapshot>,
}

/// Continuation payload for `try` after its `finally` block finishes.
struct TryFinallyStep {
    /// Combined reachability at the end of `try`/`catch`.
    after_try_catch: Flag,
    /// Saved outer jump-target states prior to the `try` statement.
    saved: Vec<TargetSnapshot>,
}

/// Explicit control-stack step for zero-recursion iterative reachability evaluation.
enum EvalStep<'a> {
    /// Evaluate remaining statements in a block/case/program slice.
    Stmts(&'a [Statement<'a>]),
    /// Evaluate one reachable statement with optional attached label.
    Stmt(&'a Statement<'a>, TargetLabel<'a>),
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
    SwitchEnd(Flag),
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
    /// Expression scanned iteratively for nested functions, arrows, and classes.
    Expr(&'a Expression<'a>),
    /// Class body scanned for methods, field initializers, and static blocks.
    Class(&'a Class<'a>),
    /// Function body starting freshly reachable.
    Func(&'a Function<'a>),
}

/// Mutable state threaded through iterative pure-AST statement reachability analysis.
pub(super) struct ReachAnalyzer<'a> {
    /// Recorded unreachable statement addresses and spans.
    pub(super) map: ReachabilityMap,
    /// Active jump targets inside the current function/program body.
    targets: Vec<TargetFrame<'a>>,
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
        self.map.unreachable_addrs.extend([stmt.address()]);
        self.map.unreachable_spans.push(stmt.span());
        let prev_dead = self.in_dead;
        self.in_dead = Flag::Raised;
        flow_reach_scan::scan_stmt_for_nested_roots(self, stmt);
        self.in_dead = prev_dead;
    }

    /// Record a freshly reachable nested root span when discovered inside dead code.
    pub(super) fn queue_fresh_stmts(&mut self, span: Span, stmts: &'a [Statement<'a>]) {
        if self.in_dead == Flag::Raised {
            self.map.fresh_roots.push(span);
        }
        if !stmts.is_empty() {
            self.work.push(BodyTask::Stmts(stmts));
        }
    }

    /// Record a reachable `break` statement against its matching target frame.
    fn record_break(&mut self, label: TargetLabel<'a>) {
        for frame in self.targets.iter_mut().rev() {
            let matched = match label {
                TargetLabel::None => matches!(frame.kind, TargetKind::Loop | TargetKind::Switch),
                TargetLabel::Named(wanted) => {
                    matches!(frame.label, TargetLabel::Named(name) if name == wanted)
                }
            };
            if matched {
                frame.broke = Flag::Raised;
                return;
            }
        }
    }

    /// Record a reachable `continue` statement against its matching enclosing loop frame.
    fn record_continue(&mut self, label: TargetLabel<'a>) {
        for frame in self.targets.iter_mut().rev() {
            let matched = match label {
                TargetLabel::None => frame.kind == TargetKind::Loop,
                TargetLabel::Named(wanted) => {
                    frame.kind == TargetKind::Loop
                        && matches!(frame.label, TargetLabel::Named(name) if name == wanted)
                }
            };
            if matched {
                frame.continued = Flag::Raised;
                return;
            }
        }
    }

    /// Schedule a loop statement on `self.ctrl` with its matching target frame.
    fn schedule_loop(&mut self, stmt: &'a Statement<'a>, label: TargetLabel<'a>) {
        if let Statement::WhileStatement(whl) = stmt {
            self.work.push(BodyTask::Expr(&whl.test));
            let always_true = if matches!(
                whl.test.without_parentheses(),
                Expression::BooleanLiteral(lit) if lit.value
            ) {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            self.targets.push(TargetFrame {
                label,
                kind: TargetKind::Loop,
                broke: Flag::Lowered,
                continued: Flag::Lowered,
            });
            self.ctrl.push(EvalStep::LoopEnd(always_true));
            self.ctrl.push(EvalStep::Stmt(&whl.body, TargetLabel::None));
        } else if let Statement::DoWhileStatement(dowhl) = stmt {
            self.work.push(BodyTask::Expr(&dowhl.test));
            let end_step = if matches!(
                dowhl.test.without_parentheses(),
                Expression::BooleanLiteral(lit) if lit.value
            ) {
                EvalStep::DoWhileEndInfinite
            } else {
                EvalStep::DoWhileEndFinite
            };
            self.targets.push(TargetFrame {
                label,
                kind: TargetKind::Loop,
                broke: Flag::Lowered,
                continued: Flag::Lowered,
            });
            self.ctrl.push(end_step);
            self.ctrl
                .push(EvalStep::Stmt(&dowhl.body, TargetLabel::None));
        } else if let Statement::ForStatement(for_stmt) = stmt {
            flow_reach_scan::queue_for_headers(self, for_stmt);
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
            self.targets.push(TargetFrame {
                label,
                kind: TargetKind::Loop,
                broke: Flag::Lowered,
                continued: Flag::Lowered,
            });
            self.ctrl.push(EvalStep::LoopEnd(always_true));
            self.ctrl
                .push(EvalStep::Stmt(&for_stmt.body, TargetLabel::None));
        } else if let Statement::ForInStatement(for_in) = stmt {
            self.work.push(BodyTask::Expr(&for_in.right));
            self.targets.push(TargetFrame {
                label,
                kind: TargetKind::Loop,
                broke: Flag::Lowered,
                continued: Flag::Lowered,
            });
            self.ctrl.push(EvalStep::LoopEnd(Flag::Lowered));
            self.ctrl
                .push(EvalStep::Stmt(&for_in.body, TargetLabel::None));
        } else if let Statement::ForOfStatement(for_of) = stmt {
            self.work.push(BodyTask::Expr(&for_of.right));
            self.targets.push(TargetFrame {
                label,
                kind: TargetKind::Loop,
                broke: Flag::Lowered,
                continued: Flag::Lowered,
            });
            self.ctrl.push(EvalStep::LoopEnd(Flag::Lowered));
            self.ctrl
                .push(EvalStep::Stmt(&for_of.body, TargetLabel::None));
        } else {
            // Unreachable for callers passing only loop statements.
        }
    }

    /// Schedule a `switch`, `try`, or `labeled` statement onto `self.ctrl`.
    fn schedule_structured_stmt(&mut self, stmt: &'a Statement<'a>, label: TargetLabel<'a>) {
        if let Statement::SwitchStatement(sw) = stmt {
            self.work.push(BodyTask::Expr(&sw.discriminant));
            let has_default = if sw.cases.iter().any(|case| case.test.is_none()) {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            self.targets.push(TargetFrame {
                label,
                kind: TargetKind::Switch,
                broke: Flag::Lowered,
                continued: Flag::Lowered,
            });
            self.reachable = Flag::Lowered;
            self.ctrl.push(EvalStep::SwitchEnd(has_default));
            self.ctrl.push(EvalStep::SwitchCases(&sw.cases));
        } else if let Statement::TryStatement(try_stmt) = stmt {
            let fin_body = try_stmt
                .finalizer
                .as_ref()
                .map_or(StmtSlice::Absent, |fin| StmtSlice::Present(&fin.body));
            let catch_body = try_stmt
                .handler
                .as_ref()
                .map_or(StmtSlice::Absent, |hdl| StmtSlice::Present(&hdl.body.body));
            let saved = if matches!(fin_body, StmtSlice::Present(_)) {
                self.targets
                    .iter()
                    .map(|frame| TargetSnapshot {
                        broke: frame.broke,
                        continued: frame.continued,
                    })
                    .collect()
            } else {
                Vec::new()
            };
            self.ctrl.push(EvalStep::TryAfterBlock(TryBlockStep {
                catch_body,
                fin_body,
                saved,
            }));
            self.ctrl.push(EvalStep::Stmts(&try_stmt.block.body));
        } else if let Statement::LabeledStatement(labeled) = stmt {
            let name = TargetLabel::Named(labeled.label.name.as_str());
            if matches!(
                labeled.body,
                Statement::WhileStatement(_)
                    | Statement::DoWhileStatement(_)
                    | Statement::ForStatement(_)
                    | Statement::ForInStatement(_)
                    | Statement::ForOfStatement(_)
                    | Statement::SwitchStatement(_)
            ) {
                self.ctrl.push(EvalStep::Stmt(&labeled.body, name));
            } else {
                self.targets.push(TargetFrame {
                    label: name,
                    kind: TargetKind::Label,
                    broke: Flag::Lowered,
                    continued: Flag::Lowered,
                });
                self.ctrl.push(EvalStep::LabelEnd);
                self.ctrl
                    .push(EvalStep::Stmt(&labeled.body, TargetLabel::None));
            }
        } else {
            // Unreachable for callers passing only switch/try/labeled statements.
        }
    }

    /// Schedule one reachable statement on `self.ctrl` or update `self.reachable` directly.
    fn step_stmt(&mut self, stmt: &'a Statement<'a>, label: TargetLabel<'a>) {
        match stmt {
            Statement::ReturnStatement(ret) => {
                if let Some(arg) = &ret.argument {
                    self.work.push(BodyTask::Expr(arg));
                }
                self.reachable = Flag::Lowered;
            }
            Statement::ThrowStatement(thr) => {
                self.work.push(BodyTask::Expr(&thr.argument));
                self.reachable = Flag::Lowered;
            }
            Statement::BreakStatement(brk) => {
                let target = brk
                    .label
                    .as_ref()
                    .map_or(TargetLabel::None, |id| TargetLabel::Named(id.name.as_str()));
                self.record_break(target);
                self.reachable = Flag::Lowered;
            }
            Statement::ContinueStatement(cont) => {
                let target = cont
                    .label
                    .as_ref()
                    .map_or(TargetLabel::None, |id| TargetLabel::Named(id.name.as_str()));
                self.record_continue(target);
                self.reachable = Flag::Lowered;
            }
            Statement::BlockStatement(block) => self.ctrl.push(EvalStep::Stmts(&block.body)),
            Statement::IfStatement(if_stmt) => {
                self.work.push(BodyTask::Expr(&if_stmt.test));
                if let Some(alt) = &if_stmt.alternate {
                    self.ctrl.push(EvalStep::IfRunAlt(alt));
                } else {
                    self.ctrl.push(EvalStep::ForceReachable);
                }
                self.ctrl
                    .push(EvalStep::Stmt(&if_stmt.consequent, TargetLabel::None));
            }
            Statement::SwitchStatement(_)
            | Statement::TryStatement(_)
            | Statement::LabeledStatement(_) => self.schedule_structured_stmt(stmt, label),
            Statement::WhileStatement(_)
            | Statement::DoWhileStatement(_)
            | Statement::ForStatement(_)
            | Statement::ForInStatement(_)
            | Statement::ForOfStatement(_) => self.schedule_loop(stmt, label),
            Statement::WithStatement(with_stmt) => {
                self.work.push(BodyTask::Expr(&with_stmt.object));
                self.ctrl
                    .push(EvalStep::Stmt(&with_stmt.body, TargetLabel::None));
            }
            Statement::ExpressionStatement(expr) => {
                self.work.push(BodyTask::Expr(&expr.expression));
            }
            Statement::VariableDeclaration(_)
            | Statement::FunctionDeclaration(_)
            | Statement::ClassDeclaration(_)
            | Statement::ExportDefaultDeclaration(_)
            | Statement::ExportNamedDeclaration(_)
            | Statement::TSModuleDeclaration(_) => flow_reach_scan::queue_stmt_decl(self, stmt),
            Statement::DebuggerStatement(_)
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

    /// Dispatch one popped `EvalStep` from `self.ctrl`.
    fn execute_step(&mut self, step: EvalStep<'a>) {
        match step {
            EvalStep::Stmts(stmts) => {
                if let Some((first, rest)) = stmts.split_first() {
                    if !rest.is_empty() {
                        self.ctrl.push(EvalStep::Stmts(rest));
                    }
                    if self.reachable == Flag::Lowered {
                        self.mark_dead_stmt(first);
                    } else {
                        self.ctrl.push(EvalStep::Stmt(first, TargetLabel::None));
                    }
                }
            }
            EvalStep::Stmt(stmt, label) => self.step_stmt(stmt, label),
            EvalStep::IfRunAlt(alt) => {
                let then_reach = self.reachable;
                self.reachable = Flag::Raised;
                self.ctrl.push(EvalStep::IfJoin(then_reach));
                self.ctrl.push(EvalStep::Stmt(alt, TargetLabel::None));
            }
            EvalStep::IfJoin(then_reach) => {
                if then_reach == Flag::Raised {
                    self.reachable = Flag::Raised;
                }
            }
            EvalStep::ForceReachable => self.reachable = Flag::Raised,
            EvalStep::LoopEnd(always_true) => {
                let broke = self
                    .targets
                    .pop()
                    .map_or(Flag::Lowered, |frame| frame.broke);
                self.reachable = if always_true == Flag::Raised {
                    broke
                } else {
                    Flag::Raised
                };
            }
            EvalStep::DoWhileEndInfinite => {
                self.reachable = self
                    .targets
                    .pop()
                    .map_or(Flag::Lowered, |frame| frame.broke);
            }
            EvalStep::DoWhileEndFinite => {
                let (broke, continued) = self
                    .targets
                    .pop()
                    .map_or((Flag::Lowered, Flag::Lowered), |frame| {
                        (frame.broke, frame.continued)
                    });
                if continued == Flag::Raised || broke == Flag::Raised {
                    self.reachable = Flag::Raised;
                }
            }
            EvalStep::SwitchCases(cases) => {
                if let Some((first, rest)) = cases.split_first() {
                    if let Some(test) = &first.test {
                        self.work.push(BodyTask::Expr(test));
                    }
                    if !rest.is_empty() {
                        self.ctrl.push(EvalStep::SwitchCases(rest));
                    }
                    self.reachable = Flag::Raised;
                    self.ctrl.push(EvalStep::Stmts(&first.consequent));
                }
            }
            EvalStep::SwitchEnd(has_default) => {
                let broke = self
                    .targets
                    .pop()
                    .map_or(Flag::Lowered, |frame| frame.broke);
                if has_default == Flag::Lowered || broke == Flag::Raised {
                    self.reachable = Flag::Raised;
                }
            }
            EvalStep::TryAfterBlock(try_step) => self.step_try_after_block(try_step),
            EvalStep::TryAfterCatch(catch_step) => self.step_try_after_catch(catch_step),
            EvalStep::TryAfterFinally(fin_step) => {
                if self.reachable == Flag::Lowered {
                    self.restore_target_states(&fin_step.saved);
                    self.reachable = Flag::Lowered;
                } else {
                    self.reachable = fin_step.after_try_catch;
                }
            }
            EvalStep::LabelEnd => {
                let broke = self
                    .targets
                    .pop()
                    .map_or(Flag::Lowered, |frame| frame.broke);
                if broke == Flag::Raised {
                    self.reachable = Flag::Raised;
                }
            }
        }
    }

    /// Continue a `TryStatement` after its `try` block completes.
    fn step_try_after_block(&mut self, step: TryBlockStep<'a>) {
        let try_reach = self.reachable;
        match step.catch_body {
            StmtSlice::Present(catch_stmts) => {
                self.reachable = Flag::Raised;
                self.ctrl.push(EvalStep::TryAfterCatch(TryCatchStep {
                    try_reach,
                    fin_body: step.fin_body,
                    saved: step.saved,
                }));
                self.ctrl.push(EvalStep::Stmts(catch_stmts));
            }
            StmtSlice::Absent => match step.fin_body {
                StmtSlice::Present(fin_stmts) => {
                    self.reachable = Flag::Raised;
                    self.ctrl.push(EvalStep::TryAfterFinally(TryFinallyStep {
                        after_try_catch: try_reach,
                        saved: step.saved,
                    }));
                    self.ctrl.push(EvalStep::Stmts(fin_stmts));
                }
                StmtSlice::Absent => self.reachable = try_reach,
            },
        }
    }

    /// Continue a `TryStatement` after its `catch` block completes.
    fn step_try_after_catch(&mut self, step: TryCatchStep<'a>) {
        let after_try_catch = if step.try_reach == Flag::Raised || self.reachable == Flag::Raised {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        match step.fin_body {
            StmtSlice::Present(fin_stmts) => {
                self.reachable = Flag::Raised;
                self.ctrl.push(EvalStep::TryAfterFinally(TryFinallyStep {
                    after_try_catch,
                    saved: step.saved,
                }));
                self.ctrl.push(EvalStep::Stmts(fin_stmts));
            }
            StmtSlice::Absent => self.reachable = after_try_catch,
        }
    }

    /// Execute `self.ctrl` iteratively until the current body slice finishes.
    fn drain_ctrl(&mut self, root_stmts: &'a [Statement<'a>]) {
        self.targets.clear();
        if self.targets.capacity() > 64 {
            self.targets.shrink_to(64);
        }
        self.ctrl.clear();
        if self.ctrl.capacity() > 128 {
            self.ctrl.shrink_to(128);
        }
        self.reachable = Flag::Raised;
        self.ctrl.push(EvalStep::Stmts(root_stmts));
        while let Some(step) = self.ctrl.pop() {
            self.execute_step(step);
        }
    }

    /// Restore enclosing target break/continue states when a `finally` block abruptly terminates.
    fn restore_target_states(&mut self, saved: &[TargetSnapshot]) {
        for (frame, snapshot) in self.targets.iter_mut().zip(saved) {
            frame.broke = snapshot.broke;
            frame.continued = snapshot.continued;
        }
    }
}

/// Analyze statement reachability across `program` without building `oxc_semantic` or a CFG.
pub(in super::super) fn analyze(program: &Program<'_>) -> ReachabilityMap {
    let mut analyzer = ReachAnalyzer {
        map: ReachabilityMap {
            unreachable_addrs: FxHashSet::default(),
            unreachable_spans: Vec::new(),
            fresh_roots: Vec::new(),
        },
        targets: Vec::new(),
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
            BodyTask::Stmts(stmts) => analyzer.drain_ctrl(stmts),
            BodyTask::Expr(expr) => flow_reach_scan::scan_expr(&mut analyzer, expr),
            BodyTask::Class(class) => flow_reach_scan::queue_class(&mut analyzer, class),
            BodyTask::Func(func) => flow_reach_scan::queue_func(&mut analyzer, func),
        }
    }
    analyzer.map
}
