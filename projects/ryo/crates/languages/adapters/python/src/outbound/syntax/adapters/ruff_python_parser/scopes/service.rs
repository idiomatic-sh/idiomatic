//! The scopes the declaration checks walk: what each scope declares, and the state one walk keeps.

use super::super::types::BoundName;
use ruff_python_ast::visitor::{Visitor, walk_stmt};
use ruff_python_ast::{Parameters, Stmt};
use ruff_text_size::Ranged as _;
use ruff_text_size::TextSize;

use std::collections::{HashMap, HashSet};

/// Kind of lexical scope tracked during validation.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScopeKind {
    /// The module scope.
    Module,
    /// A function scope.
    Function,
    /// A class scope.
    Class,
}

/// Declarations indexed for one lexical scope.
pub(crate) struct ScopeState {
    /// Whether this scope is module, function, or class.
    pub kind: ScopeKind,
    /// Parameter names declared in this scope.
    pub parameters: HashSet<BoundName>,
    /// Earliest byte offset of each `global` declaration in this scope.
    pub globals: HashMap<BoundName, TextSize>,
}

/// Pre-pass visitor indexing `global` declarations inside one scope body.
#[derive(Default)]
struct GlobalDeclarationIndexer {
    /// Earliest `global` declaration offset per name.
    pub globals: HashMap<BoundName, TextSize>,
}

impl<'a> Visitor<'a> for GlobalDeclarationIndexer {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::Global(global) => {
                for name in &global.names {
                    let _previous_global = self
                        .globals
                        .insert(BoundName(name.as_str().to_owned()), name.range().start());
                }
            }
            Stmt::FunctionDef(_) | Stmt::ClassDef(_) => {}
            Stmt::Return(_)
            | Stmt::Delete(_)
            | Stmt::TypeAlias(_)
            | Stmt::Assign(_)
            | Stmt::AugAssign(_)
            | Stmt::AnnAssign(_)
            | Stmt::For(_)
            | Stmt::While(_)
            | Stmt::If(_)
            | Stmt::With(_)
            | Stmt::Match(_)
            | Stmt::Raise(_)
            | Stmt::Try(_)
            | Stmt::Assert(_)
            | Stmt::Import(_)
            | Stmt::ImportFrom(_)
            | Stmt::Nonlocal(_)
            | Stmt::Expr(_)
            | Stmt::Pass(_)
            | Stmt::Break(_)
            | Stmt::Continue(_)
            | Stmt::IpyEscapeCommand(_) => walk_stmt(self, stmt),
        }
    }
}

impl ScopeState {
    /// Indexes parameters and `global` declarations for a newly entered scope.
    fn indexed(kind: ScopeKind, parameters: Option<&Parameters>, body: &[Stmt]) -> Self {
        let parameters = parameters.map_or_else(HashSet::new, |parameters| {
            parameters
                .iter()
                .map(|parameter| BoundName(parameter.name().as_str().to_owned()))
                .collect()
        });
        let mut indexer = GlobalDeclarationIndexer::default();
        for statement in body {
            indexer.visit_stmt(statement);
        }
        Self {
            kind,
            parameters,
            globals: indexer.globals,
        }
    }
}

/// Index each lexical scope before traversing its declarations.
pub(in super::super) trait ScopeIndex {
    /// Indexes global declarations for the whole module.
    fn module_scope(&self, module: &ruff_python_ast::ModModule) -> ScopeState;
    /// Index the parameters and global declarations in one function.
    fn function_scope(&self, function: &ruff_python_ast::StmtFunctionDef) -> ScopeState;
    /// Index the global declarations in one class.
    fn class_scope(&self, class: &ruff_python_ast::StmtClassDef) -> ScopeState;
}

/// Configured scopes pass of the native Python parser.
pub(in super::super) struct ScopeService<I> {
    /// Measures this pass on the provider's recorder.
    instruments: I,
}

impl<I: ryo_language::Instruments> ScopeService<I> {
    /// Bind this pass once for the provider.
    pub(in super::super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> ScopeIndex for ScopeService<I> {
    fn module_scope(&self, module: &ruff_python_ast::ModModule) -> ScopeState {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RuffPasses.module_scope)
            )));
        let answer = ScopeState::indexed(ScopeKind::Module, None, &module.body);
        self.instruments.leave(mark, &[]);
        answer
    }

    fn function_scope(&self, function: &ruff_python_ast::StmtFunctionDef) -> ScopeState {
        ScopeState::indexed(
            ScopeKind::Function,
            Some(&function.parameters),
            &function.body,
        )
    }

    fn class_scope(&self, class: &ruff_python_ast::StmtClassDef) -> ScopeState {
        ScopeState::indexed(ScopeKind::Class, None, &class.body)
    }
}
