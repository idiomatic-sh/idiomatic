//! Structured control-flow (`for`/`while`/`if`/`with`/`match`/`try`) semantic statement visitors.

use super::super::super::types::IdentSlice;
use super::super::semantic_arena::{ArenaSymbol, OptIdent};
use super::super::semantic_driver::SemanticDriver;
use super::super::semantic_expr;
use super::super::semantic_targets;
use super::super::semantic_types::{
    ArenaBindingKind, ArenaScopeKind, OccSite, OptBinding, QualPrefix,
};
use super::visit_body;
use ruff_python_ast::{ExceptHandler, Identifier, NodeKind as RuffNodeKind, Stmt, StmtTry};
use ruff_python_semantic::BindingFlags;
use ruff_text_size::Ranged as _;

/// Visit branching and structured control-flow statements (`for`, `while`, `if`, `with`, `match`, `try`).
pub(super) fn visit_control_stmt<'ast>(driver: &mut SemanticDriver<'ast, '_>, stmt: &'ast Stmt) {
    match stmt {
        Stmt::For(stmt_for) => {
            semantic_expr::visit_expr(driver, &stmt_for.iter);
            driver.branch_depth.0 += 1;
            semantic_expr::visit_target(
                driver,
                &stmt_for.target,
                semantic_expr::TargetBindingKind::LoopVar,
            );
            let saved = driver.arena.push_branch();
            visit_body(driver, &stmt_for.body);
            driver.arena.restore_branch(saved);
            if !stmt_for.orelse.is_empty() {
                let saved_else = driver.arena.push_branch();
                visit_body(driver, &stmt_for.orelse);
                driver.arena.restore_branch(saved_else);
            }
            driver.branch_depth.0 -= 1;
        }
        Stmt::While(stmt_while) => {
            semantic_expr::visit_expr(driver, &stmt_while.test);
            driver.branch_depth.0 += 1;
            let saved = driver.arena.push_branch();
            visit_body(driver, &stmt_while.body);
            driver.arena.restore_branch(saved);
            if !stmt_while.orelse.is_empty() {
                let saved_else = driver.arena.push_branch();
                visit_body(driver, &stmt_while.orelse);
                driver.arena.restore_branch(saved_else);
            }
            driver.branch_depth.0 -= 1;
        }
        Stmt::If(stmt_if) => {
            semantic_expr::visit_expr(driver, &stmt_if.test);
            driver.branch_depth.0 += 1;
            let saved = driver.arena.push_branch();
            visit_body(driver, &stmt_if.body);
            driver.arena.restore_branch(saved);
            for clause in &stmt_if.elif_else_clauses {
                if let Some(test) = &clause.test {
                    semantic_expr::visit_expr(driver, test);
                }
                let saved_clause = driver.arena.push_branch();
                visit_body(driver, &clause.body);
                driver.arena.restore_branch(saved_clause);
            }
            driver.branch_depth.0 -= 1;
        }
        Stmt::With(stmt_with) => {
            for item in &stmt_with.items {
                semantic_expr::visit_expr(driver, &item.context_expr);
                if let Some(vars) = &item.optional_vars {
                    semantic_expr::visit_target(
                        driver,
                        vars,
                        semantic_expr::TargetBindingKind::WithItemVar,
                    );
                }
            }
            visit_body(driver, &stmt_with.body);
        }
        Stmt::Match(stmt_match) => {
            semantic_expr::visit_expr(driver, &stmt_match.subject);
            driver.branch_depth.0 += 1;
            for case in &stmt_match.cases {
                semantic_targets::visit_pattern(driver, &case.pattern);
                let saved = driver.arena.push_branch();
                if let Some(guard) = &case.guard {
                    semantic_expr::visit_expr(driver, guard);
                }
                visit_body(driver, &case.body);
                driver.arena.restore_branch(saved);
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

/// Pending exception-handler target cleanup executed at the end of an `except` block.
enum ExceptCleanup<'ast> {
    /// Handler did not bind an exception variable.
    None,
    /// Handler bound `name` and must unbind it (restoring `restored`) on handler exit.
    Active(&'ast Identifier, OptBinding),
}

/// Visit `try / except / else / finally` with Python exception-target cleanup.
fn visit_try<'ast>(driver: &mut SemanticDriver<'ast, '_>, stmt_try: &'ast StmtTry) {
    driver.branch_depth.0 += 1;
    let saved_body = driver.arena.push_branch();
    visit_body(driver, &stmt_try.body);
    driver.arena.restore_branch(saved_body);
    for handler in &stmt_try.handlers {
        let ExceptHandler::ExceptHandler(except_handler) = handler;
        if let Some(exc_type) = &except_handler.type_ {
            semantic_expr::visit_expr(driver, exc_type);
        }
        let cleanup = if let Some(name) = &except_handler.name {
            let scope = driver.arena.scope_id;
            let prev = driver.arena.scope_get(scope, name.as_str());
            let is_class_scope = driver.arena.scope_kind(scope) == ArenaScopeKind::Class;
            let restored = if is_class_scope && prev == OptBinding::None {
                match driver.arena.lookup_symbol(name.as_str()) {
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
            );
            ExceptCleanup::Active(name, restored)
        } else {
            ExceptCleanup::None
        };
        let saved_handler = driver.arena.push_branch();
        visit_body(driver, &except_handler.body);
        if let ExceptCleanup::Active(name, restored) = cleanup {
            let unbind = driver.arena.push_binding(
                name.range(),
                ArenaBindingKind::UnboundException(restored),
                BindingFlags::empty(),
                QualPrefix::NONE,
                OptIdent::None,
                OptIdent::None,
            );
            let cur = driver.arena.scope_id;
            driver.add_to_scope(cur, IdentSlice(name.as_str()), unbind);
        }
        driver.arena.restore_branch(saved_handler);
    }
    if !stmt_try.orelse.is_empty() {
        let saved_else = driver.arena.push_branch();
        visit_body(driver, &stmt_try.orelse);
        driver.arena.restore_branch(saved_else);
    }
    if !stmt_try.finalbody.is_empty() {
        let saved_finally = driver.arena.push_branch();
        visit_body(driver, &stmt_try.finalbody);
        driver.arena.restore_branch(saved_finally);
    }
    driver.branch_depth.0 -= 1;
}
