//! Thin statement/scope AST driver populating `ruff_python_semantic::SemanticModel`.

use super::super::constants::{DUNDER_CLASS, FUTURE_MODULE, WILDCARD_IMPORT};
use super::super::types::{IdentSlice, SourceMode, StringAnnotations};
use super::semantic_driver::SemanticDriver;
use super::semantic_expr;
use super::semantic_targets;
use super::semantic_types::{
    self, BindingIdx, DeferredBody, DeferredExpr, DeferredScopePolicy, DirectiveLookup,
    DriverOutput, OccResolution, RecordedOcc,
};
use super::symtable_decls;
use ruff_python_ast::helpers as ast_helpers;
use ruff_python_ast::name::QualifiedName;
use ruff_python_ast::{
    ExceptHandler, Expr, ExprContext, Mod, PythonVersion, Stmt, StmtAnnAssign, StmtAugAssign,
    StmtClassDef, StmtFunctionDef, StmtGlobal, StmtImport, StmtImportFrom, StmtNonlocal, StmtTry,
    StmtTypeAlias,
};
use ruff_python_semantic::{
    BindingFlags, BindingKind, FromImport, Globals, Import, ScopeKind, SemanticModelFlags,
    StarImport, SubmoduleImport,
};
use ruff_text_size::Ranged as _;
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;

/// Run the unified semantic driver over `module` and return all raw arenas and tables.
pub(super) fn run<'ast>(
    module: &'ast Mod,
    source_mode: SourceMode,
    target_version: PythonVersion,
    annotations: &'ast StringAnnotations,
) -> DriverOutput<'ast> {
    let mut driver = SemanticDriver::new(module, source_mode, target_version, annotations);
    match module {
        Mod::Module(mod_body) => {
            if symtable_decls::module_has_future_annotations(&mod_body.body) == Flag::Raised {
                driver
                    .semantic
                    .flags
                    .insert(SemanticModelFlags::FUTURE_ANNOTATIONS);
            }
            if let Some(globals) = Globals::from_body(&mod_body.body) {
                driver.semantic.set_globals(globals);
            }
            visit_body(&mut driver, &mod_body.body);
        }
        Mod::Expression(expr_mod) => semantic_expr::visit_expr(&mut driver, &expr_mod.body),
    }
    drain_deferred(&mut driver);
    driver.into_output()
}

/// Drain all queued deferred function/lambda bodies, annotations, and type aliases to a fixpoint.
fn drain_deferred(driver: &mut SemanticDriver<'_>) {
    let mut cursor = 0_usize;
    let mut expr_cursor = 0_usize;
    while cursor < driver.deferred_bodies.len() || expr_cursor < driver.deferred_exprs.len() {
        while let Some(entry) = driver.deferred_bodies.get(cursor) {
            let item = match entry {
                DeferredBody::Function { body, snapshot, origin } => DeferredBody::Function {
                    body,
                    snapshot: *snapshot,
                    origin: *origin,
                },
                DeferredBody::Lambda { body, snapshot, origin } => DeferredBody::Lambda {
                    body,
                    snapshot: *snapshot,
                    origin: *origin,
                },
            };
            cursor += 1;
            match item {
                DeferredBody::Function { body, snapshot, origin } => {
                    driver.semantic.restore(snapshot);
                    driver.origin = origin;
                    driver.deferred_policy = DeferredScopePolicy::Standard;
                    driver.function_reads.push(Vec::new());
                    visit_body(driver, body);
                    let reads = driver.function_reads.pop().unwrap_or_default();
                    driver.apply_local_hoist_fixup(driver.semantic.scope_id, reads);
                }
                DeferredBody::Lambda { body, snapshot, origin } => {
                    driver.semantic.restore(snapshot);
                    driver.origin = origin;
                    driver.deferred_policy = DeferredScopePolicy::Standard;
                    driver.function_reads.push(Vec::new());
                    semantic_expr::visit_expr(driver, body);
                    let reads = driver.function_reads.pop().unwrap_or_default();
                    driver.apply_local_hoist_fixup(driver.semantic.scope_id, reads);
                }
            }
        }
        while let Some(entry) = driver.deferred_exprs.get(expr_cursor) {
            let item = DeferredExpr {
                expr: entry.expr,
                snapshot: entry.snapshot,
                origin: entry.origin,
                extra_flags: entry.extra_flags,
                scope_policy: entry.scope_policy,
            };
            expr_cursor += 1;
            driver.semantic.restore(item.snapshot);
            driver.semantic.flags.insert(item.extra_flags);
            driver.origin = item.origin;
            driver.deferred_policy = item.scope_policy;
            semantic_expr::visit_expr(driver, item.expr);
            driver.deferred_policy = DeferredScopePolicy::Standard;
        }
    }
}

