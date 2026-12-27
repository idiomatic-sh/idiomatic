//! Thin statement/scope AST driver populating [`SemanticArena`] and finalizing into [`PySemantic`].

mod control;
mod imports;

use super::super::constants::SEMANTIC_AUX_SOFT_CAP;
use super::super::types::{IdentSlice, StringAnnotations};
use super::semantic::PySemantic;
use super::semantic_arena::OptIdent;
use super::semantic_driver::{DriverBuffers, SemanticDriver};
use super::semantic_expr;
use super::semantic_finalize;
use super::semantic_targets;
use super::semantic_types::{
    self, ArenaBindingKind, ArenaHandleError, ArenaScopeKind, DeferredBody, DeferredExpr,
    DeferredScopePolicy, DirectiveLookup, FunctionRead, OccResolution, OccSite, OptBinding,
    OptBranchId, QualPrefix, RecordedOcc, SemanticScratch,
};
use super::symtable_decls;
use ruff_python_ast::{
    ElifElseClause, ExceptHandler, Expr, Identifier, MatchCase, Mod, NodeKind as RuffNodeKind,
    PySourceType, PythonVersion, Stmt, StmtAnnAssign, StmtAugAssign, StmtClassDef, StmtFunctionDef,
    StmtTypeAlias,
};
use ruff_python_semantic::{BindingFlags, ScopeId, SemanticModelFlags};
use ruff_text_size::Ranged as _;
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;

/// Reusable scratch and output destination buffers passed into [`run_into`].
pub(super) struct RunBuffers<'a> {
    /// Worker-local reusable transient semantic-driver scratch.
    pub(super) scratch: &'a mut SemanticScratch,
    /// Reusable per-file semantic output tables.
    pub(super) out: &'a mut PySemantic,
}

/// Phase of deferred-queue draining after the active statement stack empties.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DrainPhase {
    /// Draining deferred function and lambda bodies before deferred annotations/type aliases.
    Bodies,
    /// Draining deferred annotations and PEP 695 type-alias values.
    Exprs,
}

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
    pub(super) expr_queue: semantic_expr::ExprQueue<'ast>,
    /// Single reusable per-function read buffer recycled across deferred function/lambda bodies.
    read_buf: Vec<FunctionRead<'ast>>,
    /// Next unvisited index into `driver.deferred_bodies`.
    body_cursor: usize,
    /// Next unvisited index into `driver.deferred_exprs`.
    expr_cursor: usize,
}

/// Run the unified semantic driver over `module` and finalize directly into `bufs.out`.
pub(super) fn run_into(
    module: &Mod,
    source_type: PySourceType,
    target_version: PythonVersion,
    annotations: &StringAnnotations,
    bufs: RunBuffers<'_>,
) -> Result<(), ArenaHandleError> {
    let RunBuffers { scratch, out } = bufs;
    let mut driver = SemanticDriver::new(
        source_type,
        target_version,
        annotations,
        DriverBuffers {
            scopes: &mut scratch.scopes,
            bindings: &mut scratch.bindings,
            occurrences: &mut scratch.occurrences,
            scope_regions: &mut out.scope_regions,
            directive_targets: &mut scratch.directive_targets,
            branch_aliases: &mut scratch.branch_aliases,
            invalidated_qual: &mut scratch.invalidated_qual,
            invalidated_scope_qual: &mut scratch.invalidated_scope_qual,
            module_prefixes: &mut out.module_prefixes,
            import_prefixes: &mut out.import_prefixes,
        },
    );
    {
        let initial_cap = match module {
            Mod::Module(mod_body) => mod_body.body.len(),
            Mod::Expression(_) => 0,
        };
        let mut visitor = StmtVisitor {
            driver: &mut driver,
            stack: Vec::with_capacity(initial_cap),
            expr_queue: semantic_expr::ExprQueue::new(),
            read_buf: Vec::new(),
            body_cursor: 0,
            expr_cursor: 0,
        };
        match module {
            Mod::Module(mod_body) => {
                if symtable_decls::module_has_future_annotations(&mod_body.body) == Flag::Raised {
                    visitor
                        .driver
                        .arena
                        .flags
                        .insert(SemanticModelFlags::FUTURE_ANNOTATIONS);
                }
                visitor
                    .driver
                    .arena
                    .collect_globals_from_body(&mod_body.body)?;
                control::push_stmts(&mut visitor, &mod_body.body);
            }
            Mod::Expression(expr_mod) => {
                visitor.visit_expr(&expr_mod.body)?;
            }
        }
        visitor.drain_all()?;
    }
    let qual_head_bloom = driver.qual_head_bloom;
    let SemanticDriver {
        arena,
        occurrences,
        scope_regions,
        directive_targets,
        branch_aliases,
        ..
    } = driver;
    let mut finalize_out = semantic_finalize::FinalizeOut {
        scope_depths: &mut out.scope_depths,
        scope_regions,
        symbols: &mut out.symbols,
        additional_decls: &mut out.additional_decls,
        site_reads: &mut out.site_reads,
        site_value_reads: &mut out.site_value_reads,
        binding_nodes: &mut out.binding_nodes,
        occurrences_map: &mut out.occurrences,
        qual_head_bloom: &mut out.qual_head_bloom,
        last_occ: &out.last_occ,
    };
    let finalize_scratch = semantic_finalize::FinalizeScratch {
        targets: &mut scratch.targets,
        chain: &mut scratch.chain,
        decl_bids: &mut scratch.decl_bids,
        deletion_bid: &mut scratch.deletion_bid,
        region_stack: &mut scratch.region_stack,
    };
    semantic_finalize::finalize_into(
        &arena,
        occurrences,
        directive_targets,
        branch_aliases,
        qual_head_bloom,
        finalize_scratch,
        &mut finalize_out,
    )
}

