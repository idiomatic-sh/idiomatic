//! Structured control-flow (`for`/`while`/`if`/`with`/`match`/`try`), scope-region, and statement visitor core.

use super::super::constants::DUNDER_CLASS;
use super::super::types::IdentSlice;
use super::semantic_arena::OptIdent;
use super::semantic_arena_resolve::{ArenaSymbol, NonlocalLookup};
use super::semantic_driver::SemanticDriver;
use super::semantic_expr::ExprWalker;
use super::semantic_expr_queue::{ExprQueue, FunctionRead, TargetBindingKind};
use super::semantic_targets;
use super::semantic_types::{
    self, ArenaBindingKind, ArenaHandleError, ArenaScopeKind, OccResolution, OccSite, OptBinding,
    OptBranchId, QualPrefix, RecordedOcc,
};
use ruff_python_ast::{
    ElifElseClause, ExceptHandler, Expr, Identifier, MatchCase, NodeKind as RuffNodeKind, Stmt,
    StmtClassDef, StmtGlobal, StmtNonlocal, StmtTry,
};
use ruff_python_semantic::{BindingFlags, ScopeId};
use ruff_text_size::{Ranged as _, TextRange};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;

/// Cursor indexing the next unvisited entry in a deferred body or expression queue.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub(super) struct DeferredCursor(pub(super) usize);