/// Visit a slice of statements sequentially.
fn visit_body<'ast>(driver: &mut SemanticDriver<'ast>, stmts: &'ast [Stmt]) {
    for stmt in stmts {
        visit_stmt(driver, stmt);
    }
}

/// Visit branching and structured control-flow statements (`for`, `while`, `if`, `with`, `match`, `try`).
fn visit_control_stmt<'ast>(driver: &mut SemanticDriver<'ast>, stmt: &'ast Stmt) {
    match stmt {
        Stmt::For(stmt_for) => {
            semantic_expr::visit_expr(driver, &stmt_for.iter);
            driver.branch_depth.0 += 1;
            driver.enter_branch();
            semantic_expr::visit_target(driver, &stmt_for.target, BindingKind::LoopVar);
            visit_body(driver, &stmt_for.body);
            driver.semantic.pop_branch();
            if !stmt_for.orelse.is_empty() {
                driver.enter_branch();
                visit_body(driver, &stmt_for.orelse);
                driver.semantic.pop_branch();
            }
            driver.branch_depth.0 -= 1;
        }
        Stmt::While(stmt_while) => {
            semantic_expr::visit_expr(driver, &stmt_while.test);
            driver.branch_depth.0 += 1;
            driver.enter_branch();
            visit_body(driver, &stmt_while.body);
            driver.semantic.pop_branch();
            if !stmt_while.orelse.is_empty() {
                driver.enter_branch();
                visit_body(driver, &stmt_while.orelse);
                driver.semantic.pop_branch();
            }
            driver.branch_depth.0 -= 1;
        }
        Stmt::If(stmt_if) => {
            semantic_expr::visit_expr(driver, &stmt_if.test);
            driver.branch_depth.0 += 1;
            driver.enter_branch();
            visit_body(driver, &stmt_if.body);
            driver.semantic.pop_branch();
            for clause in &stmt_if.elif_else_clauses {
                if let Some(test) = &clause.test {
                    semantic_expr::visit_expr(driver, test);
                }
                driver.enter_branch();
                visit_body(driver, &clause.body);
                driver.semantic.pop_branch();
            }
            driver.branch_depth.0 -= 1;
        }
        Stmt::With(stmt_with) => {
            for item in &stmt_with.items {
                semantic_expr::visit_expr(driver, &item.context_expr);
                if let Some(vars) = &item.optional_vars {
                    semantic_expr::visit_target(driver, vars, BindingKind::WithItemVar);
                }
            }
            visit_body(driver, &stmt_with.body);
        }
        Stmt::Match(stmt_match) => {
            semantic_expr::visit_expr(driver, &stmt_match.subject);
            driver.branch_depth.0 += 1;
            for case in &stmt_match.cases {
                driver.enter_branch();
                semantic_targets::visit_pattern(driver, &case.pattern);
                if let Some(guard) = &case.guard {
                    semantic_expr::visit_expr(driver, guard);
                }
                visit_body(driver, &case.body);
                driver.semantic.pop_branch();
            }
            driver.branch_depth.0 -= 1;
        }
        Stmt::Try(stmt_try) => visit_try(driver, stmt_try),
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
}