impl<'ast> StmtVisitor<'ast, '_, '_> {
    /// Iteratively visit one expression reusing `self.expr_queue`.
    #[inline]
    pub(super) fn visit_expr(&mut self, expr: &'ast Expr) -> Result<(), ArenaHandleError> {
        semantic_expr::visit_expr(self.driver, &mut self.expr_queue, expr)
    }

    /// Iteratively visit one assignment/loop/with target reusing `self.expr_queue`.
    #[inline]
    pub(super) fn visit_target(
        &mut self,
        target: &'ast Expr,
        kind: semantic_expr::TargetBindingKind,
    ) -> Result<(), ArenaHandleError> {
        semantic_expr::visit_target(self.driver, &mut self.expr_queue, target, kind)
    }

    /// Drain the unified statement worklist together with all deferred bodies and expressions.
    pub(super) fn drain_all(&mut self) -> Result<(), ArenaHandleError> {
        let mut phase = DrainPhase::Bodies;
        loop {
            if let Some(work) = self.stack.pop() {
                match work {
                    StmtWork::Stmt(stmt) => self.visit_stmt(stmt)?,
                    StmtWork::FinishClassDef(cls, enclosing_scope) => {
                        self.finish_class_def(cls, enclosing_scope)?;
                    }
                    StmtWork::FinishDeferredBody => self.finish_deferred_body()?,
                    StmtWork::BranchBody(body) => {
                        let saved = self.driver.arena.push_branch();
                        self.stack.push(StmtWork::RestoreBranch(saved));
                        control::push_stmts(self, body);
                    }
                    StmtWork::RestoreBranch(saved) => {
                        self.driver.arena.restore_branch(saved);
                    }
                    StmtWork::DecBranchDepth => self.driver.branch_depth.0 -= 1,
                    StmtWork::ElifElse(clause) => control::step_elif_else(self, clause)?,
                    StmtWork::MatchCase(case) => control::step_match_case(self, case)?,
                    StmtWork::ExceptHandler(handler) => {
                        control::step_except_handler(self, handler)?;
                    }
                    StmtWork::UnbindExcept(name, restored) => {
                        self.unbind_except(name, restored)?;
                    }
                }
                continue;
            }
            match phase {
                DrainPhase::Bodies => {
                    if self.step_next_deferred_body()? == Flag::Raised {
                        continue;
                    }
                    if self.expr_cursor < self.driver.deferred_exprs.len() {
                        phase = DrainPhase::Exprs;
                        continue;
                    }
                    break;
                }
                DrainPhase::Exprs => {
                    if self.step_next_deferred_expr()? == Flag::Raised {
                        continue;
                    }
                    if self.body_cursor < self.driver.deferred_bodies.len() {
                        phase = DrainPhase::Bodies;
                        continue;
                    }
                    break;
                }
            }
        }
        Ok(())
    }
    /// Pop class (and optional PEP 695 type-param) scopes and bind the class in `enclosing_scope`.
    fn finish_class_def(
        &mut self,
        cls: &'ast StmtClassDef,
        enclosing_scope: ScopeId,
    ) -> Result<(), ArenaHandleError> {
        self.driver.arena.pop_scope()?;
        if cls.type_params.is_some() {
            self.driver.arena.pop_scope()?;
        }
        self.driver.bind_in_scope(
            enclosing_scope,
            IdentSlice(cls.name.as_str()),
            cls.name.range(),
            ArenaBindingKind::ClassDefinition,
            BindingFlags::empty(),
            OccSite {
                range: cls.range(),
                kind: RuffNodeKind::StmtClassDef,
            },
        )
    }

