//! Compiler declaration validity: the constraints on names, parameters, patterns and scopes that hold for a complete parsed tree.

use super::super::constants::{
    ALTERNATIVE_PATTERNS_BIND_DIFFERENT_NAMES, ANNOTATED_GLOBAL,
    ASSIGNMENT_EXPRESSION_CANNOT_REBIND_COMPREHENSION_VARIABLE, COMPREHENSION_REBIND,
    GLOBAL_PARAMETER, NONLOCAL_AT_MODULE, NONLOCAL_DECLARATION_NOT_ALLOWED_AT_MODULE_LEVEL,
    NONLOCAL_GLOBAL_CONFLICT, NONLOCAL_PARAMETER, PATTERN_BINDINGS_MISMATCH,
};
use super::super::constants::{
    BARE_STARRED_TARGET, BARE_STARRED_TARGET_MESSAGE, DUPLICATE_KEYWORD_ARGUMENT,
    DUPLICATE_PARAMETER, DUPLICATE_TYPE_PARAMETER, DUPLICATE_TYPE_PARAMETER_MESSAGE,
    TYPE_PARAMETER_DEFAULT_ORDER,
};
use super::super::scopes::service::{ScopeIndex, ScopeKind, ScopeState};
use super::super::types::DiagnosticMessage;
use super::super::types::{BoundName, SemanticSyntaxDiagnostic};
use ruff_python_ast::visitor::{Visitor, walk_expr, walk_pattern, walk_stmt};
use ruff_python_ast::{Arguments, Parameters, TypeParams};
use ruff_python_ast::{Expr, Pattern, Stmt, StmtAnnAssign, StmtGlobal, StmtNonlocal};
use ruff_text_size::Ranged as _;
use ryo_language::NameText;
use ryo_language::{DiagnosticCode, DiagnosticPhase, TreeImpact};
use std::collections::HashSet;

/// Mutable visitor state accumulated while validating Python scopes and declarations.
struct VisitorState<'s, S> {
    /// Indexer bound to the declaration pass for every scope.
    index: &'s S,
    /// Active lexical scope stack.
    scopes: Vec<ScopeState>,
    /// Active comprehension target name sets.
    comprehensions: Vec<HashSet<BoundName>>,
    /// Accumulated semantic syntax diagnostics.
    errors: Vec<SemanticSyntaxDiagnostic>,
}