/// Visit one Python statement.
fn visit_stmt<'ast>(driver: &mut SemanticDriver<'ast>, stmt: &'ast Stmt) {
    driver.record_scope(stmt.range());
    driver.semantic.push_node(stmt);
    match stmt {
        Stmt::FunctionDef(def) => visit_function_def(driver, def),
        Stmt::ClassDef(cls) => visit_class_def(driver, cls),
        Stmt::Import(imp) => visit_import(driver, imp),
        Stmt::ImportFrom(imp) => visit_import_from(driver, imp),
        Stmt::Assign(asg) => {
            semantic_expr::visit_expr(driver, &asg.value);
            for target in &asg.targets {
                semantic_expr::visit_target(driver, target, BindingKind::Assignment);
                if let Expr::Name(name) = target {
                    driver.record_init_for_name(IdentSlice(name.id.as_str()), &asg.value);
                }
            }
        }
        Stmt::AnnAssign(ann) => visit_ann_assign(driver, ann),
        Stmt::AugAssign(aug) => visit_aug_assign(driver, aug),
        Stmt::TypeAlias(alias) => visit_type_alias(driver, alias),
        Stmt::For(_)
        | Stmt::While(_)
        | Stmt::If(_)
        | Stmt::With(_)
        | Stmt::Match(_)
        | Stmt::Try(_) => visit_control_stmt(driver, stmt),
        Stmt::Delete(del) => {
            for target in &del.targets {
                semantic_targets::visit_delete_target(driver, target);
            }
        }
        Stmt::Global(glob) => visit_global_stmt(driver, glob),
        Stmt::Nonlocal(nonloc) => visit_nonlocal_stmt(driver, nonloc),
        Stmt::Return(ret) => {
            if let Some(val) = &ret.value {
                semantic_expr::visit_expr(driver, val);
            }
        }
        Stmt::Raise(raise) => {
            if let Some(exc) = &raise.exc {
                semantic_expr::visit_expr(driver, exc);
            }
            if let Some(cause) = &raise.cause {
                semantic_expr::visit_expr(driver, cause);
            }
        }
        Stmt::Assert(stmt_assert) => {
            semantic_expr::visit_expr(driver, &stmt_assert.test);
            if let Some(msg) = &stmt_assert.msg {
                semantic_expr::visit_expr(driver, msg);
            }
        }
        Stmt::Expr(expr_stmt) => semantic_expr::visit_expr(driver, &expr_stmt.value),
        Stmt::Pass(_) | Stmt::Break(_) | Stmt::Continue(_) | Stmt::IpyEscapeCommand(_) => {}
    }
    driver.semantic.pop_node();
}

/// Visit `global a, b`.
fn visit_global_stmt<'ast>(driver: &mut SemanticDriver<'ast>, glob: &'ast StmtGlobal) {
    let cur_scope = driver.semantic.scope_id;
    for name in &glob.names {
        driver.record_scope(name.range());
        let target = if cur_scope.is_global() {
            driver.semantic.global_scope().get(name.as_str())
        } else {
            driver.semantic.global_binding(name.as_str())
        };
        let real_target = target.filter(|&id| !driver.semantic.binding(id).kind.is_builtin());
        let bid = driver.semantic.push_binding(
            name.as_str(),
            name.range(),
            BindingKind::Global(real_target),
            BindingFlags::GLOBAL,
        );
        if !cur_scope.is_global() {
            driver.add_to_scope(cur_scope, IdentSlice(name.as_str()), bid);
        }
        let resolution = match real_target {
            Some(id) => OccResolution::Binding(id),
            None => OccResolution::ExternalGlobal,
        };
        driver.put_occ(
            semantic_types::scoped_span(driver.origin, name.range()),
            RecordedOcc {
                resolution,
                access: BindingAccess::Declaration,
                use_site_reads: Flag::Lowered,
            },
        );
    }
}