    /// Reclaim the per-function read buffer and apply `CPython` local-hoist fixups.
    fn finish_deferred_body(&mut self) -> Result<(), ArenaHandleError> {
        if let Some(buf) = self.driver.function_reads.pop() {
            self.read_buf = buf;
        }
        self.driver
            .apply_local_hoist_fixup(self.driver.arena.scope_id, &self.read_buf)
    }

    /// Bind an `UnboundException` cleanup entry when exiting an `except ... as name:` handler.
    fn unbind_except(
        &mut self,
        name: &'ast Identifier,
        restored: OptBinding,
    ) -> Result<(), ArenaHandleError> {
        let unbind = self.driver.arena.push_binding(
            name.range(),
            ArenaBindingKind::UnboundException(restored),
            BindingFlags::empty(),
            QualPrefix::NONE,
            OptIdent::None,
            OptIdent::None,
        );
        let cur = self.driver.arena.scope_id;
        self.driver
            .add_to_scope(cur, IdentSlice(name.as_str()), unbind)
    }

    /// Schedule the next queued deferred function body onto `self.stack` or visit the next deferred lambda.
    fn step_next_deferred_body(&mut self) -> Result<Flag, ArenaHandleError> {
        let Some(entry) = self.driver.deferred_bodies.get(self.body_cursor) else {
            return Ok(Flag::Lowered);
        };
        let item = match entry {
            DeferredBody::Function {
                body,
                snapshot,
                origin,
            } => DeferredBody::Function {
                body,
                snapshot: *snapshot,
                origin: *origin,
            },
            DeferredBody::Lambda {
                body,
                snapshot,
                origin,
            } => DeferredBody::Lambda {
                body,
                snapshot: *snapshot,
                origin: *origin,
            },
        };
        self.body_cursor += 1;
        self.read_buf.clear();
        if self.read_buf.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.read_buf.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        self.driver
            .function_reads
            .push(core::mem::take(&mut self.read_buf));
        match item {
            DeferredBody::Function {
                body,
                snapshot,
                origin,
            } => {
                self.driver.arena.restore(snapshot);
                self.driver.origin = origin;
                self.driver.deferred_policy = DeferredScopePolicy::Standard;
                self.stack.push(StmtWork::FinishDeferredBody);
                control::push_stmts(self, body);
            }
            DeferredBody::Lambda {
                body,
                snapshot,
                origin,
            } => {
                self.driver.arena.restore(snapshot);
                self.driver.origin = origin;
                self.driver.deferred_policy = DeferredScopePolicy::Standard;
                self.visit_expr(body)?;
                if let Some(buf) = self.driver.function_reads.pop() {
                    self.read_buf = buf;
                }
                self.driver
                    .apply_local_hoist_fixup(self.driver.arena.scope_id, &self.read_buf)?;
            }
        }
        Ok(Flag::Raised)
    }

    /// Visit the next queued deferred annotation or type-alias expression.
    fn step_next_deferred_expr(&mut self) -> Result<Flag, ArenaHandleError> {
        let Some(entry) = self.driver.deferred_exprs.get(self.expr_cursor) else {
            return Ok(Flag::Lowered);
        };
        let item = DeferredExpr {
            expr: entry.expr,
            snapshot: entry.snapshot,
            origin: entry.origin,
            extra_flags: entry.extra_flags,
            scope_policy: entry.scope_policy,
        };
        self.expr_cursor += 1;
        self.driver.arena.restore(item.snapshot);
        self.driver.arena.flags.insert(item.extra_flags);
        self.driver.origin = item.origin;
        self.driver.deferred_policy = item.scope_policy;
        self.visit_expr(item.expr)?;
        self.driver.deferred_policy = DeferredScopePolicy::Standard;
        Ok(Flag::Raised)
    }

