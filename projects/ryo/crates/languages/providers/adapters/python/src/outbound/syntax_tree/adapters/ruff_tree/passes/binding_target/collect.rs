//! Lazy AST collection of assignment and walrus `BindingInit` records for `SyntaxProperty::BindingTarget`.

use super::super::super::constants::SEMANTIC_AUX_SOFT_CAP;
use super::super::super::types::{AnnotationIdx, AnnotationOrigin, ScopedSpan, StringAnnotations};
use super::super::semantic::{NO_BINDING_IDX, PySemantic};
use super::super::semantic_types::{self, BindingIdx};
use super::{BindingInit, BindingInitTable, DirectName, InitChain, InitId, QualChain};
use compact_str::CompactString;
use ruff_python_ast::{
    ExceptHandler, Expr, Mod, NodeKind as RuffNodeKind, Stmt, StmtAssign, StmtClassDef,
    StmtFunctionDef,
};
use ruff_text_size::Ranged as _;

/// Unified traversal work item covering both main-file statements and expressions across all AST origins.
enum CollectWork<'a> {
    /// Statement node inside the main module AST.
    Stmt(&'a Stmt),
    /// Expression node inside `AnnotationOrigin::Main` or a parsed stringized annotation sub-AST.
    Expr(AnnotationOrigin, &'a Expr),
}

/// Whether a shared RHS slot has been allocated for a multi-target assignment (`a = b = rhs`).
#[derive(Clone, Copy)]
enum SlotChoice {
    /// No valid `Name` target has been seen yet.
    Unallocated,
    /// Shared RHS expression already recorded at this index in `rhs_list`.
    Allocated(usize),
}

/// Whether an attribute chain belongs to an alias RHS or a call callee.
#[derive(Clone, Copy)]
enum InitKind {
    /// Direct alias (`x = a.b.c`).
    Alias,
    /// Call initializer (`x = a.b.c(...)`).
    Call,
}

/// State machine peeling nested `Expr::Attribute` chains in a single flat loop without nested iteration.
enum PeelState<'a> {
    /// Ready to start classifying the next queued RHS slot.
    Idle,
    /// Peeling one `Expr::Attribute` chain toward its root `Expr::Name`.
    Active {
        /// Index in `slot_inits` receiving the finalized `InitId`.
        slot: usize,
        /// AST origin of the initializer expression.
        origin: AnnotationOrigin,
        /// Scoped span of the outermost RHS or callee attribute node.
        span: ScopedSpan,
        /// Whether the enclosing initializer is an alias or call.
        kind: InitKind,
        /// Next nested receiver expression to inspect.
        cur: &'a Expr,
    },
}

/// Finalized `InitId` recorded for each deduplicated RHS slot.
#[derive(Clone, Copy, Debug)]
pub(super) enum SlotInit {
    /// RHS expression does not represent a trackable binding target.
    Absent,
    /// RHS expression classified and stored at `InitId`.
    Stored(InitId),
}

/// Cohesive collector populating reusable [`BindingInitTable`] buffers in two flat passes.
struct InitCollector<'a, 's> {
    /// Finalized Python semantic table for `Expr::Name` binding lookups.
    semantic: &'s PySemantic,
    /// Unified worklist of remaining statements and expressions.
    work: Vec<CollectWork<'a>>,
    /// Deduplicated `(origin, rhs)` expressions referenced by at least one binding target.
    rhs_list: Vec<(AnnotationOrigin, &'a Expr)>,
    /// Borrowed reusable flat mapping from concrete `BindingIdx` to its shared `rhs_list` slot.
    binding_links: &'s mut Vec<(BindingIdx, usize)>,
    /// Borrowed reusable buffer for peeling `Expr::Attribute` segment names in reverse order.
    attr_scratch: &'s mut Vec<CompactString>,
    /// Borrowed reusable per-slot materialized `InitId` table populated during phase 2.
    slot_inits: &'s mut Vec<SlotInit>,
    /// Borrowed reusable output `BindingInitTable` populated during phase 2.
    out: &'s mut BindingInitTable,
}

impl<'a> InitCollector<'a, '_> {
    /// Queue one assignment or walrus target `Expr::Name` against `rhs`.
    fn queue_single_target(&mut self, origin: AnnotationOrigin, target: &Expr, rhs: &'a Expr) {
        let Expr::Name(name) = target else {
            return;
        };
        let key = semantic_types::target(origin, name.range(), RuffNodeKind::ExprName);
        let Some(&occ) = self.semantic.occurrences.get(&key) else {
            return;
        };
        if occ.bid == NO_BINDING_IDX {
            return;
        }
        let slot = self.rhs_list.len();
        self.rhs_list.push((origin, rhs));
        self.binding_links.push((BindingIdx(occ.bid), slot));
    }