/// Visit `nonlocal a, b`.
fn visit_nonlocal_stmt<'ast>(driver: &mut SemanticDriver<'ast>, nonloc: &'ast StmtNonlocal) {
    let cur_scope = driver.semantic.scope_id;
    for name in &nonloc.names {
        driver.record_scope(name.range());
        let resolution = if let Some((outer_scope, outer_bid)) =
            driver.semantic.nonlocal(name.as_str())
        {
            driver
                .semantic
                .add_local_reference(outer_bid, ExprContext::Load, name.range());
            let bid = driver.semantic.push_binding(
                name.as_str(),
                name.range(),
                BindingKind::Nonlocal(outer_bid, outer_scope),
                BindingFlags::NONLOCAL,
            );
            driver.add_to_scope(cur_scope, IdentSlice(name.as_str()), bid);
            OccResolution::Binding(outer_bid)
        } else {
            OccResolution::Unbound
        };
        driver.put_occ(
            semantic_types::scoped_span(driver.origin, name.range()),
            RecordedOcc {
                resolution,
                access: BindingAccess::Declaration,
                use_site_reads: Flag::Lowered,
            },
        );
    }
}

/// Visit `def` / `async def` with enclosing defaults, type params, and deferred body.
fn visit_function_def<'ast>(driver: &mut SemanticDriver<'ast>, def: &'ast StmtFunctionDef) {
    for dec in &def.decorator_list {
        semantic_expr::visit_expr(driver, &dec.expression);
    }
    let enclosing_scope = driver.semantic.scope_id;
    let has_class_type_cell =
        driver.semantic.current_scope().kind.is_class() && def.type_params.is_some();
    if has_class_type_cell {
        driver.semantic.push_scope(ScopeKind::DunderClassCell);
        let cell_bid = driver.semantic.push_binding(
            DUNDER_CLASS,
            def.name.range(),
            BindingKind::DunderClassCell,
            BindingFlags::empty(),
        );
        let cell_scope = driver.semantic.scope_id;
        driver.add_to_scope(cell_scope, IdentSlice(DUNDER_CLASS), cell_bid);
    }
    if let Some(tp) = &def.type_params {
        driver.semantic.push_scope(ScopeKind::Type);
        semantic_expr::bind_type_params(driver, tp);
    }
    let ann_policy = if driver
        .semantic
        .scopes
        .get(enclosing_scope)
        .is_some_and(|scope| scope.kind.is_class())
    {
        DeferredScopePolicy::MethodSkipClass
    } else {
        DeferredScopePolicy::Standard
    };
    semantic_expr::visit_param_defaults_and_annotations(driver, &def.parameters, ann_policy);
    if let Some(ret) = &def.returns {
        semantic_expr::visit_annotation(driver, ret, ann_policy);
    }
    driver.semantic.push_scope(ScopeKind::Function(def));
    let fn_scope = driver.semantic.scope_id;
    if let Some(globals) = Globals::from_body(&def.body) {
        driver.semantic.set_globals(globals);
    }
    semantic_expr::bind_parameters(driver, &def.parameters);
    driver.deferred_bodies.push(DeferredBody::Function {
        body: &def.body,
        snapshot: driver.semantic.snapshot(),
        origin: driver.origin,
    });
    driver.semantic.pop_scope();
    if def.type_params.is_some() {
        driver.semantic.pop_scope();
    }
    if has_class_type_cell {
        driver.semantic.pop_scope();
    }
    driver.bind_in_scope(
        enclosing_scope,
        IdentSlice(def.name.as_str()),
        def.name.range(),
        BindingKind::FunctionDefinition(fn_scope),
        BindingFlags::empty(),
        def.range(),
    );
    driver.record_scope(def.name.range());
}

