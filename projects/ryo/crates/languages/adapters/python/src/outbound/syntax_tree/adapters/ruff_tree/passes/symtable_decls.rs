//! Same-scope declaration collection and module-prologue future-flag helpers for `symtable_check`.

use super::super::constants::{ANNOTATIONS_IMPORT, FUTURE_MODULE};
use super::super::schemas;
use ruff_python_ast::{ExceptHandler, Expr, Stmt};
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
#[derive(Default)]
pub(super) struct ScopeDecls<'a> {
    /// NFKC-normalized names declared `global` in this scope.
    pub(super) globals: FxHashSet<Cow<'a, str>>,
    /// NFKC-normalized names declared `nonlocal` in this scope.
    pub(super) nonlocals: FxHashSet<Cow<'a, str>>,
    /// Every `(nfkc_name, range)` occurring in a `StmtGlobal` in this scope.
    pub(super) global_occurrences: Vec<(Cow<'a, str>, TextRange)>,
    /// Every `(nfkc_name, range)` occurring in a `StmtNonlocal` in this scope.
    pub(super) nonlocal_occurrences: Vec<(Cow<'a, str>, TextRange)>,
    /// Every `(nfkc_name, range)` occurring as a simple `StmtAnnAssign` target in this scope.
    pub(super) annotated_targets: Vec<(Cow<'a, str>, TextRange)>,
}

/// Convert a Ruff `TextRange` into a Ryo `ByteSpan`.
pub(super) fn span_of(range: TextRange) -> ByteSpan {
    ByteSpan {
        start: Offset::from(range.start().to_u32()),
        end: Offset::from(range.end().to_u32()),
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
        if imp
            .names
            .iter()
            .any(|alias| alias.name.as_str() == ANNOTATIONS_IMPORT)
        {
            return Flag::Raised;
        }
        next = iter.next();
    }
    Flag::Lowered
}

/// Collect same-scope `global`, `nonlocal`, and simple `AnnAssign` targets without crossing scopes.
pub(super) fn collect_scope_decls<'a>(
    stmts: &'a [Stmt],
    block: BlockKind,
    decls: &mut ScopeDecls<'a>,
    out: &mut Vec<ByteSpan>,
) {
    for stmt in stmts {
        match stmt {
            Stmt::Global(glob) => {
                for name in &glob.names {
                    let norm = schemas::nfkc_ident(name.as_str());
                    decls.globals.extend(core::iter::once(norm.clone()));
                    decls.global_occurrences.push((norm, name.range()));
                }
            }
            Stmt::Nonlocal(nonloc) => {
                if block == BlockKind::Module {
                    out.push(span_of(nonloc.range()));
                } else {
                    for name in &nonloc.names {
                        let norm = schemas::nfkc_ident(name.as_str());
                        decls.nonlocals.extend(core::iter::once(norm.clone()));
                        decls.nonlocal_occurrences.push((norm, name.range()));
                    }
                }
            }
            Stmt::AnnAssign(ann) => {
                if ann.simple
                    && let Expr::Name(target) = ann.target.as_ref()
                {
                    let norm = schemas::nfkc_ident(target.id.as_str());
                    decls.annotated_targets.push((norm, target.range()));
                }
            }
            Stmt::If(stmt_if) => {
                collect_scope_decls(&stmt_if.body, block, decls, out);
                for clause in &stmt_if.elif_else_clauses {
                    collect_scope_decls(&clause.body, block, decls, out);
                }
            }
            Stmt::For(stmt_for) => {
                collect_scope_decls(&stmt_for.body, block, decls, out);
                collect_scope_decls(&stmt_for.orelse, block, decls, out);
            }
            Stmt::While(stmt_while) => {
                collect_scope_decls(&stmt_while.body, block, decls, out);
                collect_scope_decls(&stmt_while.orelse, block, decls, out);
            }
            Stmt::With(stmt_with) => {
                collect_scope_decls(&stmt_with.body, block, decls, out);
            }
            Stmt::Try(stmt_try) => {
                collect_scope_decls(&stmt_try.body, block, decls, out);
                for handler in &stmt_try.handlers {
                    let ExceptHandler::ExceptHandler(except_handler) = handler;
                    collect_scope_decls(&except_handler.body, block, decls, out);
                }
                collect_scope_decls(&stmt_try.orelse, block, decls, out);
                collect_scope_decls(&stmt_try.finalbody, block, decls, out);
            }
            Stmt::Match(stmt_match) => {
                for case in &stmt_match.cases {
                    collect_scope_decls(&case.body, block, decls, out);
                }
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

/// Collect all NFKC-normalized identifier names bound by a comprehension target expression.
pub(super) fn collect_target_names(target: &Expr, out: &mut FxHashSet<String>) {
    if let Expr::Name(name) = target {
        out.extend(core::iter::once(
            schemas::nfkc_ident(name.id.as_str()).into_owned(),
        ));
    } else if let Expr::Tuple(tup) = target {
        for elt in &tup.elts {
            collect_target_names(elt, out);
        }
    } else if let Expr::List(list) = target {
        for elt in &list.elts {
            collect_target_names(elt, out);
        }
    } else if let Expr::Starred(st) = target {
        collect_target_names(&st.value, out);
    } else {
        // Non-binding target shapes (attributes/subscripts) bind no comprehension variable.
    }
}