    /// Visit one Python statement and queue any nested statement work onto `self.stack`.
    fn visit_stmt(&mut self, stmt: &'ast Stmt) -> Result<(), ArenaHandleError> {
        match stmt {
            Stmt::FunctionDef(def) => self.visit_function_def(def)?,
            Stmt::ClassDef(cls) => self.visit_class_def(cls)?,
            Stmt::Import(imp) => imports::visit_import(self.driver, imp)?,
            Stmt::ImportFrom(imp) => imports::visit_import_from(self.driver, imp)?,
            Stmt::Assign(asg) => {
                self.visit_expr(&asg.value)?;
                for target in &asg.targets {
                    self.visit_target(target, semantic_expr::TargetBindingKind::Assignment)?;
                }
            }
            Stmt::AnnAssign(ann) => self.visit_ann_assign(ann)?,
            Stmt::AugAssign(aug) => self.visit_aug_assign(aug)?,
            Stmt::TypeAlias(alias) => self.visit_type_alias(alias)?,
            Stmt::For(_)
            | Stmt::While(_)
            | Stmt::If(_)
            | Stmt::With(_)
            | Stmt::Match(_)
            | Stmt::Try(_) => control::visit_control_stmt(self, stmt)?,
            Stmt::Delete(del) => {
                for target in &del.targets {
                    semantic_targets::visit_delete_target(
                        self.driver,
                        &mut self.expr_queue,
                        target,
                    )?;
                }
            }
            Stmt::Global(glob) => control::visit_global_stmt(self, glob)?,
            Stmt::Nonlocal(nonloc) => control::visit_nonlocal_stmt(self, nonloc)?,
            Stmt::Return(ret) => {
                if let Some(val) = &ret.value {
                    self.visit_expr(val)?;
                }
            }
            Stmt::Raise(raise) => {
                if let Some(exc) = &raise.exc {
                    self.visit_expr(exc)?;
                }
                if let Some(cause) = &raise.cause {
                    self.visit_expr(cause)?;
                }
            }
            Stmt::Assert(stmt_assert) => {
                self.visit_expr(&stmt_assert.test)?;
                if let Some(msg) = &stmt_assert.msg {
                    self.visit_expr(msg)?;
                }
            }
            Stmt::Expr(expr_stmt) => self.visit_expr(&expr_stmt.value)?,
            Stmt::Pass(_) | Stmt::Break(_) | Stmt::Continue(_) | Stmt::IpyEscapeCommand(_) => {}
        }
        Ok(())
    }

    /// Visit `def` / `async def` with enclosing defaults, type params, `__class__` cell, and deferred body.
    fn visit_function_def(&mut self, def: &'ast StmtFunctionDef) -> Result<(), ArenaHandleError> {
        for dec in &def.decorator_list {
            self.visit_expr(&dec.expression)?;
        }
        let enclosing_scope = self.driver.arena.scope_id;
        let in_class = self.driver.arena.scope_kind(enclosing_scope)? == ArenaScopeKind::Class;
        let has_type_params = def.type_params.is_some();
        if in_class && has_type_params {
            control::push_dunder_class_cell(self, def.name.range())?;
        }
        if let Some(tp) = &def.type_params {
            let type_scope = self.driver.arena.push_scope(ArenaScopeKind::Type);
            self.driver.record_scope_region(tp.range(), type_scope);
            semantic_expr::bind_type_params(self.driver, tp)?;
        }
        let header_scope = self.driver.arena.scope_id;
        let ann_policy = if in_class {
            DeferredScopePolicy::MethodSkipClass
        } else {
            DeferredScopePolicy::Standard
        };
        semantic_expr::visit_param_defaults_and_annotations(
            self.driver,
            &mut self.expr_queue,
            &def.parameters,
            ann_policy,
            enclosing_scope,
        )?;
        if let Some(ret) = &def.returns {
            if header_scope != enclosing_scope {
                self.driver.record_scope_region(ret.range(), header_scope);
            }
            semantic_expr::visit_annotation(self.driver, &mut self.expr_queue, ret, ann_policy)?;
        }
        if in_class && !has_type_params {
            control::push_dunder_class_cell(self, def.name.range())?;
        }
        let fn_scope = self.driver.arena.push_scope(ArenaScopeKind::Function);
        self.driver.arena.collect_globals_from_body(&def.body)?;
        semantic_expr::bind_parameters(self.driver, &def.parameters, header_scope)?;
        control::record_body_scope_region(self, &def.body, fn_scope);
        let snapshot = self.driver.arena.snapshot();
        let origin = self.driver.origin;
        self.driver.deferred_bodies.push(DeferredBody::Function {
            body: &def.body,
            snapshot,
            origin,
        });
        self.driver.arena.pop_scope()?;
        if in_class && !has_type_params {
            self.driver.arena.pop_scope()?;
        }
        if has_type_params {
            self.driver.arena.pop_scope()?;
        }
        if in_class && has_type_params {
            self.driver.arena.pop_scope()?;
        }
        self.driver.bind_in_scope(
            enclosing_scope,
            IdentSlice(def.name.as_str()),
            def.name.range(),
            ArenaBindingKind::FunctionDefinition,
            BindingFlags::empty(),
            OccSite {
                range: def.range(),
                kind: RuffNodeKind::StmtFunctionDef,
            },
        )
    }