/// Visit `class` with enclosing bases/decorators, eager class body, and binding.
fn visit_class_def<'ast>(driver: &mut SemanticDriver<'ast>, cls: &'ast StmtClassDef) {
    for dec in &cls.decorator_list {
        semantic_expr::visit_expr(driver, &dec.expression);
    }
    let enclosing_scope = driver.semantic.scope_id;
    if let Some(tp) = &cls.type_params {
        driver.semantic.push_scope(ScopeKind::Type);
        semantic_expr::bind_type_params(driver, tp);
    }
    if let Some(args) = &cls.arguments {
        semantic_expr::visit_arguments(driver, args);
    }
    driver.semantic.push_scope(ScopeKind::Class(cls));
    let cls_scope = driver.semantic.scope_id;
    if let Some(globals) = Globals::from_body(&cls.body) {
        driver.semantic.set_globals(globals);
    }
    visit_body(driver, &cls.body);
    driver.semantic.pop_scope();
    if cls.type_params.is_some() {
        driver.semantic.pop_scope();
    }
    driver.bind_in_scope(
        enclosing_scope,
        IdentSlice(cls.name.as_str()),
        cls.name.range(),
        BindingKind::ClassDefinition(cls_scope),
        BindingFlags::empty(),
        cls.range(),
    );
    driver.record_scope(cls.name.range());
}

/// Visit `type Name[T] = expr` with PEP 695 deferred value resolution.
fn visit_type_alias<'ast>(driver: &mut SemanticDriver<'ast>, alias: &'ast StmtTypeAlias) {
    let enclosing_scope = driver.semantic.scope_id;
    if let Expr::Name(name) = alias.name.as_ref() {
        driver.bind_in_scope(
            enclosing_scope,
            IdentSlice(name.id.as_str()),
            name.range(),
            BindingKind::Assignment,
            BindingFlags::DEFERRED_TYPE_ALIAS,
            name.range(),
        );
    }
    driver.semantic.push_scope(ScopeKind::Type);
    if let Some(tp) = &alias.type_params {
        semantic_expr::bind_type_params(driver, tp);
    }
    driver.deferred_exprs.push(DeferredExpr {
        expr: &alias.value,
        snapshot: driver.semantic.snapshot(),
        origin: driver.origin,
        extra_flags: SemanticModelFlags::DEFERRED_TYPE_ALIAS,
        scope_policy: DeferredScopePolicy::Standard,
    });
    driver.semantic.pop_scope();
}

/// Visit `import a, b.c, d as e`.
fn visit_import<'ast>(driver: &mut SemanticDriver<'ast>, imp: &'ast StmtImport) {
    let scope = driver.semantic.scope_id;
    for alias in &imp.names {
        driver.record_scope(alias.range());
        let mut flags = BindingFlags::EXTERNAL;
        if alias.asname.is_some() {
            flags.insert(BindingFlags::ALIAS);
        }
        let (bound, kind) = if let Some(asname) = &alias.asname {
            let qname = QualifiedName::user_defined(alias.name.as_str());
            if let Some(&first) = qname.segments().first() {
                driver.semantic.add_module(first);
            }
            (
                IdentSlice(asname.as_str()),
                BindingKind::Import(Import {
                    qualified_name: Box::new(qname),
                }),
            )
        } else if let Some((top, rest)) = alias.name.as_str().split_once('.') {
            debug_assert!(!rest.is_empty(), "dotted import carries submodule");
            driver.semantic.add_module(top);
            let qname = QualifiedName::user_defined(alias.name.as_str());
            (
                IdentSlice(top),
                BindingKind::SubmoduleImport(SubmoduleImport {
                    qualified_name: Box::new(qname),
                }),
            )
        } else {
            driver.semantic.add_module(alias.name.as_str());
            let qname = QualifiedName::user_defined(alias.name.as_str());
            (
                IdentSlice(alias.name.as_str()),
                BindingKind::Import(Import {
                    qualified_name: Box::new(qname),
                }),
            )
        };
        driver.bind_in_scope(scope, bound, alias.range(), kind, flags, alias.range());
    }
}

