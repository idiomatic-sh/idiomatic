//! Thin statement/scope AST driver populating [`SemanticArena`] and finalizing into [`PySemantic`].

mod control;
mod imports;

use super::super::constants::DUNDER_CLASS;
use super::super::types::{IdentSlice, StringAnnotations};
use super::semantic::PySemantic;
use super::semantic_arena::{NonlocalLookup, OptIdent};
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
    StmtGlobal, StmtNonlocal, StmtTypeAlias,
};
use ruff_python_semantic::{BindingFlags, ScopeId, SemanticModelFlags};
use ruff_text_size::{Ranged as _, TextRange};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;

/// Run the unified semantic driver over `module` and finalize directly into `out`.
pub(super) fn run_into(
    module: &Mod,
    source_type: PySourceType,
    target_version: PythonVersion,
    annotations: &StringAnnotations,
    scratch: &mut SemanticScratch,
    out: &mut PySemantic,
) -> Result<(), ArenaHandleError> {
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
    match module {
        Mod::Module(mod_body) => {
            if symtable_decls::module_has_future_annotations(&mod_body.body) == Flag::Raised {
                driver
                    .arena
                    .flags
                    .insert(SemanticModelFlags::FUTURE_ANNOTATIONS);
            }
            driver.arena.collect_globals_from_body(&mod_body.body)?;
            visit_body(&mut driver, &mod_body.body)?;
        }
        Mod::Expression(expr_mod) => semantic_expr::visit_expr(&mut driver, &expr_mod.body)?,
    }
    drain_deferred(&mut driver)?;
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

/// Drain all queued deferred function/lambda bodies using a single reusable read buffer.
fn drain_deferred_bodies<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    cursor: &mut usize,
    read_buf: &mut Vec<FunctionRead<'ast>>,
) -> Result<(), ArenaHandleError> {
    while let Some(entry) = driver.deferred_bodies.get(*cursor) {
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
        *cursor += 1;
        read_buf.clear();
        driver.function_reads.push(core::mem::take(read_buf));
        match item {
            DeferredBody::Function {
                body,
                snapshot,
                origin,
            } => {
                driver.arena.restore(snapshot);
                driver.origin = origin;
                driver.deferred_policy = DeferredScopePolicy::Standard;
                visit_body(driver, body)?;
            }
            DeferredBody::Lambda {
                body,
                snapshot,
                origin,
            } => {
                driver.arena.restore(snapshot);
                driver.origin = origin;
                driver.deferred_policy = DeferredScopePolicy::Standard;
                semantic_expr::visit_expr(driver, body)?;
            }
        }
        *read_buf = driver.function_reads.pop().unwrap_or_default();
        driver.apply_local_hoist_fixup(driver.arena.scope_id, read_buf)?;
    }
    Ok(())
}

/// Drain all queued deferred annotation and type-alias expressions.
fn drain_deferred_exprs(
    driver: &mut SemanticDriver<'_, '_>,
    expr_cursor: &mut usize,
) -> Result<(), ArenaHandleError> {
    while let Some(entry) = driver.deferred_exprs.get(*expr_cursor) {
        let item = DeferredExpr {
            expr: entry.expr,
            snapshot: entry.snapshot,
            origin: entry.origin,
            extra_flags: entry.extra_flags,
            scope_policy: entry.scope_policy,
        };
        *expr_cursor += 1;
        driver.arena.restore(item.snapshot);
        driver.arena.flags.insert(item.extra_flags);
        driver.origin = item.origin;
        driver.deferred_policy = item.scope_policy;
        semantic_expr::visit_expr(driver, item.expr)?;
        driver.deferred_policy = DeferredScopePolicy::Standard;
    }
    Ok(())
}

/// Drain all queued deferred function/lambda bodies, annotations, and type aliases to a fixpoint.
fn drain_deferred(driver: &mut SemanticDriver<'_, '_>) -> Result<(), ArenaHandleError> {
    let mut cursor = 0_usize;
    let mut expr_cursor = 0_usize;
    let mut read_buf = Vec::new();
    while cursor < driver.deferred_bodies.len() || expr_cursor < driver.deferred_exprs.len() {
        drain_deferred_bodies(driver, &mut cursor, &mut read_buf)?;
        drain_deferred_exprs(driver, &mut expr_cursor)?;
    }
    Ok(())
}