    /// Visit `class` with enclosing bases/decorators and queue eager class body + post-binding.
    fn visit_class_def(&mut self, cls: &'ast StmtClassDef) -> Result<(), ArenaHandleError> {
        for dec in &cls.decorator_list {
            self.visit_expr(&dec.expression)?;
        }
        let enclosing_scope = self.driver.arena.scope_id;
        if let Some(tp) = &cls.type_params {
            let type_scope = self.driver.arena.push_scope(ArenaScopeKind::Type);
            self.driver.record_scope_region(tp.range(), type_scope);
            semantic_expr::bind_type_params(self.driver, tp)?;
        }
        if let Some(args) = &cls.arguments {
            if cls.type_params.is_some() {
                let type_scope = self.driver.arena.scope_id;
                self.driver.record_scope_region(args.range(), type_scope);
            }
            semantic_expr::visit_arguments(self.driver, &mut self.expr_queue, args)?;
        }
        let cls_scope = self.driver.arena.push_scope(ArenaScopeKind::Class);
        self.driver.arena.collect_globals_from_body(&cls.body)?;
        control::record_body_scope_region(self, &cls.body, cls_scope);
        self.stack
            .push(StmtWork::FinishClassDef(cls, enclosing_scope));
        control::push_stmts(self, &cls.body);
        Ok(())
    }

    /// Visit `type Name[T] = expr` with PEP 695 deferred value resolution.
    fn visit_type_alias(&mut self, alias: &'ast StmtTypeAlias) -> Result<(), ArenaHandleError> {
        let enclosing_scope = self.driver.arena.scope_id;
        if let Expr::Name(name) = alias.name.as_ref() {
            self.driver.bind_in_scope(
                enclosing_scope,
                IdentSlice(name.id.as_str()),
                name.range(),
                ArenaBindingKind::Assignment,
                BindingFlags::DEFERRED_TYPE_ALIAS,
                OccSite {
                    range: name.range(),
                    kind: RuffNodeKind::ExprName,
                },
            )?;
        }
        let type_scope = self.driver.arena.push_scope(ArenaScopeKind::Type);
        if let Some(tp) = &alias.type_params {
            self.driver.record_scope_region(tp.range(), type_scope);
            semantic_expr::bind_type_params(self.driver, tp)?;
        }
        self.driver
            .record_scope_region(alias.value.range(), type_scope);
        let snapshot = self.driver.arena.snapshot();
        let origin = self.driver.origin;
        self.driver.deferred_exprs.push(DeferredExpr {
            expr: &alias.value,
            snapshot,
            origin,
            extra_flags: SemanticModelFlags::DEFERRED_TYPE_ALIAS,
            scope_policy: DeferredScopePolicy::Standard,
        });
        self.driver.arena.pop_scope()
    }