/// Visit `from pkg import name as alias` and `from __future__ import annotations`.
fn visit_import_from<'ast>(driver: &mut SemanticDriver<'ast>, imp: &'ast StmtImportFrom) {
    let scope = driver.semantic.scope_id;
    let is_future = imp.level == 0 && imp.module.as_deref() == Some(FUTURE_MODULE);
    if let Some(module) = &imp.module
        && imp.level == 0
    {
        let top = module.as_str().split('.').next().unwrap_or(module.as_str());
        driver.semantic.add_module(top);
    }
    for alias in &imp.names {
        driver.record_scope(alias.range());
        if alias.name.as_str() == WILDCARD_IMPORT {
            driver.semantic.current_scope_mut().add_star_import(StarImport {
                level: imp.level,
                module: imp.module.as_deref(),
            });
            continue;
        }
        let bound = alias.asname.as_ref().unwrap_or(&alias.name);
        let mut flags = BindingFlags::EXTERNAL;
        if alias.asname.is_some() {
            flags.insert(BindingFlags::ALIAS);
            if bound.as_str() == alias.name.as_str() {
                flags.insert(BindingFlags::EXPLICIT_EXPORT);
            }
        }
        let kind = if is_future {
            BindingKind::FutureImport
        } else {
            let qname = ast_helpers::collect_import_from_member(
                imp.level,
                imp.module.as_deref(),
                alias.name.as_str(),
            );
            BindingKind::FromImport(FromImport {
                qualified_name: Box::new(qname),
            })
        };
        driver.bind_in_scope(
            scope,
            IdentSlice(bound.as_str()),
            alias.range(),
            kind,
            flags,
            alias.range(),
        );
    }
}

/// Visit `x: T` or `x: T = value`.
fn visit_ann_assign<'ast>(driver: &mut SemanticDriver<'ast>, ann: &'ast StmtAnnAssign) {
    semantic_expr::visit_annotation(driver, &ann.annotation, DeferredScopePolicy::Standard);
    if let Some(value) = &ann.value {
        semantic_expr::visit_expr(driver, value);
        semantic_expr::visit_target(driver, &ann.target, BindingKind::Assignment);
        if let Expr::Name(name) = ann.target.as_ref() {
            driver.record_init_for_name(IdentSlice(name.id.as_str()), value);
        }
    } else if let Expr::Name(name) = ann.target.as_ref() {
        let scope = driver.semantic.scope_id;
        let existing_opt = driver
            .semantic
            .scopes
            .get(scope)
            .and_then(|cur_scope| cur_scope.get(name.id.as_str()));
        if let Some(existing) = existing_opt
            && !matches!(
                driver.semantic.binding(existing).kind,
                BindingKind::Builtin | BindingKind::Deletion | BindingKind::UnboundException(_)
            )
        {
            let ann_bid = driver.semantic.push_binding(
                name.id.as_str(),
                name.range(),
                BindingKind::Annotation,
                BindingFlags::empty(),
            );
            driver.semantic.add_delayed_annotation(existing, ann_bid);
            driver.record_scope(name.range());
            let access =
                if matches!(driver.semantic.binding(existing).kind, BindingKind::Annotation) {
                    BindingAccess::Declaration
                } else {
                    BindingAccess::Write
                };
            driver.put_occ(
                semantic_types::scoped_span(driver.origin, name.range()),
                RecordedOcc {
                    resolution: OccResolution::Binding(existing),
                    access,
                    use_site_reads: Flag::Lowered,
                },
            );
        } else {
            driver.bind_in_scope(
                scope,
                IdentSlice(name.id.as_str()),
                name.range(),
                BindingKind::Annotation,
                BindingFlags::empty(),
                name.range(),
            );
        }
    } else {
        semantic_expr::visit_target(driver, &ann.target, BindingKind::Annotation);
    }
}

