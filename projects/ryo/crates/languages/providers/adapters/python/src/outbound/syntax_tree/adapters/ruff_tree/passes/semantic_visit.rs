//! Thin statement/scope AST driver populating `SemanticArena` and finalizing into reusable semantic tables.

use super::super::constants::SEMANTIC_AUX_SOFT_CAP;
use super::super::types::{AccessCount, IdentSlice, ScopeDepth};
use super::dismantle::StringAnnotations;
use super::semantic_arena::OptIdent;
use super::semantic_driver::{DriverBuffers, SemanticDriver};
use super::semantic_expr::ExprWalker;
use super::semantic_expr_params;
use super::semantic_expr_queue::{
    DeferredBody, DeferredExpr, DeferredScopePolicy, ExprQueue, TargetBindingKind,
};
use super::semantic_finalize::{self, FinalizeOut, FinalizeScratch, FinalizeTarget};
use super::semantic_targets;
use super::semantic_types::{
    self, ArenaBindingKind, ArenaHandleError, ArenaScopeKind, DirectiveLookup, FinalOcc,
    ImportPrefixEntry, ModulePrefixText, OccResolution, OccSite, OptBinding, QualHeadBloom,
    QualPrefix, RecordedOcc, ScopeRegion, SemanticAnchor, SemanticScratch, SemanticTarget,
    SymbolSummary,
};
use super::semantic_visit_control::{DeferredCursor, StmtVisitor, StmtWork};
use super::semantic_visit_imports;
use super::symtable_decls;
use ruff_python_ast::{
    Expr, Identifier, Mod, NodeKind as RuffNodeKind, PySourceType, PythonVersion, Stmt,
    StmtAnnAssign, StmtAugAssign, StmtClassDef, StmtFunctionDef, StmtTypeAlias,
};
use ruff_python_semantic::{BindingFlags, ScopeId, SemanticModelFlags};
use ruff_text_size::Ranged as _;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::{ByteSpan, Flag};

/// Mutable destination tables owned by `PySemantic` and populated in place by [`run_into`].
pub(super) struct SemanticOut<'a> {
    /// Lexical nesting depth per scope.
    pub(super) scope_depths: &'a mut Vec<ScopeDepth>,
    /// Contiguous scope-span regions.
    pub(super) scope_regions: &'a mut Vec<ScopeRegion>,
    /// Compact per-symbol summaries.
    pub(super) symbols: &'a mut Vec<SymbolSummary>,
    /// Flattened additional declaration spans.
    pub(super) additional_decls: &'a mut Vec<ByteSpan>,
    /// Per-`BindingId` finalized site read counts.
    pub(super) site_reads: &'a mut Vec<AccessCount>,
    /// Per-`BindingId` finalized site value-read counts.
    pub(super) site_value_reads: &'a mut Vec<AccessCount>,
    /// Dense `BindingId::index()` -> canonical AST node anchor.
    pub(super) binding_nodes: &'a mut Vec<SemanticAnchor>,
    /// Compact finalized occurrence table keyed by `SemanticTarget`.
    pub(super) occurrences: &'a mut FxHashMap<SemanticTarget, FinalOcc>,
    /// Deduplicated module-prefix strings shared by `import_prefixes`.
    pub(super) module_prefixes: &'a mut Vec<ModulePrefixText>,
    /// Interned import prefixes referenced by `FinalOcc::qual_prefix`.
    pub(super) import_prefixes: &'a mut Vec<ImportPrefixEntry>,
    /// 256-bit bloom filter of identifier names that resolved to an import or builtin.
    pub(super) qual_head_bloom: &'a mut QualHeadBloom,
}

/// Reusable scratch and output destination buffers passed into [`run_into`].
pub(super) struct RunBuffers<'a> {
    /// Worker-local reusable transient semantic-driver scratch.
    pub(super) scratch: &'a mut SemanticScratch,
    /// Reusable per-file semantic output tables.
    pub(super) out: SemanticOut<'a>,
}

