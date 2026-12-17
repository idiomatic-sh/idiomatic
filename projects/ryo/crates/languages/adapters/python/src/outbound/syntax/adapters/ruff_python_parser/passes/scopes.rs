//! The scopes the declaration checks walk: what each scope declares, and the state one walk keeps.
use super::super::constants::{
    BARE_STARRED_TARGET, BARE_STARRED_TARGET_MESSAGE, DUPLICATE_KEYWORD_ARGUMENT,
    DUPLICATE_PARAMETER, DUPLICATE_TYPE_PARAMETER, DUPLICATE_TYPE_PARAMETER_MESSAGE,
    TYPE_PARAMETER_DEFAULT_ORDER,
};
use super::super::types::{BoundName, DiagnosticMessage, SemanticSyntaxDiagnostic};
use super::RuffPasses;
use super::RuffReader;
use ruff_python_ast::visitor::Visitor;
use ruff_python_ast::{Arguments, Expr, ModModule, Parameters, Stmt, TypeParams, visitor};
use ruff_text_size::{Ranged as _, TextRange, TextSize};
use ryo_language::DiagnosticCode;
use ryo_language::DiagnosticPhase;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::TreeImpact;
use std::collections::{HashMap, HashSet};

/// Mutable visitor state accumulated while validating Python scopes and declarations.
#[derive(Default)]
pub(in super::super) struct VisitorState {
    /// Active lexical scope stack.
    pub(in super::super) scopes: Vec<ScopeState>,
    /// Active comprehension target name sets.
    pub(in super::super) comprehensions: Vec<HashSet<BoundName>>,
    /// Accumulated semantic syntax diagnostics.
    pub(in super::super) errors: Vec<SemanticSyntaxDiagnostic>,
}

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

/// Pre-pass visitor indexing `global` declarations inside one scope body.
#[derive(Default)]
struct GlobalDeclarationIndexer {
    /// Earliest `global` declaration offset per name.
    pub(in super::super) globals: HashMap<BoundName, TextSize>,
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
            | Stmt::IpyEscapeCommand(_) => visitor::walk_stmt(self, stmt),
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

impl VisitorState {
    /// Returns the innermost active scope, if any.
    pub(in super::super) fn scope(&self) -> Option<&ScopeState> {
        self.scopes.last()
    }

    /// Appends one preserved-tree validation diagnostic to `self.errors`.
    pub(in super::super) fn report(
        &mut self,
        code: DiagnosticCode,
        message: impl Into<DiagnosticMessage>,
        range: TextRange,
    ) {
        self.errors.push(SemanticSyntaxDiagnostic {
            message: message.into(),
            range,
            code,
            phase: DiagnosticPhase::Validation,
            impact: TreeImpact::Preserved,
        });
    }

    /// A bare starred target needs an unpacking tuple or list around it.
    pub(in super::super) fn bare_starred_target(&mut self, target: &Expr) {
        if let Expr::Starred(starred) = target {
            self.report(
                BARE_STARRED_TARGET,
                BARE_STARRED_TARGET_MESSAGE,
                starred.range(),
            );
        }
    }

    /// Reports duplicate parameter names in a function or lambda parameter list.
    pub(in super::super) fn duplicate_parameters(&mut self, parameters: &Parameters) {
        if parameters.len() < 2 {
            return;
        }
        let mut names = HashSet::new();
        for parameter in parameters {
            let name = parameter.name().as_str();
            if !names.insert(name) {
                self.report(
                    DUPLICATE_PARAMETER,
                    format!(r#"Duplicate parameter "{name}""#),
                    parameter.name().range(),
                );
            }
        }
    }

    /// Reports duplicate names and invalid default ordering in PEP 695 type parameters.
    pub(in super::super) fn type_parameters(&mut self, parameters: &TypeParams) {
        if parameters.len() < 2 {
            return;
        }
        let mut names = HashSet::new();
        for parameter in parameters {
            let name = parameter.name().id.as_str();
            if !names.insert(name) {
                self.report(
                    DUPLICATE_TYPE_PARAMETER,
                    DUPLICATE_TYPE_PARAMETER_MESSAGE,
                    parameter.range(),
                );
            }
        }
        let mut saw_default = false;
        for parameter in parameters {
            if saw_default && parameter.default().is_none() {
                self.report(
                    TYPE_PARAMETER_DEFAULT_ORDER,
                    format!(
                        "non default type parameter `{}` follows default type parameter",
                        parameter.name().id.as_str()
                    ),
                    parameter.range(),
                );
            }
            saw_default |= parameter.default().is_some();
        }
    }

    /// Reports duplicate keyword argument names in a call's arguments.
    pub(in super::super) fn duplicate_keywords(&mut self, arguments: &Arguments) {
        if arguments.keywords.len() < 2 {
            return;
        }
        let mut names = HashSet::new();
        for (name, range) in arguments
            .keywords
            .iter()
            .filter_map(|keyword| keyword.arg.as_ref().map(|name| (name, keyword.range)))
        {
            if !names.insert(name.as_str()) {
                self.report(
                    DUPLICATE_KEYWORD_ARGUMENT,
                    format!("Duplicate keyword argument `{}`", name.as_str()),
                    range,
                );
            }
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