/// Visit `target op= value`.
fn visit_aug_assign<'ast>(driver: &mut SemanticDriver<'ast>, aug: &'ast StmtAugAssign) {
    semantic_expr::visit_expr(driver, &aug.value);
    if let Expr::Name(name) = aug.target.as_ref() {
        driver.record_scope(name.range());
        let read_res = driver.resolve_name_load(name);
        let occ_key = semantic_types::scoped_span(driver.origin, name.range());
        let in_function = matches!(
            driver.semantic.current_scope().kind,
            ScopeKind::Function(_) | ScopeKind::Lambda(_)
        );
        let same_or_directive = match read_res {
            OccResolution::Binding(bid)
                if !driver.semantic.binding(bid).kind.is_builtin()
                    && (driver.semantic.binding(bid).scope == driver.semantic.scope_id
                        || !matches!(
                            driver.directive_in_scope(
                                driver.semantic.scope_id,
                                IdentSlice(name.id.as_str()),
                            ),
                            DirectiveLookup::Local
                        )) =>
            {
                Some(bid)
            }
            OccResolution::Binding(_)
            | OccResolution::Builtin
            | OccResolution::ExternalGlobal
            | OccResolution::Unbound => None,
        };
        if let Some(bid) = same_or_directive {
            semantic_types::bump_vec(&mut driver.extra_writes, BindingIdx::from(bid));
            driver.put_occ(
                occ_key,
                RecordedOcc {
                    resolution: OccResolution::Binding(bid),
                    access: BindingAccess::ReadWrite,
                    use_site_reads: Flag::Lowered,
                },
            );
        } else {
            let scope = driver.semantic.scope_id;
            let new_bid = driver.semantic.push_binding(
                name.id.as_str(),
                name.range(),
                BindingKind::Assignment,
                BindingFlags::empty(),
            );
            driver.add_to_scope(scope, IdentSlice(name.id.as_str()), new_bid);
            let prev_bn = driver
                .binding_nodes
                .insert(BindingIdx::from(new_bid), occ_key);
            debug_assert!(
                prev_bn.is_none() || prev_bn.is_some(),
                "aug binding node stored",
            );
            let resolution = if in_function {
                OccResolution::Binding(new_bid)
            } else {
                read_res
            };
            driver.put_occ(
                occ_key,
                RecordedOcc {
                    resolution,
                    access: BindingAccess::ReadWrite,
                    use_site_reads: Flag::Lowered,
                },
            );
        }
    } else {
        semantic_expr::visit_target(driver, &aug.target, BindingKind::Assignment);
    }
}

/// Visit `try / except / else / finally` with Python exception-target cleanup.
fn visit_try<'ast>(driver: &mut SemanticDriver<'ast>, stmt_try: &'ast StmtTry) {
    driver.branch_depth.0 += 1;
    driver.enter_branch();
    visit_body(driver, &stmt_try.body);
    driver.semantic.pop_branch();
    for handler in &stmt_try.handlers {
        let ExceptHandler::ExceptHandler(except_handler) = handler;
        if let Some(exc_type) = &except_handler.type_ {
            semantic_expr::visit_expr(driver, exc_type);
        }
        driver.enter_branch();
        let cleanup = if let Some(name) = &except_handler.name {
            let scope = driver.semantic.scope_id;
            let prev = driver
                .semantic
                .scopes
                .get(scope)
                .and_then(|cur_scope| cur_scope.get(name.as_str()));
            let is_class_scope = driver
                .semantic
                .scopes
                .get(scope)
                .is_some_and(|cur_scope| cur_scope.kind.is_class());
            let restored = if is_class_scope && prev.is_none() {
                driver.semantic.lookup_symbol(name.as_str()).binding_id()
            } else {
                prev
            };
            driver.bind_in_scope(
                scope,
                IdentSlice(name.as_str()),
                name.range(),
                BindingKind::BoundException,
                BindingFlags::IN_EXCEPT_HANDLER,
                name.range(),
            );
            Some((name, restored))
        } else {
            None
        };
        visit_body(driver, &except_handler.body);
        if let Some((name, restored)) = cleanup {
            let unbind = driver.semantic.push_binding(
                name.as_str(),
                name.range(),
                BindingKind::UnboundException(restored),
                BindingFlags::empty(),
            );
            let cur = driver.semantic.scope_id;
            driver.add_to_scope(cur, IdentSlice(name.as_str()), unbind);
        }
        driver.semantic.pop_branch();
    }
    if !stmt_try.orelse.is_empty() {
        driver.enter_branch();
        visit_body(driver, &stmt_try.orelse);
        driver.semantic.pop_branch();
    }
    if !stmt_try.finalbody.is_empty() {
        driver.enter_branch();
        visit_body(driver, &stmt_try.finalbody);
        driver.semantic.pop_branch();
    }
    driver.branch_depth.0 -= 1;
}