    /// Queue all `Expr::Name` targets of `a1 = a2 = ... = rhs` sharing a single RHS slot.
    fn queue_assign_targets(&mut self, asg: &'a StmtAssign) {
        let origin = AnnotationOrigin::Main;
        let mut choice = SlotChoice::Unallocated;
        for target in &asg.targets {
            let Expr::Name(name) = target else {
                continue;
            };
            let key = semantic_types::target(origin, name.range(), RuffNodeKind::ExprName);
            let Some(&occ) = self.semantic.occurrences.get(&key) else {
                continue;
            };
            if occ.bid == NO_BINDING_IDX {
                continue;
            }
            let slot = match choice {
                SlotChoice::Allocated(existing) => existing,
                SlotChoice::Unallocated => {
                    let next = self.rhs_list.len();
                    self.rhs_list.push((origin, &asg.value));
                    choice = SlotChoice::Allocated(next);
                    next
                }
            };
            self.binding_links.push((BindingIdx(occ.bid), slot));
        }
    }

    /// Queue decorators, default arguments, and body statements of a function definition.
    fn queue_function_def(&mut self, def: &'a StmtFunctionDef) {
        let origin = AnnotationOrigin::Main;
        for dec in &def.decorator_list {
            self.work.push(CollectWork::Expr(origin, &dec.expression));
        }
        for param in def
            .parameters
            .posonlyargs
            .iter()
            .chain(&def.parameters.args)
            .chain(&def.parameters.kwonlyargs)
        {
            if let Some(default) = &param.default {
                self.work.push(CollectWork::Expr(origin, default));
            }
        }
        self.work
            .extend(def.body.iter().rev().map(CollectWork::Stmt));
    }

    /// Queue decorators and body statements of a class definition.
    fn queue_class_def(&mut self, cls: &'a StmtClassDef) {
        let origin = AnnotationOrigin::Main;
        for dec in &cls.decorator_list {
            self.work.push(CollectWork::Expr(origin, &dec.expression));
        }
        self.work
            .extend(cls.body.iter().rev().map(CollectWork::Stmt));
    }

    /// Queue control-flow statement bodies and condition expressions onto `self.work`.
    fn queue_control_stmt(&mut self, stmt: &'a Stmt) {
        let origin = AnnotationOrigin::Main;
        match stmt {
            Stmt::If(stmt_if) => {
                self.work.push(CollectWork::Expr(origin, &stmt_if.test));
                for clause in stmt_if.elif_else_clauses.iter().rev() {
                    self.work
                        .extend(clause.body.iter().rev().map(CollectWork::Stmt));
                    if let Some(test) = &clause.test {
                        self.work.push(CollectWork::Expr(origin, test));
                    }
                }
                self.work
                    .extend(stmt_if.body.iter().rev().map(CollectWork::Stmt));
            }
            Stmt::For(stmt_for) => {
                self.work.push(CollectWork::Expr(origin, &stmt_for.iter));
                self.work
                    .extend(stmt_for.orelse.iter().rev().map(CollectWork::Stmt));
                self.work
                    .extend(stmt_for.body.iter().rev().map(CollectWork::Stmt));
            }
            Stmt::While(stmt_while) => {
                self.work.push(CollectWork::Expr(origin, &stmt_while.test));
                self.work
                    .extend(stmt_while.orelse.iter().rev().map(CollectWork::Stmt));
                self.work
                    .extend(stmt_while.body.iter().rev().map(CollectWork::Stmt));
            }
            Stmt::With(stmt_with) => {
                for item in &stmt_with.items {
                    self.work
                        .push(CollectWork::Expr(origin, &item.context_expr));
                }
                self.work
                    .extend(stmt_with.body.iter().rev().map(CollectWork::Stmt));
            }
            Stmt::Try(stmt_try) => {
                self.work
                    .extend(stmt_try.finalbody.iter().rev().map(CollectWork::Stmt));
                self.work
                    .extend(stmt_try.orelse.iter().rev().map(CollectWork::Stmt));
                for handler in stmt_try.handlers.iter().rev() {
                    let ExceptHandler::ExceptHandler(except_handler) = handler;
                    self.work
                        .extend(except_handler.body.iter().rev().map(CollectWork::Stmt));
                }
                self.work
                    .extend(stmt_try.body.iter().rev().map(CollectWork::Stmt));
            }
            Stmt::Match(stmt_match) => {
                self.work
                    .push(CollectWork::Expr(origin, &stmt_match.subject));
                for case in stmt_match.cases.iter().rev() {
                    self.work
                        .extend(case.body.iter().rev().map(CollectWork::Stmt));
                    if let Some(guard) = &case.guard {
                        self.work.push(CollectWork::Expr(origin, guard));
                    }
                }
            }
            Stmt::FunctionDef(_)
            | Stmt::ClassDef(_)
            | Stmt::Assign(_)
            | Stmt::AnnAssign(_)
            | Stmt::AugAssign(_)
            | Stmt::Return(_)
            | Stmt::Expr(_)
            | Stmt::Assert(_)
            | Stmt::Raise(_)
            | Stmt::Import(_)
            | Stmt::ImportFrom(_)
            | Stmt::TypeAlias(_)
            | Stmt::Delete(_)
            | Stmt::Global(_)
            | Stmt::Nonlocal(_)
            | Stmt::Pass(_)
            | Stmt::Break(_)
            | Stmt::Continue(_)
            | Stmt::IpyEscapeCommand(_) => {}
        }
    }