/// Explicit heap worklist item driving iterative statement and class-body traversal.
pub(super) enum StmtWork<'ast> {
    /// Visit one Python statement.
    Stmt(&'ast Stmt),
    /// Pop class (and optional PEP 695 type-param) scopes and bind the class definition in `enclosing_scope`.
    FinishClassDef(&'ast StmtClassDef, ScopeId),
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

/// Queue a slice of statements onto `stack` in reverse LIFO order.
pub(super) fn push_stmts<'ast>(stmts: &'ast [Stmt], stack: &mut Vec<StmtWork<'ast>>) {
    stack.extend(stmts.iter().rev().map(StmtWork::Stmt));
}

/// Visit a slice of statements iteratively with zero native-stack recursion.
pub(super) fn visit_body<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    stmts: &'ast [Stmt],
) -> Result<(), ArenaHandleError> {
    if stmts.is_empty() {
        return Ok(());
    }
    let mut stack = Vec::with_capacity(stmts.len());
    push_stmts(stmts, &mut stack);
    while let Some(work) = stack.pop() {
        match work {
            StmtWork::Stmt(stmt) => visit_stmt(driver, stmt, &mut stack)?,
            StmtWork::FinishClassDef(cls, enclosing_scope) => {
                driver.arena.pop_scope()?;
                if cls.type_params.is_some() {
                    driver.arena.pop_scope()?;
                }
                driver.bind_in_scope(
                    enclosing_scope,
                    IdentSlice(cls.name.as_str()),
                    cls.name.range(),
                    ArenaBindingKind::ClassDefinition,
                    BindingFlags::empty(),
                    OccSite {
                        range: cls.range(),
                        kind: RuffNodeKind::StmtClassDef,
                    },
                )?;
            }
            StmtWork::BranchBody(body) => {
                let saved = driver.arena.push_branch();
                stack.push(StmtWork::RestoreBranch(saved));
                push_stmts(body, &mut stack);
            }
            StmtWork::RestoreBranch(saved) => driver.arena.restore_branch(saved),
            StmtWork::DecBranchDepth => driver.branch_depth.0 -= 1,
            StmtWork::ElifElse(clause) => control::step_elif_else(driver, clause, &mut stack)?,
            StmtWork::MatchCase(case) => control::step_match_case(driver, case, &mut stack)?,
            StmtWork::ExceptHandler(handler) => {
                control::step_except_handler(driver, handler, &mut stack)?;
            }
            StmtWork::UnbindExcept(name, restored) => {
                let unbind = driver.arena.push_binding(
                    name.range(),
                    ArenaBindingKind::UnboundException(restored),
                    BindingFlags::empty(),
                    QualPrefix::NONE,
                    OptIdent::None,
                    OptIdent::None,
                );
                let cur = driver.arena.scope_id;
                driver.add_to_scope(cur, IdentSlice(name.as_str()), unbind)?;
            }
        }
    }
    Ok(())
}

/// Visit one Python statement and queue any nested statement work onto `stack`.
fn visit_stmt<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    stmt: &'ast Stmt,
    stack: &mut Vec<StmtWork<'ast>>,
) -> Result<(), ArenaHandleError> {
    match stmt {
        Stmt::FunctionDef(def) => visit_function_def(driver, def)?,
        Stmt::ClassDef(cls) => visit_class_def(driver, cls, stack)?,
        Stmt::Import(imp) => imports::visit_import(driver, imp)?,
        Stmt::ImportFrom(imp) => imports::visit_import_from(driver, imp)?,
        Stmt::Assign(asg) => {
            semantic_expr::visit_expr(driver, &asg.value)?;
            for target in &asg.targets {
                semantic_expr::visit_target(
                    driver,
                    target,
                    semantic_expr::TargetBindingKind::Assignment,
                )?;
            }
        }
        Stmt::AnnAssign(ann) => visit_ann_assign(driver, ann)?,
        Stmt::AugAssign(aug) => visit_aug_assign(driver, aug)?,
        Stmt::TypeAlias(alias) => visit_type_alias(driver, alias)?,
        Stmt::For(_)
        | Stmt::While(_)
        | Stmt::If(_)
        | Stmt::With(_)
        | Stmt::Match(_)
        | Stmt::Try(_) => control::visit_control_stmt(driver, stmt, stack)?,
        Stmt::Delete(del) => {
            for target in &del.targets {
                semantic_targets::visit_delete_target(driver, target)?;
            }
        }
        Stmt::Global(glob) => visit_global_stmt(driver, glob)?,
        Stmt::Nonlocal(nonloc) => visit_nonlocal_stmt(driver, nonloc)?,
        Stmt::Return(ret) => {
            if let Some(val) = &ret.value {
                semantic_expr::visit_expr(driver, val)?;
            }
        }
        Stmt::Raise(raise) => {
            if let Some(exc) = &raise.exc {
                semantic_expr::visit_expr(driver, exc)?;
            }
            if let Some(cause) = &raise.cause {
                semantic_expr::visit_expr(driver, cause)?;
            }
        }
        Stmt::Assert(stmt_assert) => {
            semantic_expr::visit_expr(driver, &stmt_assert.test)?;
            if let Some(msg) = &stmt_assert.msg {
                semantic_expr::visit_expr(driver, msg)?;
            }
        }
        Stmt::Expr(expr_stmt) => semantic_expr::visit_expr(driver, &expr_stmt.value)?,
        Stmt::Pass(_) | Stmt::Break(_) | Stmt::Continue(_) | Stmt::IpyEscapeCommand(_) => {}
    }
    Ok(())
}

