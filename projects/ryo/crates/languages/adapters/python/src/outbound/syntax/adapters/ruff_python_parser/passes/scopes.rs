//! The scopes the declaration checks walk: what each scope declares, and the state one walk keeps.
use super::super::types::BoundName;
use super::{RuffPasses, RuffReader};
use ruff_python_ast::{ExceptHandler, ModModule, Parameters, Stmt};
use ruff_text_size::{Ranged as _, TextSize};
use ryo_language::Instruments;
use ryo_language::PointName;
use std::collections::{HashMap, HashSet};

/// Kind of lexical scope tracked during validation.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum ScopeKind {
    /// The module scope.
    Module,
    /// A function scope.
    Function,
    /// A class scope.
    Class,
}

/// Declarations indexed for one lexical scope.
pub(in super::super) struct ScopeState {
    /// Whether this scope is module, function, or class.
    pub(in super::super) kind: ScopeKind,
    /// Parameter names declared in this scope.
    pub(in super::super) parameters: HashSet<BoundName>,
    /// Earliest byte offset of each `global` declaration in this scope.
    pub(in super::super) globals: HashMap<BoundName, TextSize>,
}

/// Indexes `global` declarations inside one scope body without descending into nested function or class scopes.
fn index_globals(stmts: &[Stmt], globals: &mut HashMap<BoundName, TextSize>) {
    for stmt in stmts {
        match stmt {
            Stmt::Global(global) => {
                for name in &global.names {
                    let _previous_global =
                        globals.insert(BoundName(name.as_str().to_owned()), name.range().start());
                }
            }
            Stmt::For(for_stmt) => {
                index_globals(&for_stmt.body, globals);
                index_globals(&for_stmt.orelse, globals);
            }
            Stmt::While(while_stmt) => {
                index_globals(&while_stmt.body, globals);
                index_globals(&while_stmt.orelse, globals);
            }
            Stmt::If(if_stmt) => {
                index_globals(&if_stmt.body, globals);
                for clause in &if_stmt.elif_else_clauses {
                    index_globals(&clause.body, globals);
                }
            }
            Stmt::With(with_stmt) => index_globals(&with_stmt.body, globals),
            Stmt::Match(match_stmt) => {
                for case in &match_stmt.cases {
                    index_globals(&case.body, globals);
                }
            }
            Stmt::Try(try_stmt) => {
                index_globals(&try_stmt.body, globals);
                for handler in &try_stmt.handlers {
                    let ExceptHandler::ExceptHandler(handler) = handler;
                    index_globals(&handler.body, globals);
                }
                index_globals(&try_stmt.orelse, globals);
                index_globals(&try_stmt.finalbody, globals);
            }
            Stmt::FunctionDef(_)
            | Stmt::ClassDef(_)
            | Stmt::Return(_)
            | Stmt::Delete(_)
            | Stmt::TypeAlias(_)
            | Stmt::Assign(_)
            | Stmt::AugAssign(_)
            | Stmt::AnnAssign(_)
            | Stmt::Raise(_)
            | Stmt::Assert(_)
            | Stmt::Import(_)
            | Stmt::ImportFrom(_)
            | Stmt::Nonlocal(_)
            | Stmt::Expr(_)
            | Stmt::Pass(_)
            | Stmt::Break(_)
            | Stmt::Continue(_)
            | Stmt::IpyEscapeCommand(_) => {}
        }
    }
}

impl ScopeState {
    /// Indexes parameters and `global` declarations for a newly entered scope.
    pub(in super::super) fn indexed(
        kind: ScopeKind,
        parameters: Option<&Parameters>,
        body: &[Stmt],
    ) -> Self {
        let parameters = parameters.map_or_else(HashSet::new, |parameters| {
            parameters
                .iter()
                .map(|parameter| BoundName(parameter.name().as_str().to_owned()))
                .collect()
        });
        let mut globals = HashMap::new();
        index_globals(body, &mut globals);
        Self {
            kind,
            parameters,
            globals,
        }
    }
}

/// Indexes global declarations for the whole module.
pub(in super::super) trait ModuleScopeServicePort {
    /// Indexes global declarations for the whole module.
    fn module_scope(&self, module: &ModModule) -> ScopeState;
}

impl<I: Instruments, N, G, T, H> ModuleScopeServicePort
    for RuffReader<'_, RuffPasses<I, N, G>, T, H>
{
    fn module_scope(&self, module: &ModModule) -> ScopeState {
        let mark = self.config.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RuffPasses.module_scope)
        )));
        let answer = ScopeState::indexed(ScopeKind::Module, None, &module.body);
        self.config.instruments.leave(mark, &[]);
        answer
    }
}
