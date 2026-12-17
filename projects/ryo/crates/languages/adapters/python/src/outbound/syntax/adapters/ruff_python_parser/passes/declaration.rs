//! Compiler declaration validity: the constraints on names, parameters, patterns and scopes that hold for a complete parsed tree.
use super::super::constants::{
    ALTERNATIVE_PATTERNS_BIND_DIFFERENT_NAMES, ANNOTATED_GLOBAL,
    ASSIGNMENT_EXPRESSION_CANNOT_REBIND_COMPREHENSION_VARIABLE, COMPREHENSION_REBIND,
    GLOBAL_PARAMETER, NONLOCAL_AT_MODULE, NONLOCAL_DECLARATION_NOT_ALLOWED_AT_MODULE_LEVEL,
    NONLOCAL_GLOBAL_CONFLICT, NONLOCAL_PARAMETER, PATTERN_BINDINGS_MISMATCH,
};
use super::super::types::{BoundName, SemanticSyntaxDiagnostic};
use super::RuffPasses;
use super::RuffReader;
use super::scopes::{ScopeKind, ScopeState, VisitorState};
use ruff_python_ast::visitor::Visitor;
use ruff_python_ast::{
    Comprehension, Expr, ExprContext, ModModule, Pattern, Stmt, StmtAnnAssign, StmtGlobal,
    StmtNonlocal, visitor,
};
use ruff_text_size::Ranged as _;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use std::collections::HashSet;

/// Checks `nonlocal` declarations against module level, parameters, and `global` bindings.
fn check_nonlocal(state: &mut VisitorState, nonlocal: &StmtNonlocal) {
    if state
        .scope()
        .is_some_and(|scope| scope.kind == ScopeKind::Module)
    {
        state.report(
            NONLOCAL_AT_MODULE,
            NONLOCAL_DECLARATION_NOT_ALLOWED_AT_MODULE_LEVEL,
            nonlocal.range,
        );
        return;
    }
    for name in &nonlocal.names {
        if state
            .scope()
            .is_some_and(|scope| scope.parameters.contains(name.as_str()))
        {
            state.report(
                NONLOCAL_PARAMETER,
                format!(
                    "name `{}` cannot refer to a parameter and a nonlocal variable",
                    name.as_str()
                ),
                name.range(),
            );
        } else if state
            .scope()
            .is_some_and(|scope| scope.globals.contains_key(name.as_str()))
        {
            state.report(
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
fn check_global(state: &mut VisitorState, global: &StmtGlobal) {
    for name in &global.names {
        if state
            .scope()
            .is_some_and(|scope| scope.parameters.contains(name.as_str()))
        {
            state.report(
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
fn check_annotated_global(state: &mut VisitorState, assignment: &StmtAnnAssign) {
    if let Expr::Name(name) = assignment.target.as_ref() {
        let global = state
            .scope()
            .and_then(|scope| scope.globals.get(name.id.as_str()).copied());
        if let Some(global) = global {
            let is_module = state
                .scope()
                .is_some_and(|scope| scope.kind == ScopeKind::Module);
            if !is_module || name.range().start() < global {
                state.report(
                    ANNOTATED_GLOBAL,
                    format!("annotated name `{}` can't be global", name.id.as_str()),
                    name.range(),
                );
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

impl<'a> Visitor<'a> for VisitorState {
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
        visitor::walk_pattern(self, pattern);
    }

    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        debug_assert!(
            self.scope().is_some(),
            "the module scope is installed before AST traversal"
        );
        match stmt {
            Stmt::Nonlocal(nonlocal) => check_nonlocal(self, nonlocal),
            Stmt::Global(global) => check_global(self, global),
            Stmt::AnnAssign(assignment) => {
                check_annotated_global(self, assignment);
                visitor::walk_stmt(self, stmt);
            }
            Stmt::FunctionDef(function) => {
                if let Some(parameters) = &function.type_params {
                    self.type_parameters(parameters);
                }
                self.duplicate_parameters(&function.parameters);
                self.scopes.push(ScopeState::indexed(
                    ScopeKind::Function,
                    Some(&function.parameters),
                    &function.body,
                ));
                visitor::walk_stmt(self, stmt);
                let _popped_scope = self.scopes.pop();
            }
            Stmt::ClassDef(class) => {
                if let Some(parameters) = &class.type_params {
                    self.type_parameters(parameters);
                }
                if let Some(arguments) = &class.arguments {
                    self.duplicate_keywords(arguments);
                }
                self.scopes
                    .push(ScopeState::indexed(ScopeKind::Class, None, &class.body));
                visitor::walk_stmt(self, stmt);
                let _popped_scope = self.scopes.pop();
            }
            Stmt::TypeAlias(alias) => {
                if let Some(parameters) = &alias.type_params {
                    self.type_parameters(parameters);
                }
                visitor::walk_stmt(self, stmt);
            }
            Stmt::Assign(assignment) => {
                for target in &assignment.targets {
                    self.bare_starred_target(target);
                }
                visitor::walk_stmt(self, stmt);
            }
            Stmt::For(for_stmt) => {
                self.bare_starred_target(&for_stmt.target);
                visitor::walk_stmt(self, stmt);
            }
            Stmt::With(with_stmt) => {
                for item in &with_stmt.items {
                    if let Some(target) = &item.optional_vars {
                        self.bare_starred_target(target);
                    }
                }
                visitor::walk_stmt(self, stmt);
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
            | Stmt::IpyEscapeCommand(_) => visitor::walk_stmt(self, stmt),
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        debug_assert!(
            self.scope().is_some(),
            "expression traversal always has an enclosing module or lexical scope"
        );
        let generators: Option<&[Comprehension]> = expr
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
            visitor::walk_expr(self, expr);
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
        visitor::walk_expr(self, expr);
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
            && name.ctx == ExprContext::Store
        {
            let _new_target = self.names.insert(BoundName(name.id.as_str().to_owned()));
        }
        visitor::walk_expr(self, expr);
    }
}

/// Validates binding rules using the module scope and nested lexical scopes.
pub(in super::super) trait DeclarationCheckServicePort {
    /// Validates binding rules using the module scope and nested lexical scopes.
    fn declarations(&self, module: &ModModule, scope: ScopeState) -> Vec<SemanticSyntaxDiagnostic>;
}

impl<I: Instruments, N, G, T, H> DeclarationCheckServicePort
    for RuffReader<'_, RuffPasses<I, N, G>, T, H>
{
    fn declarations(&self, module: &ModModule, scope: ScopeState) -> Vec<SemanticSyntaxDiagnostic> {
        let mark = self.config.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RuffPasses.declarations)
        )));
        let mut visitor = VisitorState {
            scopes: vec![scope],
            comprehensions: Vec::new(),
            errors: Vec::new(),
        };
        for statement in &module.body {
            visitor.visit_stmt(statement);
        }
        let answer = visitor.errors;
        self.config.instruments.leave(mark, &[]);
        answer
    }
}