/// Visit `global a, b`.
fn visit_global_stmt<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    glob: &'ast StmtGlobal,
) -> Result<(), ArenaHandleError> {
    let cur_scope = driver.arena.scope_id;
    for name in &glob.names {
        let real_target = driver.arena.scope_get(ScopeId::global(), name.as_str())?;
        let qual_prefix = match real_target {
            OptBinding::Some(id) => driver.arena.binding(id)?.qual_prefix,
            OptBinding::None => QualPrefix::NONE,
        };
        let bid = driver.arena.push_binding(
            name.range(),
            ArenaBindingKind::Global(real_target),
            BindingFlags::GLOBAL,
            qual_prefix,
            OptIdent::None,
            OptIdent::None,
        );
        if !cur_scope.is_global() {
            driver.add_to_scope(cur_scope, IdentSlice(name.as_str()), bid)?;
        }
        let resolution = match real_target {
            OptBinding::Some(id) => OccResolution::Binding(id),
            OptBinding::None => OccResolution::ExternalGlobal,
        };
        driver.put_occ(
            semantic_types::target(driver.origin, name.range(), RuffNodeKind::Identifier),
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
fn visit_nonlocal_stmt<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    nonloc: &'ast StmtNonlocal,
) -> Result<(), ArenaHandleError> {
    let cur_scope = driver.arena.scope_id;
    for name in &nonloc.names {
        let resolution = match driver.arena.nonlocal(name.as_str())? {
            NonlocalLookup::Found(outer_bid) => {
                driver.arena.add_ref_load(outer_bid)?;
                let qual_prefix = driver.arena.binding(outer_bid)?.qual_prefix;
                let bid = driver.arena.push_binding(
                    name.range(),
                    ArenaBindingKind::Nonlocal(outer_bid),
                    BindingFlags::NONLOCAL,
                    qual_prefix,
                    OptIdent::None,
                    OptIdent::None,
                );
                driver.add_to_scope(cur_scope, IdentSlice(name.as_str()), bid)?;
                OccResolution::Binding(outer_bid)
            }
            NonlocalLookup::Absent => OccResolution::Unbound,
        };
        driver.put_occ(
            semantic_types::target(driver.origin, name.range(), RuffNodeKind::Identifier),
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

/// Record contiguous scope-span region for a non-empty statement slice.
#[inline]
fn record_body_scope_region(driver: &mut SemanticDriver<'_, '_>, body: &[Stmt], scope_id: ScopeId) {
    if let (Some(first), Some(last)) = (body.first(), body.last()) {
        driver.record_scope_region(TextRange::new(first.start(), last.end()), scope_id);
    }
}

/// Push the implicit `DunderClassCell` closure scope and bind `__class__` inside it.
fn push_dunder_class_cell(
    driver: &mut SemanticDriver<'_, '_>,
    range: TextRange,
) -> Result<(), ArenaHandleError> {
    let cell_scope = driver.arena.push_scope(ArenaScopeKind::DunderClassCell);
    let cell_bid = driver.arena.push_binding(
        range,
        ArenaBindingKind::DunderClassCell,
        BindingFlags::empty(),
        QualPrefix::NONE,
        OptIdent::None,
        OptIdent::None,
    );
    driver.add_to_scope(cell_scope, IdentSlice(DUNDER_CLASS), cell_bid)
}

/// Visit `def` / `async def` with enclosing defaults, type params, `__class__` cell, and deferred body.
fn visit_function_def<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    def: &'ast StmtFunctionDef,
) -> Result<(), ArenaHandleError> {
    for dec in &def.decorator_list {
        semantic_expr::visit_expr(driver, &dec.expression)?;
    }
    let enclosing_scope = driver.arena.scope_id;
    let in_class = driver.arena.scope_kind(enclosing_scope)? == ArenaScopeKind::Class;
    let has_type_params = def.type_params.is_some();
    if in_class && has_type_params {
        push_dunder_class_cell(driver, def.name.range())?;
    }
    if let Some(tp) = &def.type_params {
        let type_scope = driver.arena.push_scope(ArenaScopeKind::Type);
        driver.record_scope_region(tp.range(), type_scope);
        semantic_expr::bind_type_params(driver, tp)?;
    }
    let header_scope = driver.arena.scope_id;
    let ann_policy = if in_class {
        DeferredScopePolicy::MethodSkipClass
    } else {
        DeferredScopePolicy::Standard
    };
    semantic_expr::visit_param_defaults_and_annotations(
        driver,
        &def.parameters,
        ann_policy,
        enclosing_scope,
    )?;
    if let Some(ret) = &def.returns {
        if header_scope != enclosing_scope {
            driver.record_scope_region(ret.range(), header_scope);
        }
        semantic_expr::visit_annotation(driver, ret, ann_policy)?;
    }
    if in_class && !has_type_params {
        push_dunder_class_cell(driver, def.name.range())?;
    }
    let fn_scope = driver.arena.push_scope(ArenaScopeKind::Function);
    driver.arena.collect_globals_from_body(&def.body)?;
    semantic_expr::bind_parameters(driver, &def.parameters, header_scope)?;
    record_body_scope_region(driver, &def.body, fn_scope);
    driver.deferred_bodies.push(DeferredBody::Function {
        body: &def.body,
        snapshot: driver.arena.snapshot(),
        origin: driver.origin,
    });
    driver.arena.pop_scope()?;
    if in_class && !has_type_params {
        driver.arena.pop_scope()?;
    }
    if has_type_params {
        driver.arena.pop_scope()?;
    }
    if in_class && has_type_params {
        driver.arena.pop_scope()?;
    }
    driver.bind_in_scope(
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
fn visit_class_def<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    cls: &'ast StmtClassDef,
    stack: &mut Vec<StmtWork<'ast>>,
) -> Result<(), ArenaHandleError> {
    for dec in &cls.decorator_list {
        semantic_expr::visit_expr(driver, &dec.expression)?;
    }
    let enclosing_scope = driver.arena.scope_id;
    if let Some(tp) = &cls.type_params {
        let type_scope = driver.arena.push_scope(ArenaScopeKind::Type);
        driver.record_scope_region(tp.range(), type_scope);
        semantic_expr::bind_type_params(driver, tp)?;
    }
    if let Some(args) = &cls.arguments {
        if cls.type_params.is_some() {
            let type_scope = driver.arena.scope_id;
            driver.record_scope_region(args.range(), type_scope);
        }
        semantic_expr::visit_arguments(driver, args)?;
    }
    let cls_scope = driver.arena.push_scope(ArenaScopeKind::Class);
    driver.arena.collect_globals_from_body(&cls.body)?;
    record_body_scope_region(driver, &cls.body, cls_scope);
    stack.push(StmtWork::FinishClassDef(cls, enclosing_scope));
    push_stmts(&cls.body, stack);
    Ok(())
}

/// Visit `type Name[T] = expr` with PEP 695 deferred value resolution.
fn visit_type_alias<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    alias: &'ast StmtTypeAlias,
) -> Result<(), ArenaHandleError> {
    let enclosing_scope = driver.arena.scope_id;
    if let Expr::Name(name) = alias.name.as_ref() {
        driver.bind_in_scope(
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
    let type_scope = driver.arena.push_scope(ArenaScopeKind::Type);
    if let Some(tp) = &alias.type_params {
        driver.record_scope_region(tp.range(), type_scope);
        semantic_expr::bind_type_params(driver, tp)?;
    }
    driver.record_scope_region(alias.value.range(), type_scope);
    driver.deferred_exprs.push(DeferredExpr {
        expr: &alias.value,
        snapshot: driver.arena.snapshot(),
        origin: driver.origin,
        extra_flags: SemanticModelFlags::DEFERRED_TYPE_ALIAS,
        scope_policy: DeferredScopePolicy::Standard,
    });
    driver.arena.pop_scope()
}

/// Visit `x: T` or `x: T = value`.
fn visit_ann_assign<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    ann: &'ast StmtAnnAssign,
) -> Result<(), ArenaHandleError> {
    semantic_expr::visit_annotation(driver, &ann.annotation, DeferredScopePolicy::Standard)?;
    if let Some(value) = &ann.value {
        semantic_expr::visit_expr(driver, value)?;
        semantic_expr::visit_target(
            driver,
            &ann.target,
            semantic_expr::TargetBindingKind::Assignment,
        )?;
    } else if let Expr::Name(name) = ann.target.as_ref() {
        let scope = driver.arena.scope_id;
        if let OptBinding::Some(existing) = driver.arena.scope_get(scope, name.id.as_str())?
            && !matches!(
                driver.arena.binding(existing)?.kind,
                ArenaBindingKind::Deletion | ArenaBindingKind::UnboundException(_)
            )
        {
            let access = if matches!(
                driver.arena.binding(existing)?.kind,
                ArenaBindingKind::Annotation
            ) {
                BindingAccess::Declaration
            } else {
                BindingAccess::Write
            };
            driver.put_occ(
                semantic_types::target(driver.origin, name.range(), RuffNodeKind::ExprName),
                RecordedOcc {
                    resolution: OccResolution::Binding(existing),
                    access,
                    use_site_reads: Flag::Lowered,
                    qual_eligible: Flag::Raised,
                },
            );
        } else {
            driver.bind_in_scope(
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
        semantic_expr::visit_target(
            driver,
            &ann.target,
            semantic_expr::TargetBindingKind::Annotation,
        )?;
    }
    Ok(())
}

/// Visit `target op= value`.
fn visit_aug_assign<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    aug: &'ast StmtAugAssign,
) -> Result<(), ArenaHandleError> {
    semantic_expr::visit_expr(driver, &aug.value)?;
    if let Expr::Name(name) = aug.target.as_ref() {
        let read_res = driver.resolve_name_load(name)?;
        let occ_target =
            semantic_types::target(driver.origin, name.range(), RuffNodeKind::ExprName);
        let in_function = matches!(
            driver.arena.current_scope_kind()?,
            ArenaScopeKind::Function | ArenaScopeKind::Lambda
        );
        let same_or_directive = match read_res {
            OccResolution::Binding(bid)
                if driver.arena.binding(bid)?.scope == driver.arena.scope_id
                    || !matches!(
                        driver.directive_in_scope(
                            driver.arena.scope_id,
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
            driver.arena.add_extra_write(bid)?;
            driver.invalidate_qual(driver.arena.scope_id, bid)?;
            driver.put_occ(
                occ_target,
                RecordedOcc {
                    resolution: OccResolution::Binding(bid),
                    access: BindingAccess::ReadWrite,
                    use_site_reads: Flag::Lowered,
                    qual_eligible: Flag::Lowered,
                },
            );
        } else {
            let scope = driver.arena.scope_id;
            let new_bid = driver.arena.push_binding(
                name.range(),
                ArenaBindingKind::Assignment,
                BindingFlags::empty(),
                QualPrefix::NONE,
                OptIdent::None,
                OptIdent::None,
            );
            driver.add_to_scope(scope, IdentSlice(name.id.as_str()), new_bid)?;
            driver.set_binding_node(new_bid, occ_target)?;
            let resolution = if in_function {
                OccResolution::Binding(new_bid)
            } else {
                read_res
            };
            driver.put_occ(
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
        semantic_expr::visit_target(
            driver,
            &aug.target,
            semantic_expr::TargetBindingKind::Assignment,
        )?;
    }
    Ok(())
}
