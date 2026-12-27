//! Structured control-flow (`for`/`while`/`if`/`with`/`match`/`try`) and scope-region helpers for [`StmtVisitor`].

use super::super::super::constants::DUNDER_CLASS;
use super::super::super::types::IdentSlice;
use super::super::semantic_arena::{ArenaSymbol, NonlocalLookup, OptIdent};
use super::super::semantic_expr;
use super::super::semantic_targets;
use super::super::semantic_types::{
    self, ArenaBindingKind, ArenaHandleError, ArenaScopeKind, OccResolution, OccSite, OptBinding,
    QualPrefix, RecordedOcc,
};
use super::{StmtVisitor, StmtWork};
use ruff_python_ast::{
    ElifElseClause, ExceptHandler, MatchCase, NodeKind as RuffNodeKind, Stmt, StmtGlobal,
    StmtNonlocal, StmtTry,
};
use ruff_python_semantic::{BindingFlags, ScopeId};
use ruff_text_size::{Ranged as _, TextRange};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;

/// Pending exception-handler target cleanup queued after an `except` block.
enum ExceptCleanup<'ast> {
    /// Handler did not bind an exception variable.
    None,
    /// Handler bound `name` and must unbind it (restoring `restored`) on handler exit.
    Active(&'ast ruff_python_ast::Identifier, OptBinding),
}

/// Queue a slice of statements onto `visitor.stack` in reverse LIFO order.
pub(super) fn push_stmts<'ast>(visitor: &mut StmtVisitor<'ast, '_, '_>, stmts: &'ast [Stmt]) {
    visitor.stack.extend(stmts.iter().rev().map(StmtWork::Stmt));
}

/// Record contiguous scope-span region for a non-empty statement slice.
#[inline]
pub(super) fn record_body_scope_region(
    visitor: &mut StmtVisitor<'_, '_, '_>,
    body: &[Stmt],
    scope_id: ScopeId,
) {
    if let (Some(first), Some(last)) = (body.first(), body.last()) {
        visitor
            .driver
            .record_scope_region(TextRange::new(first.start(), last.end()), scope_id);
    }
}

/// Push the implicit `DunderClassCell` closure scope and bind `__class__` inside it.
pub(super) fn push_dunder_class_cell(
    visitor: &mut StmtVisitor<'_, '_, '_>,
    range: TextRange,
) -> Result<(), ArenaHandleError> {
    let cell_scope = visitor
        .driver
        .arena
        .push_scope(ArenaScopeKind::DunderClassCell);
    let cell_bid = visitor.driver.arena.push_binding(
        range,
        ArenaBindingKind::DunderClassCell,
        BindingFlags::empty(),
        QualPrefix::NONE,
        OptIdent::None,
        OptIdent::None,
    );
    visitor
        .driver
        .add_to_scope(cell_scope, IdentSlice(DUNDER_CLASS), cell_bid)
}