/// Phase of deferred-queue draining after the active statement stack empties.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DrainPhase {
    /// Draining deferred function and lambda bodies before deferred annotations/type aliases.
    Bodies,
    /// Draining deferred annotations and PEP 695 type-alias values.
    Exprs,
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
            scope_regions: out.scope_regions,
            directive_targets: &mut scratch.directive_targets,
            branch_aliases: &mut scratch.branch_aliases,
            invalidated_qual: &mut scratch.invalidated_qual,
            invalidated_scope_qual: &mut scratch.invalidated_scope_qual,
            module_prefixes: out.module_prefixes,
            import_prefixes: out.import_prefixes,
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
            expr_queue: ExprQueue::new(),
            read_buf: Vec::new(),
            body_cursor: DeferredCursor(0),
            expr_cursor: DeferredCursor(0),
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
                visitor.push_stmts(&mod_body.body);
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
    let finalize_target = FinalizeTarget {
        scratch: FinalizeScratch {
            targets: &mut scratch.targets,
            chain: &mut scratch.chain,
            decl_bids: &mut scratch.decl_bids,
            deletion_bid: &mut scratch.deletion_bid,
            region_stack: &mut scratch.region_stack,
        },
        out: FinalizeOut {
            scope_depths: out.scope_depths,
            scope_regions,
            symbols: out.symbols,
            additional_decls: out.additional_decls,
            site_reads: out.site_reads,
            site_value_reads: out.site_value_reads,
            binding_nodes: out.binding_nodes,
            occurrences_map: out.occurrences,
            qual_head_bloom: out.qual_head_bloom,
        },
    };
    semantic_finalize::finalize_into(
        &arena,
        occurrences,
        directive_targets,
        branch_aliases,
        qual_head_bloom,
        finalize_target,
    )
}

