//! Structured control-flow (`for`/`while`/`if`/`with`/`match`/`try`) iterative statement helpers.

use super::super::super::types::IdentSlice;
use super::super::semantic_arena::ArenaSymbol;
use super::super::semantic_driver::SemanticDriver;
use super::super::semantic_expr;
use super::super::semantic_targets;
use super::super::semantic_types::{
    ArenaBindingKind, ArenaHandleError, ArenaScopeKind, OccSite, OptBinding,
};
use super::{StmtWork, push_stmts};
use ruff_python_ast::{
    ElifElseClause, ExceptHandler, MatchCase, NodeKind as RuffNodeKind, Stmt, StmtTry,
};
use ruff_python_semantic::BindingFlags;
use ruff_text_size::Ranged as _;

/// Queue branching and structured control-flow statements (`for`, `while`, `if`, `with`, `match`, `try`).
pub(super) fn visit_control_stmt<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    stmt: &'ast Stmt,
    stack: &mut Vec<StmtWork<'ast>>,
) -> Result<(), ArenaHandleError> {
    match stmt {
        Stmt::For(stmt_for) => {
            semantic_expr::visit_expr(driver, &stmt_for.iter)?;
            driver.branch_depth.0 += 1;
            semantic_expr::visit_target(
                driver,
                &stmt_for.target,
                semantic_expr::TargetBindingKind::LoopVar,
            )?;
            stack.push(StmtWork::DecBranchDepth);
            if !stmt_for.orelse.is_empty() {
                stack.push(StmtWork::BranchBody(&stmt_for.orelse));
            }
            stack.push(StmtWork::BranchBody(&stmt_for.body));
        }
        Stmt::While(stmt_while) => {
            semantic_expr::visit_expr(driver, &stmt_while.test)?;
            driver.branch_depth.0 += 1;
            stack.push(StmtWork::DecBranchDepth);
            if !stmt_while.orelse.is_empty() {
                stack.push(StmtWork::BranchBody(&stmt_while.orelse));
            }
            stack.push(StmtWork::BranchBody(&stmt_while.body));
        }
        Stmt::If(stmt_if) => {
            semantic_expr::visit_expr(driver, &stmt_if.test)?;
            driver.branch_depth.0 += 1;
            stack.push(StmtWork::DecBranchDepth);
            for clause in stmt_if.elif_else_clauses.iter().rev() {
                stack.push(StmtWork::ElifElse(clause));
            }
            stack.push(StmtWork::BranchBody(&stmt_if.body));
        }
        Stmt::With(stmt_with) => {
            for item in &stmt_with.items {
                semantic_expr::visit_expr(driver, &item.context_expr)?;
                if let Some(vars) = &item.optional_vars {
                    semantic_expr::visit_target(
                        driver,
                        vars,
                        semantic_expr::TargetBindingKind::WithItemVar,
                    )?;
                }
            }
            push_stmts(&stmt_with.body, stack);
        }
        Stmt::Match(stmt_match) => {
            semantic_expr::visit_expr(driver, &stmt_match.subject)?;
            driver.branch_depth.0 += 1;
            stack.push(StmtWork::DecBranchDepth);
            for case in stmt_match.cases.iter().rev() {
                stack.push(StmtWork::MatchCase(case));
            }
        }
        Stmt::Try(stmt_try) => queue_try(driver, stmt_try, stack),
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

/// Queue one `try / except / else / finally` statement onto `stack`.
fn queue_try<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    stmt_try: &'ast StmtTry,
    stack: &mut Vec<StmtWork<'ast>>,
) {
    driver.branch_depth.0 += 1;
    stack.push(StmtWork::DecBranchDepth);
    if !stmt_try.finalbody.is_empty() {
        stack.push(StmtWork::BranchBody(&stmt_try.finalbody));
    }
    if !stmt_try.orelse.is_empty() {
        stack.push(StmtWork::BranchBody(&stmt_try.orelse));
    }
    for handler in stmt_try.handlers.iter().rev() {
        stack.push(StmtWork::ExceptHandler(handler));
    }
    stack.push(StmtWork::BranchBody(&stmt_try.body));
}

/// Process one popped `elif` / `else` clause.
pub(super) fn step_elif_else<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    clause: &'ast ElifElseClause,
    stack: &mut Vec<StmtWork<'ast>>,
) -> Result<(), ArenaHandleError> {
    if let Some(test) = &clause.test {
        semantic_expr::visit_expr(driver, test)?;
    }
    stack.push(StmtWork::BranchBody(&clause.body));
    Ok(())
}

/// Process one popped `match` case.
pub(super) fn step_match_case<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    case: &'ast MatchCase,
    stack: &mut Vec<StmtWork<'ast>>,
) -> Result<(), ArenaHandleError> {
    semantic_targets::visit_pattern(driver, &case.pattern)?;
    let saved = driver.arena.push_branch();
    if let Some(guard) = &case.guard {
        semantic_expr::visit_expr(driver, guard)?;
    }
    stack.push(StmtWork::RestoreBranch(saved));
    push_stmts(&case.body, stack);
    Ok(())
}

/// Process one popped `except` handler and queue its body plus exception-target cleanup.
pub(super) fn step_except_handler<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    handler: &'ast ExceptHandler,
    stack: &mut Vec<StmtWork<'ast>>,
) -> Result<(), ArenaHandleError> {
    let ExceptHandler::ExceptHandler(except_handler) = handler;
    if let Some(exc_type) = &except_handler.type_ {
        semantic_expr::visit_expr(driver, exc_type)?;
    }
    let cleanup = if let Some(name) = &except_handler.name {
        let scope = driver.arena.scope_id;
        let prev = driver.arena.scope_get(scope, name.as_str())?;
        let is_class_scope = driver.arena.scope_kind(scope)? == ArenaScopeKind::Class;
        let restored = if is_class_scope && prev == OptBinding::None {
            match driver.arena.lookup_symbol(name.as_str())? {
                ArenaSymbol::Binding(bid) => OptBinding::Some(bid),
                ArenaSymbol::Builtin | ArenaSymbol::Unbound => OptBinding::None,
            }
        } else {
            prev
        };
        driver.bind_in_scope(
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
    let saved_handler = driver.arena.push_branch();
    stack.push(StmtWork::RestoreBranch(saved_handler));
    if let ExceptCleanup::Active(name, restored) = cleanup {
        stack.push(StmtWork::UnbindExcept(name, restored));
    }
    push_stmts(&except_handler.body, stack);
    Ok(())
}

/// Pending exception-handler target cleanup queued after an `except` block.
enum ExceptCleanup<'ast> {
    /// Handler did not bind an exception variable.
    None,
    /// Handler bound `name` and must unbind it (restoring `restored`) on handler exit.
    Active(&'ast ruff_python_ast::Identifier, OptBinding),
}
