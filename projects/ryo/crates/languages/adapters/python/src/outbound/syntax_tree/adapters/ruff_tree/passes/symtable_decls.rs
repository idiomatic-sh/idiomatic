//! Same-scope declaration collection and module-prologue future-flag helpers for `symtable_check`.

use super::super::constants::{ANNOTATIONS_IMPORT, FUTURE_MODULE};
use super::super::schemas;
use ruff_python_ast::{Alias, ExceptHandler, Expr, Stmt, StmtGlobal, StmtNonlocal};
use ruff_text_size::{Ranged as _, TextRange};
use rustc_hash::FxHashSet;
use ryo_language::{ByteSpan, Flag, Offset};
use std::borrow::Cow;

/// Lexical scope classification matching `CPython`'s `PySTEntryObject` block types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BlockKind {
    /// Module-level top scope.
    Module,
    /// Class body namespace.
    Class,
    /// Function or async function body scope.
    Function,
}

/// Collected same-scope `global`, `nonlocal`, and simple `AnnAssign` declarations.
pub(super) struct ScopeDecls<'a> {
    /// Every `(nfkc_name, range)` occurring in a `StmtGlobal` in this scope.
    pub(super) global_occurrences: Vec<(Cow<'a, str>, TextRange)>,
    /// Every `(nfkc_name, range)` occurring in a `StmtNonlocal` in this scope.
    pub(super) nonlocal_occurrences: Vec<(Cow<'a, str>, TextRange)>,
    /// Every `(nfkc_name, range)` occurring as a simple `StmtAnnAssign` target in this scope.
    pub(super) annotated_targets: Vec<(Cow<'a, str>, TextRange)>,
}

impl ScopeDecls<'_> {
    /// Allocate an empty same-scope declaration collector.
    pub(super) const fn empty() -> Self {
        Self {
            global_occurrences: Vec::new(),
            nonlocal_occurrences: Vec::new(),
            annotated_targets: Vec::new(),
        }
    }
}

/// Check whether `name` is present in an identifier hash set.
#[inline]
pub(super) fn has_name<T>(set: &FxHashSet<T>, name: &str) -> Flag
where
    T: Eq + core::hash::Hash + core::borrow::Borrow<str>,
{
    if set.contains(name) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Convert a Ruff `TextRange` into a Ryo `ByteSpan`.
pub(super) fn span_of(range: TextRange) -> ByteSpan {
    ByteSpan {
        start: Offset::from(range.start().to_u32()),
        end: Offset::from(range.end().to_u32()),
    }
}

/// Check whether a `from __future__ import ...` alias slice imports `annotations`.
fn imports_future_annotations(names: &[Alias]) -> Flag {
    if names
        .iter()
        .any(|alias| alias.name.as_str() == ANNOTATIONS_IMPORT)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Determine whether a module body activates `from __future__ import annotations` per PEP 236/563.
pub(super) fn module_has_future_annotations(body: &[Stmt]) -> Flag {
    let mut iter = body.iter();
    let mut next = iter.next();
    if let Some(Stmt::Expr(expr_stmt)) = next
        && matches!(expr_stmt.value.as_ref(), Expr::StringLiteral(_))
    {
        next = iter.next();
    }
    while let Some(stmt) = next {
        let Stmt::ImportFrom(imp) = stmt else {
            break;
        };
        if imp.is_lazy || imp.level != 0 || imp.module.as_deref() != Some(FUTURE_MODULE) {
            break;
        }
        if imports_future_annotations(&imp.names) == Flag::Raised {
            return Flag::Raised;
        }
        next = iter.next();
    }
    Flag::Lowered
}

/// Record every identifier listed in one `StmtGlobal` statement.
fn record_global_stmt<'a>(glob: &'a StmtGlobal, decls: &mut ScopeDecls<'a>) {
    for name in &glob.names {
        let norm = schemas::nfkc_ident(name.as_str());
        decls.global_occurrences.push((norm, name.range()));
    }
}

/// Record every identifier listed in one `StmtNonlocal` statement (or emit a module-level diagnostic).
fn record_nonlocal_stmt<'a>(
    nonloc: &'a StmtNonlocal,
    block: BlockKind,
    decls: &mut ScopeDecls<'a>,
    out: &mut Vec<ByteSpan>,
) {
    if block == BlockKind::Module {
        out.push(span_of(nonloc.range()));
        return;
    }
    for name in &nonloc.names {
        let norm = schemas::nfkc_ident(name.as_str());
        decls.nonlocal_occurrences.push((norm, name.range()));
    }
}

/// Iteratively collect same-scope `global`, `nonlocal`, and simple `AnnAssign` targets without crossing scopes.
pub(super) fn collect_scope_decls<'a>(
    stmts: &'a [Stmt],
    block: BlockKind,
    decls: &mut ScopeDecls<'a>,
    out: &mut Vec<ByteSpan>,
) {
    let mut stack: Vec<&'a Stmt> = Vec::with_capacity(stmts.len());
    stack.extend(stmts.iter().rev());
    while let Some(stmt) = stack.pop() {
        match stmt {
            Stmt::Global(glob) => record_global_stmt(glob, decls),
            Stmt::Nonlocal(nonloc) => record_nonlocal_stmt(nonloc, block, decls, out),
            Stmt::AnnAssign(ann) => {
                if ann.simple
                    && let Expr::Name(target) = ann.target.as_ref()
                {
                    let norm = schemas::nfkc_ident(target.id.as_str());
                    decls.annotated_targets.push((norm, target.range()));
                }
            }
            Stmt::If(stmt_if) => {
                stack.extend(
                    stmt_if
                        .elif_else_clauses
                        .iter()
                        .rev()
                        .flat_map(|clause| clause.body.iter().rev()),
                );
                stack.extend(stmt_if.body.iter().rev());
            }
            Stmt::For(stmt_for) => {
                stack.extend(stmt_for.orelse.iter().rev());
                stack.extend(stmt_for.body.iter().rev());
            }
            Stmt::While(stmt_while) => {
                stack.extend(stmt_while.orelse.iter().rev());
                stack.extend(stmt_while.body.iter().rev());
            }
            Stmt::With(stmt_with) => {
                stack.extend(stmt_with.body.iter().rev());
            }
            Stmt::Try(stmt_try) => {
                stack.extend(stmt_try.finalbody.iter().rev());
                stack.extend(stmt_try.orelse.iter().rev());
                stack.extend(stmt_try.handlers.iter().rev().flat_map(|handler| {
                    let ExceptHandler::ExceptHandler(except_handler) = handler;
                    except_handler.body.iter().rev()
                }));
                stack.extend(stmt_try.body.iter().rev());
            }
            Stmt::Match(stmt_match) => {
                stack.extend(
                    stmt_match
                        .cases
                        .iter()
                        .rev()
                        .flat_map(|case| case.body.iter().rev()),
                );
            }
            Stmt::FunctionDef(_)
            | Stmt::ClassDef(_)
            | Stmt::Return(_)
            | Stmt::Delete(_)
            | Stmt::Assign(_)
            | Stmt::AugAssign(_)
            | Stmt::TypeAlias(_)
            | Stmt::Raise(_)
            | Stmt::Assert(_)
            | Stmt::Import(_)
            | Stmt::ImportFrom(_)
            | Stmt::Expr(_)
            | Stmt::Pass(_)
            | Stmt::Break(_)
            | Stmt::Continue(_)
            | Stmt::IpyEscapeCommand(_) => {}
        }
    }
}

/// Iteratively collect all NFKC-normalized identifier names bound by a comprehension target expression.
pub(super) fn collect_target_names(root: &Expr, out: &mut FxHashSet<String>) {
    let mut stack = vec![root];
    while let Some(target) = stack.pop() {
        if let Expr::Name(name) = target {
            out.extend(core::iter::once(
                schemas::nfkc_ident(name.id.as_str()).into_owned(),
            ));
        } else if let Expr::Tuple(tup) = target {
            stack.extend(tup.elts.iter().rev());
        } else if let Expr::List(list) = target {
            stack.extend(list.elts.iter().rev());
        } else if let Expr::Starred(st) = target {
            stack.push(&st.value);
        } else {
            // Non-binding target shapes (attributes/subscripts) bind no comprehension variable.
        }
    }
}