/// Queue branching and structured control-flow statements (`for`, `while`, `if`, `with`, `match`, `try`).
pub(super) fn visit_control_stmt<'ast>(
    visitor: &mut StmtVisitor<'ast, '_, '_>,
    stmt: &'ast Stmt,
) -> Result<(), ArenaHandleError> {
    match stmt {
        Stmt::For(stmt_for) => {
            semantic_expr::visit_expr(visitor.driver, &stmt_for.iter)?;
            visitor.driver.branch_depth.0 += 1;
            semantic_expr::visit_target(
                visitor.driver,
                &stmt_for.target,
                semantic_expr::TargetBindingKind::LoopVar,
            )?;
            visitor.stack.push(StmtWork::DecBranchDepth);
            if !stmt_for.orelse.is_empty() {
                visitor.stack.push(StmtWork::BranchBody(&stmt_for.orelse));
            }
            visitor.stack.push(StmtWork::BranchBody(&stmt_for.body));
        }
        Stmt::While(stmt_while) => {
            semantic_expr::visit_expr(visitor.driver, &stmt_while.test)?;
            visitor.driver.branch_depth.0 += 1;
            visitor.stack.push(StmtWork::DecBranchDepth);
            if !stmt_while.orelse.is_empty() {
                visitor.stack.push(StmtWork::BranchBody(&stmt_while.orelse));
            }
            visitor.stack.push(StmtWork::BranchBody(&stmt_while.body));
        }
        Stmt::If(stmt_if) => {
            semantic_expr::visit_expr(visitor.driver, &stmt_if.test)?;
            visitor.driver.branch_depth.0 += 1;
            visitor.stack.push(StmtWork::DecBranchDepth);
            for clause in stmt_if.elif_else_clauses.iter().rev() {
                visitor.stack.push(StmtWork::ElifElse(clause));
            }
            visitor.stack.push(StmtWork::BranchBody(&stmt_if.body));
        }
        Stmt::With(stmt_with) => {
            for item in &stmt_with.items {
                semantic_expr::visit_expr(visitor.driver, &item.context_expr)?;
                if let Some(vars) = &item.optional_vars {
                    semantic_expr::visit_target(
                        visitor.driver,
                        vars,
                        semantic_expr::TargetBindingKind::WithItemVar,
                    )?;
                }
            }
            push_stmts(visitor, &stmt_with.body);
        }
        Stmt::Match(stmt_match) => {
            semantic_expr::visit_expr(visitor.driver, &stmt_match.subject)?;
            visitor.driver.branch_depth.0 += 1;
            visitor.stack.push(StmtWork::DecBranchDepth);
            for case in stmt_match.cases.iter().rev() {
                visitor.stack.push(StmtWork::MatchCase(case));
            }
        }
        Stmt::Try(stmt_try) => queue_try(visitor, stmt_try),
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

/// Queue one `try / except / else / finally` statement onto `visitor.stack`.
pub(super) fn queue_try<'ast>(visitor: &mut StmtVisitor<'ast, '_, '_>, stmt_try: &'ast StmtTry) {
    visitor.driver.branch_depth.0 += 1;
    visitor.stack.push(StmtWork::DecBranchDepth);
    if !stmt_try.finalbody.is_empty() {
        visitor
            .stack
            .push(StmtWork::BranchBody(&stmt_try.finalbody));
    }
    if !stmt_try.orelse.is_empty() {
        visitor.stack.push(StmtWork::BranchBody(&stmt_try.orelse));
    }
    for handler in stmt_try.handlers.iter().rev() {
        visitor.stack.push(StmtWork::ExceptHandler(handler));
    }
    visitor.stack.push(StmtWork::BranchBody(&stmt_try.body));
}

/// Process one popped `elif` / `else` clause.
pub(super) fn step_elif_else<'ast>(
    visitor: &mut StmtVisitor<'ast, '_, '_>,
    clause: &'ast ElifElseClause,
) -> Result<(), ArenaHandleError> {
    if let Some(test) = &clause.test {
        semantic_expr::visit_expr(visitor.driver, test)?;
    }
    visitor.stack.push(StmtWork::BranchBody(&clause.body));
    Ok(())
}

/// Process one popped `match` case.
pub(super) fn step_match_case<'ast>(
    visitor: &mut StmtVisitor<'ast, '_, '_>,
    case: &'ast MatchCase,
) -> Result<(), ArenaHandleError> {
    semantic_targets::visit_pattern(visitor.driver, &case.pattern)?;
    let saved = visitor.driver.arena.push_branch();
    if let Some(guard) = &case.guard {
        semantic_expr::visit_expr(visitor.driver, guard)?;
    }
    visitor.stack.push(StmtWork::RestoreBranch(saved));
    push_stmts(visitor, &case.body);
    Ok(())
}