impl<S> VisitorState<'_, S> {
    /// Returns the innermost active scope, if any.
    fn scope(&self) -> Option<&ScopeState> {
        self.scopes.last()
    }

    /// Appends one preserved-tree validation diagnostic to `self.errors`.
    fn report(
        &mut self,
        code: DiagnosticCode,
        message: impl Into<DiagnosticMessage>,
        range: ruff_text_size::TextRange,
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
    fn bare_starred_target(&mut self, target: &Expr) {
        if let Expr::Starred(starred) = target {
            self.report(
                BARE_STARRED_TARGET,
                BARE_STARRED_TARGET_MESSAGE,
                starred.range(),
            );
        }
    }

    /// Reports duplicate parameter names in a function or lambda parameter list.
    fn duplicate_parameters(&mut self, parameters: &Parameters) {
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
    fn type_parameters(&mut self, parameters: &TypeParams) {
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
    fn duplicate_keywords(&mut self, arguments: &Arguments) {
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

    /// Checks `nonlocal` declarations against module level, parameters, and `global` bindings.
    fn check_nonlocal(&mut self, nonlocal: &StmtNonlocal) {
        if self
            .scope()
            .is_some_and(|scope| scope.kind == ScopeKind::Module)
        {
            self.report(
                NONLOCAL_AT_MODULE,
                NONLOCAL_DECLARATION_NOT_ALLOWED_AT_MODULE_LEVEL,
                nonlocal.range,
            );
            return;
        }
        for name in &nonlocal.names {
            if self
                .scope()
                .is_some_and(|scope| scope.parameters.contains(name.as_str()))
            {
                self.report(
                    NONLOCAL_PARAMETER,
                    format!(
                        "name `{}` cannot refer to a parameter and a nonlocal variable",
                        name.as_str()
                    ),
                    name.range(),
                );
            } else if self
                .scope()
                .is_some_and(|scope| scope.globals.contains_key(name.as_str()))
            {
                self.report(
                    NONLOCAL_GLOBAL_CONFLICT,
                    format!("name `{}` is nonlocal and global", name.as_str()),
                    name.range(),
                );
            } else {
                // Valid nonlocal name in this scope.
            }
        }
    }

    /// Checks `global` declarations against function parameters.
    fn check_global(&mut self, global: &StmtGlobal) {
        for name in &global.names {
            if self
                .scope()
                .is_some_and(|scope| scope.parameters.contains(name.as_str()))
            {
                self.report(
                    GLOBAL_PARAMETER,
                    format!(
                        "name `{}` cannot refer to a parameter and a global variable",
                        name.as_str()
                    ),
                    name.range(),
                );
            }
        }
    }

    /// Checks annotated assignments against `global` declarations in the enclosing scope.
    fn check_annotated_global(&mut self, assignment: &StmtAnnAssign) {
        if let Expr::Name(name) = assignment.target.as_ref() {
            let global = self
                .scope()
                .and_then(|scope| scope.globals.get(name.id.as_str()).copied());
            if let Some(global) = global {
                let is_module = self
                    .scope()
                    .is_some_and(|scope| scope.kind == ScopeKind::Module);
                if !is_module || name.range().start() < global {
                    self.report(
                        ANNOTATED_GLOBAL,
                        format!("annotated name `{}` can't be global", name.id.as_str()),
                        name.range(),
                    );
                }
            }
        }
    }
}

/// Compiler pattern validation compares names, independent of their order or nesting.
fn pattern_bindings(pattern: &Pattern) -> HashSet<NameText<'_>> {
    let mut names = HashSet::new();
    match pattern {
        Pattern::MatchValue(_) | Pattern::MatchSingleton(_) => {}
        Pattern::MatchSequence(sequence) => {
            for child in &sequence.patterns {
                names.extend(pattern_bindings(child));
            }
        }
        Pattern::MatchMapping(mapping) => {
            for child in &mapping.patterns {
                names.extend(pattern_bindings(child));
            }
            if let Some(rest) = &mapping.rest {
                let _new = names.insert(NameText::from(rest.as_str()));
            }
        }
        Pattern::MatchClass(class) => {
            for child in &class.arguments.patterns {
                names.extend(pattern_bindings(child));
            }
            for keyword in &class.arguments.keywords {
                names.extend(pattern_bindings(&keyword.pattern));
            }
        }
        Pattern::MatchStar(star) => {
            if let Some(name) = &star.name {
                let _new = names.insert(NameText::from(name.as_str()));
            }
        }
        Pattern::MatchAs(capture) => {
            if let Some(child) = &capture.pattern {
                names.extend(pattern_bindings(child));
            }
            if let Some(name) = &capture.name {
                let _new = names.insert(NameText::from(name.as_str()));
            }
        }
        Pattern::MatchOr(alternatives) => {
            if let Some(first) = alternatives.patterns.first() {
                names.extend(pattern_bindings(first));
            }
        }
    }
    names
}

impl<'a, S: ScopeIndex> Visitor<'a> for VisitorState<'_, S> {
    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        if let Pattern::MatchOr(alternatives) = pattern
            && let Some(first) = alternatives.patterns.first()
        {
            let expected = pattern_bindings(first);
            if alternatives
                .patterns
                .iter()
                .skip(1)
                .any(|branch| pattern_bindings(branch) != expected)
            {
                self.report(
                    PATTERN_BINDINGS_MISMATCH,
                    ALTERNATIVE_PATTERNS_BIND_DIFFERENT_NAMES,
                    alternatives.range(),
                );
            }
        }
        walk_pattern(self, pattern);
    }

    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        debug_assert!(
            self.scope().is_some(),
            "the module scope is installed before AST traversal"
        );
        match stmt {
            Stmt::Nonlocal(nonlocal) => self.check_nonlocal(nonlocal),
            Stmt::Global(global) => self.check_global(global),
            Stmt::AnnAssign(assignment) => {
                self.check_annotated_global(assignment);
                walk_stmt(self, stmt);
            }
            Stmt::FunctionDef(function) => {
                if let Some(parameters) = &function.type_params {
                    self.type_parameters(parameters);
                }
                self.duplicate_parameters(&function.parameters);
                self.scopes.push(self.index.function_scope(function));
                walk_stmt(self, stmt);
                let _popped_scope = self.scopes.pop();
            }
            Stmt::ClassDef(class) => {
                if let Some(parameters) = &class.type_params {
                    self.type_parameters(parameters);
                }
                if let Some(arguments) = &class.arguments {
                    self.duplicate_keywords(arguments);
                }
                self.scopes.push(self.index.class_scope(class));
                walk_stmt(self, stmt);
                let _popped_scope = self.scopes.pop();
            }
            Stmt::TypeAlias(alias) => {
                if let Some(parameters) = &alias.type_params {
                    self.type_parameters(parameters);
                }
                walk_stmt(self, stmt);
            }
            Stmt::Assign(assignment) => {
                for target in &assignment.targets {
                    self.bare_starred_target(target);
                }
                walk_stmt(self, stmt);
            }
            Stmt::For(for_stmt) => {
                self.bare_starred_target(&for_stmt.target);
                walk_stmt(self, stmt);
            }
            Stmt::With(with_stmt) => {
                for item in &with_stmt.items {
                    if let Some(target) = &item.optional_vars {
                        self.bare_starred_target(target);
                    }
                }
                walk_stmt(self, stmt);
            }
            Stmt::Return(_)
            | Stmt::Delete(_)
            | Stmt::AugAssign(_)
            | Stmt::While(_)
            | Stmt::If(_)
            | Stmt::Match(_)
            | Stmt::Raise(_)
            | Stmt::Try(_)
            | Stmt::Assert(_)
            | Stmt::Import(_)
            | Stmt::ImportFrom(_)
            | Stmt::Expr(_)
            | Stmt::Pass(_)
            | Stmt::Break(_)
            | Stmt::Continue(_)
            | Stmt::IpyEscapeCommand(_) => walk_stmt(self, stmt),
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        debug_assert!(
            self.scope().is_some(),
            "expression traversal always has an enclosing module or lexical scope"
        );
        let generators: Option<&[ruff_python_ast::Comprehension]> = expr
            .as_list_comp_expr()
            .map(|value| value.generators.as_ref())
            .or_else(|| {
                expr.as_set_comp_expr()
                    .map(|value| value.generators.as_ref())
            })
            .or_else(|| {
                expr.as_dict_comp_expr()
                    .map(|value| value.generators.as_ref())
            })
            .or_else(|| {
                expr.as_generator_expr()
                    .map(|value| value.generators.as_ref())
            });
        if let Some(generators) = generators {
            let mut targets = ComprehensionTargets::default();
            for generator in generators {
                self.bare_starred_target(&generator.target);
                targets.visit_expr(&generator.target);
            }
            self.comprehensions.push(targets.names);
            walk_expr(self, expr);
            let _finished_comprehension = self.comprehensions.pop();
            return;
        }
        match expr {
            Expr::Lambda(lambda) => {
                if let Some(parameters) = &lambda.parameters {
                    self.duplicate_parameters(parameters);
                    self.visit_parameters(parameters);
                }
                // A lambda owns its bindings even when its body occurs inside a comprehension.
                let outer = std::mem::take(&mut self.comprehensions);
                self.visit_expr(&lambda.body);
                self.comprehensions = outer;
                return;
            }
            Expr::Named(named) => {
                if let Expr::Name(target) = named.target.as_ref()
                    && self
                        .comprehensions
                        .iter()
                        .any(|names| names.contains(target.id.as_str()))
                {
                    self.report(
                        COMPREHENSION_REBIND,
                        ASSIGNMENT_EXPRESSION_CANNOT_REBIND_COMPREHENSION_VARIABLE,
                        target.range(),
                    );
                }
            }
            Expr::Call(call) => self.duplicate_keywords(&call.arguments),
            Expr::BoolOp(_)
            | Expr::BinOp(_)
            | Expr::UnaryOp(_)
            | Expr::If(_)
            | Expr::Dict(_)
            | Expr::Set(_)
            | Expr::ListComp(_)
            | Expr::SetComp(_)
            | Expr::DictComp(_)
            | Expr::Generator(_)
            | Expr::Await(_)
            | Expr::Yield(_)
            | Expr::YieldFrom(_)
            | Expr::Compare(_)
            | Expr::FString(_)
            | Expr::TString(_)
            | Expr::StringLiteral(_)
            | Expr::BytesLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NoneLiteral(_)
            | Expr::EllipsisLiteral(_)
            | Expr::Attribute(_)
            | Expr::Subscript(_)
            | Expr::Starred(_)
            | Expr::Name(_)
            | Expr::List(_)
            | Expr::Tuple(_)
            | Expr::Slice(_)
            | Expr::IpyEscapeCommand(_) => {}
        }
        walk_expr(self, expr);
    }
}