/// Explicit heap worklist item driving iterative statement and class-body traversal.
pub(super) enum StmtWork<'ast> {
    /// Visit one Python statement.
    Stmt(&'ast Stmt),
    /// Pop class (and optional PEP 695 type-param) scopes and bind the class definition in `enclosing_scope`.
    FinishClassDef(&'ast StmtClassDef, ScopeId),
    /// Apply `CPython` local-hoist fixups after a deferred function body completes.
    FinishDeferredBody,
    /// Push a fresh branch frame and execute `stmts` before restoring the previous branch.
    BranchBody(&'ast [Stmt]),
    /// Restore a saved branch frame after a control-flow arm finishes.
    RestoreBranch(OptBranchId),
    /// Decrement `driver.branch_depth` after a branching statement finishes.
    DecBranchDepth,
    /// Evaluate one `elif`/`else` clause test and body inside a fresh branch frame.
    ElifElse(&'ast ElifElseClause),
    /// Visit one `match` case pattern, guard, and body inside a fresh branch frame.
    MatchCase(&'ast MatchCase),
    /// Visit one `try` `except` handler type, optional name binding, body, and cleanup.
    ExceptHandler(&'ast ExceptHandler),
    /// Push an `UnboundException` cleanup binding after an `except ... as name:` body finishes.
    UnbindExcept(&'ast Identifier, OptBinding),
}

/// Unified iterative statement and deferred-body/expression visitor sharing one reusable stack.
pub(super) struct StmtVisitor<'ast, 'd, 's> {
    /// Active semantic driver accumulating scopes, bindings, and occurrences.
    pub(super) driver: &'d mut SemanticDriver<'ast, 's>,
    /// Single reusable statement worklist stack shared across the module and all deferred bodies.
    pub(super) stack: Vec<StmtWork<'ast>>,
    /// Single reusable expression worklist queue shared across every expression/target traversal.
    pub(super) expr_queue: ExprQueue<'ast>,
    /// Single reusable per-function read buffer recycled across deferred function/lambda bodies.
    pub(super) read_buf: Vec<FunctionRead<'ast>>,
    /// Next unvisited index into `driver.deferred_bodies`.
    pub(super) body_cursor: DeferredCursor,
    /// Next unvisited index into `driver.deferred_exprs`.
    pub(super) expr_cursor: DeferredCursor,
}

/// Pending exception-handler target cleanup queued after an `except` block.
enum ExceptCleanup<'ast> {
    /// Handler did not bind an exception variable.
    None,
    /// Handler bound `name` and must unbind it (restoring `restored`) on handler exit.
    Active(&'ast Identifier, OptBinding),
}

impl<'ast> StmtVisitor<'ast, '_, '_> {
    /// Iteratively visit one expression reusing `self.expr_queue`.
    #[inline]
    pub(super) fn visit_expr(&mut self, expr: &'ast Expr) -> Result<(), ArenaHandleError> {
        ExprWalker {
            driver: self.driver,
            queue: &mut self.expr_queue,
        }
        .visit_expr(expr)
    }

    /// Iteratively visit one assignment/loop/with target reusing `self.expr_queue`.
    #[inline]
    pub(super) fn visit_target(
        &mut self,
        target: &'ast Expr,
        kind: TargetBindingKind,
    ) -> Result<(), ArenaHandleError> {
        ExprWalker {
            driver: self.driver,
            queue: &mut self.expr_queue,
        }
        .visit_target(target, kind)
    }

    /// Queue a slice of statements onto `self.stack` in reverse LIFO order.
    pub(super) fn push_stmts(&mut self, stmts: &'ast [Stmt]) {
        self.stack.extend(stmts.iter().rev().map(StmtWork::Stmt));
    }

    /// Record contiguous scope-span region for a non-empty statement slice.
    #[inline]
    pub(super) fn record_body_scope_region(
        &mut self,
        body: &[Stmt],
        scope_id: ScopeId,
    ) -> Result<(), ArenaHandleError> {
        if let (Some(first), Some(last)) = (body.first(), body.last()) {
            self.driver
                .record_scope_region(TextRange::new(first.start(), last.end()), scope_id)?;
        }
        Ok(())
    }

    /// Push the implicit `DunderClassCell` closure scope and bind `__class__` inside it.
    pub(super) fn push_dunder_class_cell(
        &mut self,
        range: TextRange,
    ) -> Result<(), ArenaHandleError> {
        let cell_scope = self
            .driver
            .arena
            .push_scope(ArenaScopeKind::DunderClassCell)?;
        let cell_bid = self.driver.arena.push_binding(
            range,
            ArenaBindingKind::DunderClassCell,
            BindingFlags::empty(),
            QualPrefix::NONE,
            OptIdent::None,
            OptIdent::None,
        )?;
        self.driver
            .add_to_scope(cell_scope, IdentSlice(DUNDER_CLASS), cell_bid)
    }

    /// Queue branching and structured control-flow statements (`for`, `while`, `if`, `with`, `match`, `try`).
    pub(super) fn visit_control_stmt(&mut self, stmt: &'ast Stmt) -> Result<(), ArenaHandleError> {
        match stmt {
            Stmt::For(stmt_for) => {
                self.visit_expr(&stmt_for.iter)?;
                self.driver.branch_depth.0 += 1;
                self.visit_target(&stmt_for.target, TargetBindingKind::LoopVar)?;
                self.stack.push(StmtWork::DecBranchDepth);
                if !stmt_for.orelse.is_empty() {
                    self.stack.push(StmtWork::BranchBody(&stmt_for.orelse));
                }
                self.stack.push(StmtWork::BranchBody(&stmt_for.body));
            }
            Stmt::While(stmt_while) => {
                self.visit_expr(&stmt_while.test)?;
                self.driver.branch_depth.0 += 1;
                self.stack.push(StmtWork::DecBranchDepth);
                if !stmt_while.orelse.is_empty() {
                    self.stack.push(StmtWork::BranchBody(&stmt_while.orelse));
                }
                self.stack.push(StmtWork::BranchBody(&stmt_while.body));
            }
            Stmt::If(stmt_if) => {
                self.visit_expr(&stmt_if.test)?;
                self.driver.branch_depth.0 += 1;
                self.stack.push(StmtWork::DecBranchDepth);
                for clause in stmt_if.elif_else_clauses.iter().rev() {
                    self.stack.push(StmtWork::ElifElse(clause));
                }
                self.stack.push(StmtWork::BranchBody(&stmt_if.body));
            }
            Stmt::With(stmt_with) => {
                for item in &stmt_with.items {
                    self.visit_expr(&item.context_expr)?;
                    if let Some(vars) = &item.optional_vars {
                        self.visit_target(vars, TargetBindingKind::WithItemVar)?;
                    }
                }
                self.push_stmts(&stmt_with.body);
            }
            Stmt::Match(stmt_match) => {
                self.visit_expr(&stmt_match.subject)?;
                self.driver.branch_depth.0 += 1;
                self.stack.push(StmtWork::DecBranchDepth);
                for case in stmt_match.cases.iter().rev() {
                    self.stack.push(StmtWork::MatchCase(case));
                }
            }
            Stmt::Try(stmt_try) => self.queue_try(stmt_try),
            Stmt::FunctionDef(_)
            | Stmt::ClassDef(_)
            | Stmt::Import(_)
            | Stmt::ImportFrom(_)
            | Stmt::Assign(_)
            | Stmt::AnnAssign(_)
            | Stmt::AugAssign(_)
            | Stmt::TypeAlias(_)
            | Stmt::Delete(_)
            | Stmt::Global(_)
            | Stmt::Nonlocal(_)
            | Stmt::Return(_)
            | Stmt::Raise(_)
            | Stmt::Assert(_)
            | Stmt::Expr(_)
            | Stmt::Pass(_)
            | Stmt::Break(_)
            | Stmt::Continue(_)
            | Stmt::IpyEscapeCommand(_) => {}
        }
        Ok(())
    }

    /// Queue one `try / except / else / finally` statement onto `self.stack`.
    fn queue_try(&mut self, stmt_try: &'ast StmtTry) {
        self.driver.branch_depth.0 += 1;
        self.stack.push(StmtWork::DecBranchDepth);
        if !stmt_try.finalbody.is_empty() {
            self.stack.push(StmtWork::BranchBody(&stmt_try.finalbody));
        }
        if !stmt_try.orelse.is_empty() {
            self.stack.push(StmtWork::BranchBody(&stmt_try.orelse));
        }
        for handler in stmt_try.handlers.iter().rev() {
            self.stack.push(StmtWork::ExceptHandler(handler));
        }
        self.stack.push(StmtWork::BranchBody(&stmt_try.body));
    }

    /// Process one popped `elif` / `else` clause.
    pub(super) fn step_elif_else(
        &mut self,
        clause: &'ast ElifElseClause,
    ) -> Result<(), ArenaHandleError> {
        if let Some(test) = &clause.test {
            self.visit_expr(test)?;
        }
        self.stack.push(StmtWork::BranchBody(&clause.body));
        Ok(())
    }

    /// Process one popped `match` case.
    pub(super) fn step_match_case(
        &mut self,
        case: &'ast MatchCase,
    ) -> Result<(), ArenaHandleError> {
        let mut walker = ExprWalker {
            driver: self.driver,
            queue: &mut self.expr_queue,
        };
        semantic_targets::visit_pattern(&mut walker, &case.pattern)?;
        let saved = self.driver.arena.push_branch();
        if let Some(guard) = &case.guard {
            self.visit_expr(guard)?;
        }
        self.stack.push(StmtWork::RestoreBranch(saved));
        self.push_stmts(&case.body);
        Ok(())
    }

    /// Process one popped `except` handler and queue its body plus exception-target cleanup.
    pub(super) fn step_except_handler(
        &mut self,
        handler: &'ast ExceptHandler,
    ) -> Result<(), ArenaHandleError> {
        let ExceptHandler::ExceptHandler(except_handler) = handler;
        if let Some(exc_type) = &except_handler.type_ {
            self.visit_expr(exc_type)?;
        }
        let cleanup = if let Some(name) = &except_handler.name {
            let ident = IdentSlice(name.as_str());
            let scope = self.driver.arena.scope_id;
            let prev = self.driver.arena.scope_get(scope, ident)?;
            let is_class_scope = self.driver.arena.scope_kind(scope)? == ArenaScopeKind::Class;
            let restored = if is_class_scope && prev == OptBinding::None {
                match self.driver.arena.lookup_symbol(ident)? {
                    ArenaSymbol::Binding(bid) => OptBinding::Some(bid),
                    ArenaSymbol::Builtin | ArenaSymbol::Unbound => OptBinding::None,
                }
            } else {
                prev
            };
            self.driver.bind_in_scope(
                scope,
                ident,
                name.range(),
                ArenaBindingKind::BoundException,
                BindingFlags::IN_EXCEPT_HANDLER,
                OccSite {
                    range: name.range(),
                    kind: RuffNodeKind::Identifier,
                },
            )?;
            ExceptCleanup::Active(name, restored)
        } else {
            ExceptCleanup::None
        };
        let saved_handler = self.driver.arena.push_branch();
        self.stack.push(StmtWork::RestoreBranch(saved_handler));
        if let ExceptCleanup::Active(name, restored) = cleanup {
            self.stack.push(StmtWork::UnbindExcept(name, restored));
        }
        self.push_stmts(&except_handler.body);
        Ok(())
    }

    /// Visit `global a, b`.
    pub(super) fn visit_global_stmt(
        &mut self,
        glob: &'ast StmtGlobal,
    ) -> Result<(), ArenaHandleError> {
        let cur_scope = self.driver.arena.scope_id;
        for name in &glob.names {
            let ident = IdentSlice(name.as_str());
            let real_target = self.driver.arena.scope_get(ScopeId::global(), ident)?;
            let qual_prefix = match real_target {
                OptBinding::Some(id) => self.driver.arena.binding(id)?.qual_prefix,
                OptBinding::None => QualPrefix::NONE,
            };
            let bid = self.driver.arena.push_binding(
                name.range(),
                ArenaBindingKind::Global(real_target),
                BindingFlags::GLOBAL,
                qual_prefix,
                OptIdent::None,
                OptIdent::None,
            )?;
            if !cur_scope.is_global() {
                self.driver.add_to_scope(cur_scope, ident, bid)?;
            }
            let resolution = match real_target {
                OptBinding::Some(id) => OccResolution::Binding(id),
                OptBinding::None => OccResolution::ExternalGlobal,
            };
            self.driver.put_occ(
                semantic_types::target(self.driver.origin, name.range(), RuffNodeKind::Identifier),
                RecordedOcc {
                    resolution,
                    access: BindingAccess::Declaration,
                    use_site_reads: Flag::Lowered,
                    qual_eligible: Flag::Raised,
                },
            );
        }
        Ok(())
    }

    /// Visit `nonlocal a, b`.
    pub(super) fn visit_nonlocal_stmt(
        &mut self,
        nonloc: &'ast StmtNonlocal,
    ) -> Result<(), ArenaHandleError> {
        let cur_scope = self.driver.arena.scope_id;
        for name in &nonloc.names {
            let ident = IdentSlice(name.as_str());
            let resolution = match self.driver.arena.nonlocal(ident)? {
                NonlocalLookup::Found(outer_bid) => {
                    self.driver.arena.add_ref_load(outer_bid)?;
                    let qual_prefix = self.driver.arena.binding(outer_bid)?.qual_prefix;
                    let bid = self.driver.arena.push_binding(
                        name.range(),
                        ArenaBindingKind::Nonlocal(outer_bid),
                        BindingFlags::NONLOCAL,
                        qual_prefix,
                        OptIdent::None,
                        OptIdent::None,
                    )?;
                    self.driver.add_to_scope(cur_scope, ident, bid)?;
                    OccResolution::Binding(outer_bid)
                }
                NonlocalLookup::Absent => OccResolution::Unbound,
            };
            self.driver.put_occ(
                semantic_types::target(self.driver.origin, name.range(), RuffNodeKind::Identifier),
                RecordedOcc {
                    resolution,
                    access: BindingAccess::Declaration,
                    use_site_reads: Flag::Lowered,
                    qual_eligible: Flag::Raised,
                },
            );
        }
        Ok(())
    }
}