/// Process one popped `except` handler and queue its body plus exception-target cleanup.
pub(super) fn step_except_handler<'ast>(
    visitor: &mut StmtVisitor<'ast, '_, '_>,
    handler: &'ast ExceptHandler,
) -> Result<(), ArenaHandleError> {
    let ExceptHandler::ExceptHandler(except_handler) = handler;
    if let Some(exc_type) = &except_handler.type_ {
        semantic_expr::visit_expr(visitor.driver, exc_type)?;
    }
    let cleanup = if let Some(name) = &except_handler.name {
        let scope = visitor.driver.arena.scope_id;
        let prev = visitor.driver.arena.scope_get(scope, name.as_str())?;
        let is_class_scope = visitor.driver.arena.scope_kind(scope)? == ArenaScopeKind::Class;
        let restored = if is_class_scope && prev == OptBinding::None {
            match visitor.driver.arena.lookup_symbol(name.as_str())? {
                ArenaSymbol::Binding(bid) => OptBinding::Some(bid),
                ArenaSymbol::Builtin | ArenaSymbol::Unbound => OptBinding::None,
            }
        } else {
            prev
        };
        visitor.driver.bind_in_scope(
            scope,
            IdentSlice(name.as_str()),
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
    let saved_handler = visitor.driver.arena.push_branch();
    visitor.stack.push(StmtWork::RestoreBranch(saved_handler));
    if let ExceptCleanup::Active(name, restored) = cleanup {
        visitor.stack.push(StmtWork::UnbindExcept(name, restored));
    }
    push_stmts(visitor, &except_handler.body);
    Ok(())
}

/// Visit `global a, b`.
pub(super) fn visit_global_stmt<'ast>(
    visitor: &mut StmtVisitor<'ast, '_, '_>,
    glob: &'ast StmtGlobal,
) -> Result<(), ArenaHandleError> {
    let cur_scope = visitor.driver.arena.scope_id;
    for name in &glob.names {
        let real_target = visitor
            .driver
            .arena
            .scope_get(ScopeId::global(), name.as_str())?;
        let qual_prefix = match real_target {
            OptBinding::Some(id) => visitor.driver.arena.binding(id)?.qual_prefix,
            OptBinding::None => QualPrefix::NONE,
        };
        let bid = visitor.driver.arena.push_binding(
            name.range(),
            ArenaBindingKind::Global(real_target),
            BindingFlags::GLOBAL,
            qual_prefix,
            OptIdent::None,
            OptIdent::None,
        );
        if !cur_scope.is_global() {
            visitor
                .driver
                .add_to_scope(cur_scope, IdentSlice(name.as_str()), bid)?;
        }
        let resolution = match real_target {
            OptBinding::Some(id) => OccResolution::Binding(id),
            OptBinding::None => OccResolution::ExternalGlobal,
        };
        visitor.driver.put_occ(
            semantic_types::target(
                visitor.driver.origin,
                name.range(),
                RuffNodeKind::Identifier,
            ),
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
pub(super) fn visit_nonlocal_stmt<'ast>(
    visitor: &mut StmtVisitor<'ast, '_, '_>,
    nonloc: &'ast StmtNonlocal,
) -> Result<(), ArenaHandleError> {
    let cur_scope = visitor.driver.arena.scope_id;
    for name in &nonloc.names {
        let resolution = match visitor.driver.arena.nonlocal(name.as_str())? {
            NonlocalLookup::Found(outer_bid) => {
                visitor.driver.arena.add_ref_load(outer_bid)?;
                let qual_prefix = visitor.driver.arena.binding(outer_bid)?.qual_prefix;
                let bid = visitor.driver.arena.push_binding(
                    name.range(),
                    ArenaBindingKind::Nonlocal(outer_bid),
                    BindingFlags::NONLOCAL,
                    qual_prefix,
                    OptIdent::None,
                    OptIdent::None,
                );
                visitor
                    .driver
                    .add_to_scope(cur_scope, IdentSlice(name.as_str()), bid)?;
                OccResolution::Binding(outer_bid)
            }
            NonlocalLookup::Absent => OccResolution::Unbound,
        };
        visitor.driver.put_occ(
            semantic_types::target(
                visitor.driver.origin,
                name.range(),
                RuffNodeKind::Identifier,
            ),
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