    /// Push child expressions of container, comprehension, call, and slice nodes onto `self.work`.
    fn queue_compound_expr(&mut self, origin: AnnotationOrigin, expr: &'a Expr) {
        if let Expr::Dict(dict) = expr {
            for item in &dict.items {
                if let Some(key) = &item.key {
                    self.work.push(CollectWork::Expr(origin, key));
                }
                self.work.push(CollectWork::Expr(origin, &item.value));
            }
        } else if let Expr::Set(set_expr) = expr {
            self.work.extend(
                set_expr
                    .elts
                    .iter()
                    .map(|elt| CollectWork::Expr(origin, elt)),
            );
        } else if let Expr::List(list) = expr {
            self.work
                .extend(list.elts.iter().map(|elt| CollectWork::Expr(origin, elt)));
        } else if let Expr::Tuple(tup) = expr {
            self.work
                .extend(tup.elts.iter().map(|elt| CollectWork::Expr(origin, elt)));
        } else if let Expr::ListComp(_)
        | Expr::SetComp(_)
        | Expr::Generator(_)
        | Expr::DictComp(_) = expr
        {
            let (key, value, generators): (
                Option<&Expr>,
                &Expr,
                &[ruff_python_ast::Comprehension],
            ) = if let Expr::ListComp(comp) = expr {
                (None, comp.elt.as_ref(), &comp.generators)
            } else if let Expr::SetComp(comp) = expr {
                (None, comp.elt.as_ref(), &comp.generators)
            } else if let Expr::Generator(comp) = expr {
                (None, comp.elt.as_ref(), &comp.generators)
            } else if let Expr::DictComp(comp) = expr {
                (comp.key.as_deref(), comp.value.as_ref(), &comp.generators)
            } else {
                return;
            };
            if let Some(key_expr) = key {
                self.work.push(CollectWork::Expr(origin, key_expr));
            }
            self.work.push(CollectWork::Expr(origin, value));
            for clause in generators {
                self.work.push(CollectWork::Expr(origin, &clause.iter));
                self.work.extend(
                    clause
                        .ifs
                        .iter()
                        .map(|cond| CollectWork::Expr(origin, cond)),
                );
            }
        } else if let Expr::Compare(cmp) = expr {
            self.work
                .extend(cmp.operands.iter().map(|op| CollectWork::Expr(origin, op)));
        } else if let Expr::Call(call) = expr {
            self.work.push(CollectWork::Expr(origin, &call.func));
            self.work.extend(
                call.arguments
                    .args
                    .iter()
                    .map(|arg| CollectWork::Expr(origin, arg)),
            );
            self.work.extend(
                call.arguments
                    .keywords
                    .iter()
                    .map(|kw| CollectWork::Expr(origin, &kw.value)),
            );
        } else if let Expr::Slice(sl) = expr {
            if let Some(lo) = &sl.lower {
                self.work.push(CollectWork::Expr(origin, lo));
            }
            if let Some(hi) = &sl.upper {
                self.work.push(CollectWork::Expr(origin, hi));
            }
            if let Some(step) = &sl.step {
                self.work.push(CollectWork::Expr(origin, step));
            }
        } else {
            // Non-compound expressions are handled directly in `step_expr`.
        }
    }