impl<'ast> StmtVisitor<'ast, '_, '_> {
    /// Drain the unified statement worklist together with all deferred bodies and expressions.
    fn drain_all(&mut self) -> Result<(), ArenaHandleError> {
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
                        self.push_stmts(body);
                    }
                    StmtWork::RestoreBranch(saved) => {
                        self.driver.arena.restore_branch(saved);
                    }
                    StmtWork::DecBranchDepth => self.driver.branch_depth.0 -= 1,
                    StmtWork::ElifElse(clause) => self.step_elif_else(clause)?,
                    StmtWork::MatchCase(case) => self.step_match_case(case)?,
                    StmtWork::ExceptHandler(handler) => self.step_except_handler(handler)?,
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
                    if self.expr_cursor.0 < self.driver.deferred_exprs.len() {
                        phase = DrainPhase::Exprs;
                        continue;
                    }
                    break;
                }
                DrainPhase::Exprs => {
                    if self.step_next_deferred_expr()? == Flag::Raised {
                        continue;
                    }
                    if self.body_cursor.0 < self.driver.deferred_bodies.len() {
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
        )?;
        let cur = self.driver.arena.scope_id;
        self.driver
            .add_to_scope(cur, IdentSlice(name.as_str()), unbind)
    }

    /// Schedule the next queued deferred function body onto `self.stack` or visit the next deferred lambda.
    fn step_next_deferred_body(&mut self) -> Result<Flag, ArenaHandleError> {
        let Some(entry) = self.driver.deferred_bodies.get(self.body_cursor.0) else {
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
        self.body_cursor.0 += 1;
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
                self.push_stmts(body);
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
        let Some(entry) = self.driver.deferred_exprs.get(self.expr_cursor.0) else {
            return Ok(Flag::Lowered);
        };
        let item = DeferredExpr {
            expr: entry.expr,
            snapshot: entry.snapshot,
            origin: entry.origin,
            extra_flags: entry.extra_flags,
            scope_policy: entry.scope_policy,
        };
        self.expr_cursor.0 += 1;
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
            Stmt::Import(imp) => semantic_visit_imports::visit_import(self.driver, imp)?,
            Stmt::ImportFrom(imp) => semantic_visit_imports::visit_import_from(self.driver, imp)?,
            Stmt::Assign(asg) => {
                self.visit_expr(&asg.value)?;
                for target in &asg.targets {
                    self.visit_target(target, TargetBindingKind::Assignment)?;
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
            | Stmt::Try(_) => self.visit_control_stmt(stmt)?,
            Stmt::Delete(del) => {
                for target in &del.targets {
                    let mut walker = ExprWalker {
                        driver: self.driver,
                        queue: &mut self.expr_queue,
                    };
                    semantic_targets::visit_delete_target(&mut walker, target)?;
                }
            }
            Stmt::Global(glob) => self.visit_global_stmt(glob)?,
            Stmt::Nonlocal(nonloc) => self.visit_nonlocal_stmt(nonloc)?,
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
            self.push_dunder_class_cell(def.name.range())?;
        }
        if let Some(tp) = &def.type_params {
            let type_scope = self.driver.arena.push_scope(ArenaScopeKind::Type)?;
            self.driver.record_scope_region(tp.range(), type_scope)?;
            semantic_expr_params::bind_type_params(self.driver, tp)?;
        }
        let header_scope = self.driver.arena.scope_id;
        let ann_policy = if in_class {
            DeferredScopePolicy::MethodSkipClass
        } else {
            DeferredScopePolicy::Standard
        };
        ExprWalker {
            driver: self.driver,
            queue: &mut self.expr_queue,
        }
        .visit_param_defaults_and_annotations(
            &def.parameters,
            ann_policy,
            enclosing_scope,
        )?;
        if let Some(ret) = &def.returns {
            if header_scope != enclosing_scope {
                self.driver.record_scope_region(ret.range(), header_scope)?;
            }
            ExprWalker {
                driver: self.driver,
                queue: &mut self.expr_queue,
            }
            .visit_annotation(ret, ann_policy)?;
        }
        if in_class && !has_type_params {
            self.push_dunder_class_cell(def.name.range())?;
        }
        let fn_scope = self.driver.arena.push_scope(ArenaScopeKind::Function)?;
        self.driver.arena.collect_globals_from_body(&def.body)?;
        semantic_expr_params::bind_parameters(self.driver, &def.parameters, header_scope)?;
        self.record_body_scope_region(&def.body, fn_scope)?;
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
            let type_scope = self.driver.arena.push_scope(ArenaScopeKind::Type)?;
            self.driver.record_scope_region(tp.range(), type_scope)?;
            semantic_expr_params::bind_type_params(self.driver, tp)?;
        }
        if let Some(args) = &cls.arguments {
            if cls.type_params.is_some() {
                let type_scope = self.driver.arena.scope_id;
                self.driver.record_scope_region(args.range(), type_scope)?;
            }
            ExprWalker {
                driver: self.driver,
                queue: &mut self.expr_queue,
            }
            .visit_arguments(args)?;
        }
        let cls_scope = self.driver.arena.push_scope(ArenaScopeKind::Class)?;
        self.driver.arena.collect_globals_from_body(&cls.body)?;
        self.record_body_scope_region(&cls.body, cls_scope)?;
        self.stack
            .push(StmtWork::FinishClassDef(cls, enclosing_scope));
        self.push_stmts(&cls.body);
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
        let type_scope = self.driver.arena.push_scope(ArenaScopeKind::Type)?;
        if let Some(tp) = &alias.type_params {
            self.driver.record_scope_region(tp.range(), type_scope)?;
            semantic_expr_params::bind_type_params(self.driver, tp)?;
        }
        self.driver
            .record_scope_region(alias.value.range(), type_scope)?;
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
        ExprWalker {
            driver: self.driver,
            queue: &mut self.expr_queue,
        }
        .visit_annotation(&ann.annotation, DeferredScopePolicy::Standard)?;
        if let Some(value) = &ann.value {
            self.visit_expr(value)?;
            self.visit_target(&ann.target, TargetBindingKind::Assignment)?;
        } else if let Expr::Name(name) = ann.target.as_ref() {
            let ident = IdentSlice(name.id.as_str());
            let scope = self.driver.arena.scope_id;
            if let OptBinding::Some(existing) = self.driver.arena.scope_get(scope, ident)?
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
                    ident,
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
            self.visit_target(&ann.target, TargetBindingKind::Annotation)?;
        }
        Ok(())
    }

    /// Visit `target op= value`.
    fn visit_aug_assign(&mut self, aug: &'ast StmtAugAssign) -> Result<(), ArenaHandleError> {
        self.visit_expr(&aug.value)?;
        if let Expr::Name(name) = aug.target.as_ref() {
            let ident = IdentSlice(name.id.as_str());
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
                            self.driver
                                .directive_in_scope(self.driver.arena.scope_id, ident)?,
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
                )?;
                self.driver.add_to_scope(scope, ident, new_bid)?;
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
            self.visit_target(&aug.target, TargetBindingKind::Assignment)?;
        }
        Ok(())
    }
}