    /// Visit `x: T` or `x: T = value`.
    fn visit_ann_assign(&mut self, ann: &'ast StmtAnnAssign) -> Result<(), ArenaHandleError> {
        semantic_expr::visit_annotation(
            self.driver,
            &mut self.expr_queue,
            &ann.annotation,
            DeferredScopePolicy::Standard,
        )?;
        if let Some(value) = &ann.value {
            self.visit_expr(value)?;
            self.visit_target(&ann.target, semantic_expr::TargetBindingKind::Assignment)?;
        } else if let Expr::Name(name) = ann.target.as_ref() {
            let scope = self.driver.arena.scope_id;
            if let OptBinding::Some(existing) =
                self.driver.arena.scope_get(scope, name.id.as_str())?
                && !matches!(
                    self.driver.arena.binding(existing)?.kind,
                    ArenaBindingKind::Deletion | ArenaBindingKind::UnboundException(_)
                )
            {
                let access = if matches!(
                    self.driver.arena.binding(existing)?.kind,
                    ArenaBindingKind::Annotation
                ) {
                    BindingAccess::Declaration
                } else {
                    BindingAccess::Write
                };
                self.driver.put_occ(
                    semantic_types::target(
                        self.driver.origin,
                        name.range(),
                        RuffNodeKind::ExprName,
                    ),
                    RecordedOcc {
                        resolution: OccResolution::Binding(existing),
                        access,
                        use_site_reads: Flag::Lowered,
                        qual_eligible: Flag::Raised,
                    },
                );
            } else {
                self.driver.bind_in_scope(
                    scope,
                    IdentSlice(name.id.as_str()),
                    name.range(),
                    ArenaBindingKind::Annotation,
                    BindingFlags::empty(),
                    OccSite {
                        range: name.range(),
                        kind: RuffNodeKind::ExprName,
                    },
                )?;
            }
        } else {
            self.visit_target(&ann.target, semantic_expr::TargetBindingKind::Annotation)?;
        }
        Ok(())
    }

    /// Visit `target op= value`.
    fn visit_aug_assign(&mut self, aug: &'ast StmtAugAssign) -> Result<(), ArenaHandleError> {
        self.visit_expr(&aug.value)?;
        if let Expr::Name(name) = aug.target.as_ref() {
            let read_res = self.driver.resolve_name_load(name)?;
            let occ_target =
                semantic_types::target(self.driver.origin, name.range(), RuffNodeKind::ExprName);
            let in_function = matches!(
                self.driver.arena.current_scope_kind()?,
                ArenaScopeKind::Function | ArenaScopeKind::Lambda
            );
            let same_or_directive = match read_res {
                OccResolution::Binding(bid)
                    if self.driver.arena.binding(bid)?.scope == self.driver.arena.scope_id
                        || !matches!(
                            self.driver.directive_in_scope(
                                self.driver.arena.scope_id,
                                IdentSlice(name.id.as_str()),
                            )?,
                            DirectiveLookup::Local
                        ) =>
                {
                    OptBinding::Some(bid)
                }
                OccResolution::Binding(_)
                | OccResolution::DeletedGlobalBuiltin(_)
                | OccResolution::UnboundDeletedBuiltin
                | OccResolution::Builtin
                | OccResolution::ExternalGlobal
                | OccResolution::Unbound => OptBinding::None,
            };
            if let OptBinding::Some(bid) = same_or_directive {
                self.driver.arena.add_extra_write(bid)?;
                self.driver
                    .invalidate_qual(self.driver.arena.scope_id, bid)?;
                self.driver.put_occ(
                    occ_target,
                    RecordedOcc {
                        resolution: OccResolution::Binding(bid),
                        access: BindingAccess::ReadWrite,
                        use_site_reads: Flag::Lowered,
                        qual_eligible: Flag::Lowered,
                    },
                );
            } else {
                let scope = self.driver.arena.scope_id;
                let new_bid = self.driver.arena.push_binding(
                    name.range(),
                    ArenaBindingKind::Assignment,
                    BindingFlags::empty(),
                    QualPrefix::NONE,
                    OptIdent::None,
                    OptIdent::None,
                );
                self.driver
                    .add_to_scope(scope, IdentSlice(name.id.as_str()), new_bid)?;
                self.driver.set_binding_node(new_bid, occ_target)?;
                let resolution = if in_function {
                    OccResolution::Binding(new_bid)
                } else {
                    read_res
                };
                self.driver.put_occ(
                    occ_target,
                    RecordedOcc {
                        resolution,
                        access: BindingAccess::ReadWrite,
                        use_site_reads: Flag::Lowered,
                        qual_eligible: Flag::Lowered,
                    },
                );
            }
        } else {
            self.visit_target(&aug.target, semantic_expr::TargetBindingKind::Assignment)?;
        }
        Ok(())
    }
}