    /// Process one popped statement work item.
    fn step_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::Assign(asg) => {
                self.queue_assign_targets(asg);
                self.work
                    .push(CollectWork::Expr(AnnotationOrigin::Main, &asg.value));
            }
            Stmt::AnnAssign(ann) => {
                if let Some(value) = &ann.value {
                    self.queue_single_target(AnnotationOrigin::Main, &ann.target, value);
                    self.work
                        .push(CollectWork::Expr(AnnotationOrigin::Main, value));
                }
            }
            Stmt::FunctionDef(def) => self.queue_function_def(def),
            Stmt::ClassDef(cls) => self.queue_class_def(cls),
            Stmt::If(_)
            | Stmt::For(_)
            | Stmt::While(_)
            | Stmt::With(_)
            | Stmt::Try(_)
            | Stmt::Match(_) => self.queue_control_stmt(stmt),
            Stmt::Expr(expr_stmt) => {
                self.work
                    .push(CollectWork::Expr(AnnotationOrigin::Main, &expr_stmt.value));
            }
            Stmt::Return(ret) => {
                if let Some(val) = &ret.value {
                    self.work
                        .push(CollectWork::Expr(AnnotationOrigin::Main, val));
                }
            }
            Stmt::AugAssign(aug) => {
                self.work
                    .push(CollectWork::Expr(AnnotationOrigin::Main, &aug.value));
            }
            Stmt::Assert(stmt_assert) => {
                self.work
                    .push(CollectWork::Expr(AnnotationOrigin::Main, &stmt_assert.test));
                if let Some(msg) = &stmt_assert.msg {
                    self.work
                        .push(CollectWork::Expr(AnnotationOrigin::Main, msg));
                }
            }
            Stmt::Raise(raise) => {
                if let Some(exc) = &raise.exc {
                    self.work
                        .push(CollectWork::Expr(AnnotationOrigin::Main, exc));
                }
                if let Some(cause) = &raise.cause {
                    self.work
                        .push(CollectWork::Expr(AnnotationOrigin::Main, cause));
                }
            }
            Stmt::Import(_)
            | Stmt::ImportFrom(_)
            | Stmt::TypeAlias(_)
            | Stmt::Delete(_)
            | Stmt::Global(_)
            | Stmt::Nonlocal(_)
            | Stmt::Pass(_)
            | Stmt::Break(_)
            | Stmt::Continue(_)
            | Stmt::IpyEscapeCommand(_) => {}
        }
    }

    /// Process one popped expression work item.
    fn step_expr(&mut self, origin: AnnotationOrigin, expr: &'a Expr) {
        match expr {
            Expr::Named(named) => {
                self.queue_single_target(origin, &named.target, &named.value);
                self.work.push(CollectWork::Expr(origin, &named.value));
            }
            Expr::BoolOp(op) => {
                self.work
                    .extend(op.values.iter().map(|val| CollectWork::Expr(origin, val)));
            }
            Expr::BinOp(op) => {
                self.work.push(CollectWork::Expr(origin, &op.left));
                self.work.push(CollectWork::Expr(origin, &op.right));
            }
            Expr::UnaryOp(op) => self.work.push(CollectWork::Expr(origin, &op.operand)),
            Expr::Lambda(lam) => {
                if let Some(params) = &lam.parameters {
                    self.work.extend(
                        params
                            .posonlyargs
                            .iter()
                            .chain(&params.args)
                            .chain(&params.kwonlyargs)
                            .filter_map(|param| param.default.as_deref())
                            .map(|def| CollectWork::Expr(origin, def)),
                    );
                }
                self.work.push(CollectWork::Expr(origin, &lam.body));
            }
            Expr::If(cond) => {
                self.work.push(CollectWork::Expr(origin, &cond.test));
                self.work.push(CollectWork::Expr(origin, &cond.body));
                self.work.push(CollectWork::Expr(origin, &cond.orelse));
            }
            Expr::Await(aw) => self.work.push(CollectWork::Expr(origin, &aw.value)),
            Expr::Yield(yield_expr) => {
                if let Some(val) = &yield_expr.value {
                    self.work.push(CollectWork::Expr(origin, val));
                }
            }
            Expr::YieldFrom(yf) => self.work.push(CollectWork::Expr(origin, &yf.value)),
            Expr::Attribute(attr) => {
                self.work.push(CollectWork::Expr(origin, &attr.value));
            }
            Expr::Subscript(sub) => {
                self.work.push(CollectWork::Expr(origin, &sub.value));
                self.work.push(CollectWork::Expr(origin, &sub.slice));
            }
            Expr::Starred(st) => self.work.push(CollectWork::Expr(origin, &st.value)),
            Expr::Dict(_)
            | Expr::Set(_)
            | Expr::List(_)
            | Expr::Tuple(_)
            | Expr::ListComp(_)
            | Expr::SetComp(_)
            | Expr::Generator(_)
            | Expr::DictComp(_)
            | Expr::Compare(_)
            | Expr::Call(_)
            | Expr::Slice(_) => self.queue_compound_expr(origin, expr),
            Expr::FString(_)
            | Expr::TString(_)
            | Expr::StringLiteral(_)
            | Expr::BytesLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NoneLiteral(_)
            | Expr::EllipsisLiteral(_)
            | Expr::Name(_)
            | Expr::IpyEscapeCommand(_) => {}
        }
    }

    /// Classify one queued RHS slot, either storing immediately or entering `PeelState::Active` for attribute chains.
    fn start_slot(
        &mut self,
        slot: usize,
        origin: AnnotationOrigin,
        rhs: &'a Expr,
    ) -> PeelState<'a> {
        if let Expr::Name(name) = rhs {
            let span = semantic_types::scoped_span(origin, name.range());
            let head_name: CompactString = name.id.as_str().into();
            let id = self.out.push_init(BindingInit::Alias {
                rhs: span,
                chain: InitChain::Chain(QualChain {
                    head: span,
                    head_name: CompactString::from(name.id.as_str()),
                    attrs: Box::new([]),
                }),
                direct_name: DirectName::Ident(head_name),
            });
            if let Some(entry) = self.slot_inits.get_mut(slot) {
                *entry = SlotInit::Stored(id);
            }
            PeelState::Idle
        } else if let Expr::Attribute(attr) = rhs {
            self.attr_scratch.clear();
            if self.attr_scratch.capacity() > SEMANTIC_AUX_SOFT_CAP {
                self.attr_scratch.shrink_to(SEMANTIC_AUX_SOFT_CAP);
            }
            self.attr_scratch.push(attr.attr.as_str().into());
            PeelState::Active {
                slot,
                origin,
                span: semantic_types::scoped_span(origin, attr.range()),
                kind: InitKind::Alias,
                cur: attr.value.as_ref(),
            }
        } else if let Expr::Call(call) = rhs {
            if let Expr::Name(name) = call.func.as_ref() {
                let span = semantic_types::scoped_span(origin, name.range());
                let head_name: CompactString = name.id.as_str().into();
                let id = self.out.push_init(BindingInit::Call {
                    func: span,
                    chain: InitChain::Chain(QualChain {
                        head: span,
                        head_name: CompactString::from(name.id.as_str()),
                        attrs: Box::new([]),
                    }),
                    direct_name: DirectName::Ident(head_name),
                });
                if let Some(entry) = self.slot_inits.get_mut(slot) {
                    *entry = SlotInit::Stored(id);
                }
                PeelState::Idle
            } else if let Expr::Attribute(attr) = call.func.as_ref() {
                self.attr_scratch.clear();
                if self.attr_scratch.capacity() > SEMANTIC_AUX_SOFT_CAP {
                    self.attr_scratch.shrink_to(SEMANTIC_AUX_SOFT_CAP);
                }
                self.attr_scratch.push(attr.attr.as_str().into());
                PeelState::Active {
                    slot,
                    origin,
                    span: semantic_types::scoped_span(origin, attr.range()),
                    kind: InitKind::Call,
                    cur: attr.value.as_ref(),
                }
            } else {
                PeelState::Idle
            }
        } else if let Expr::StringLiteral(lit) = rhs {
            let id = self
                .out
                .push_init(BindingInit::StringLiteral(semantic_types::span_of(
                    lit.range(),
                )));
            if let Some(entry) = self.slot_inits.get_mut(slot) {
                *entry = SlotInit::Stored(id);
            }
            PeelState::Idle
        } else {
            PeelState::Idle
        }
    }

    /// Finalize one peeled `Expr::Attribute` chain at its root expression and store the resulting `BindingInit`.
    fn finish_peel(
        &mut self,
        slot: usize,
        origin: AnnotationOrigin,
        span: ScopedSpan,
        kind: InitKind,
        root: &Expr,
    ) {
        let chain = if let Expr::Name(name) = root {
            self.attr_scratch.reverse();
            let attrs: Box<[CompactString]> = self.attr_scratch.drain(..).collect();
            InitChain::Chain(QualChain {
                head: semantic_types::scoped_span(origin, name.range()),
                head_name: name.id.as_str().into(),
                attrs,
            })
        } else {
            self.attr_scratch.clear();
            if self.attr_scratch.capacity() > SEMANTIC_AUX_SOFT_CAP {
                self.attr_scratch.shrink_to(SEMANTIC_AUX_SOFT_CAP);
            }
            InitChain::None
        };
        let init = match kind {
            InitKind::Alias => BindingInit::Alias {
                rhs: span,
                chain,
                direct_name: DirectName::None,
            },
            InitKind::Call => BindingInit::Call {
                func: span,
                chain,
                direct_name: DirectName::None,
            },
        };
        let id = self.out.push_init(init);
        if let Some(entry) = self.slot_inits.get_mut(slot) {
            *entry = SlotInit::Stored(id);
        }
    }

    /// Classify all queued RHS expressions in one flat state-machine loop and wire `by_binding`.
    fn materialize_inits(&mut self) {
        self.slot_inits.clear();
        self.slot_inits
            .resize(self.rhs_list.len(), SlotInit::Absent);
        let mut next_slot = 0_usize;
        let mut state = PeelState::Idle;
        loop {
            match state {
                PeelState::Idle => {
                    let Some(&(origin, rhs)) = self.rhs_list.get(next_slot) else {
                        break;
                    };
                    let slot = next_slot;
                    next_slot += 1;
                    state = self.start_slot(slot, origin, rhs);
                }
                PeelState::Active {
                    slot,
                    origin,
                    span,
                    kind,
                    cur,
                } => {
                    if let Expr::Attribute(attr) = cur {
                        self.attr_scratch.push(attr.attr.as_str().into());
                        state = PeelState::Active {
                            slot,
                            origin,
                            span,
                            kind,
                            cur: attr.value.as_ref(),
                        };
                    } else {
                        self.finish_peel(slot, origin, span, kind, cur);
                        state = PeelState::Idle;
                    }
                }
            }
        }
        for &(bid, slot) in self.binding_links.iter() {
            if let Some(&SlotInit::Stored(init_id)) = self.slot_inits.get(slot) {
                self.out.by_binding.extend([(bid, init_id)]);
            }
        }
    }
}