/// Collect the names bound by a comprehension's possibly destructured targets.
#[derive(Default)]
struct ComprehensionTargets {
    /// Names introduced by store-context target expressions.
    names: HashSet<BoundName>,
}

impl<'a> Visitor<'a> for ComprehensionTargets {
    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Name(name) = expr
            && name.ctx == ruff_python_ast::ExprContext::Store
        {
            let _new_target = self.names.insert(BoundName(name.id.as_str().to_owned()));
        }
        walk_expr(self, expr);
    }
}

/// Validates binding rules using the module scope and nested lexical scopes.
pub(in super::super) trait DeclarationCheck {
    /// Validates binding rules using the module scope and nested lexical scopes.
    fn declarations(&self, module: &ruff_python_ast::ModModule) -> Vec<SemanticSyntaxDiagnostic>;
}

/// Configured declaration pass of the native Python parser.
pub(in super::super) struct DeclarationService<I, S> {
    /// Indexer shared across all lexical scopes.
    index: S,
    /// Measures this pass on the provider's recorder.
    instruments: I,
}

impl<I: ryo_language::Instruments, S: ScopeIndex> DeclarationService<I, S> {
    /// Bind this pass once for the provider.
    pub(in super::super) const fn new(index: S, instruments: I) -> Self {
        Self { index, instruments }
    }
}

impl<I: ryo_language::Instruments, S: ScopeIndex> DeclarationCheck for DeclarationService<I, S> {
    fn declarations(&self, module: &ruff_python_ast::ModModule) -> Vec<SemanticSyntaxDiagnostic> {
        let scope = self.index.module_scope(module);
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RuffPasses.declarations)
            )));
        let mut visitor = VisitorState {
            index: &self.index,
            scopes: vec![scope],
            comprehensions: Vec::new(),
            errors: Vec::new(),
        };
        for statement in &module.body {
            visitor.visit_stmt(statement);
        }
        let answer = visitor.errors;
        self.instruments.leave(mark, &[]);
        answer
    }
}