/// Iteratively collect all assignment and walrus `BindingInit` records into reusable scratch buffers.
pub(super) fn collect_all_inits_into(
    module: &Mod,
    annotations: &StringAnnotations,
    semantic: &PySemantic,
    out: &mut BindingInitTable,
    binding_links: &mut Vec<(BindingIdx, usize)>,
    attr_scratch: &mut Vec<CompactString>,
    slot_inits: &mut Vec<SlotInit>,
) {
    out.inits.clear();
    out.by_binding.clear();
    binding_links.clear();
    attr_scratch.clear();
    slot_inits.clear();
    let initial_work = match module {
        Mod::Module(mod_body) => mod_body.body.len() + annotations.entries.len(),
        Mod::Expression(_) => 1 + annotations.entries.len(),
    };
    let mut collector = InitCollector {
        semantic,
        work: Vec::with_capacity(initial_work),
        rhs_list: Vec::new(),
        binding_links,
        attr_scratch,
        slot_inits,
        out,
    };
    for (idx, entry) in annotations.entries.iter().enumerate().rev() {
        collector.work.push(CollectWork::Expr(
            AnnotationOrigin::SubAst(AnnotationIdx(idx)),
            entry.parsed.expr(),
        ));
    }
    match module {
        Mod::Module(mod_body) => {
            collector
                .work
                .extend(mod_body.body.iter().rev().map(CollectWork::Stmt));
        }
        Mod::Expression(expr_mod) => {
            collector
                .work
                .push(CollectWork::Expr(AnnotationOrigin::Main, &expr_mod.body));
        }
    }
    while let Some(item) = collector.work.pop() {
        match item {
            CollectWork::Stmt(stmt) => collector.step_stmt(stmt),
            CollectWork::Expr(origin, expr) => collector.step_expr(origin, expr),
        }
    }
    collector.materialize_inits();
}
