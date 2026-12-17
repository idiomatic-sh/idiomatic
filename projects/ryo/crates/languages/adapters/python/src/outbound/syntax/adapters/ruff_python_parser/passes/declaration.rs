//! Compiler declaration validity: the constraints on names, parameters, patterns and scopes that hold for a complete parsed tree.
use super::super::constants::{
    ALTERNATIVE_PATTERNS_BIND_DIFFERENT_NAMES, ANNOTATED_GLOBAL,
    ASSIGNMENT_EXPRESSION_CANNOT_REBIND_COMPREHENSION_VARIABLE, BARE_STARRED_TARGET,
    BARE_STARRED_TARGET_MESSAGE, COMPREHENSION_REBIND, DUPLICATE_KEYWORD_ARGUMENT,
    DUPLICATE_PARAMETER, DUPLICATE_TYPE_PARAMETER, DUPLICATE_TYPE_PARAMETER_MESSAGE,
    GLOBAL_PARAMETER, NONLOCAL_AT_MODULE, NONLOCAL_DECLARATION_NOT_ALLOWED_AT_MODULE_LEVEL,
    NONLOCAL_GLOBAL_CONFLICT, NONLOCAL_PARAMETER, PATTERN_BINDINGS_MISMATCH,
    TYPE_PARAMETER_DEFAULT_ORDER,
};
use super::super::types::{BoundName, DiagnosticMessage, SemanticSyntaxDiagnostic};
use super::annotation;
use super::scopes::{ScopeKind, ScopeState};
use super::{RuffPasses, RuffReader};
use ruff_python_ast::{
    AnyParameterRef, Arguments, Comprehension, ExceptHandler, Expr, ExprContext, ModModule,
    Parameters, Pattern, Stmt, StmtAnnAssign, StmtClassDef, StmtFunctionDef, StmtGlobal,
    StmtNonlocal, TypeParam, TypeParams,
};
use ruff_text_size::{Ranged as _, TextRange};
use ryo_language::DiagnosticCode;
use ryo_language::DiagnosticPhase;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::TreeImpact;
use std::collections::HashSet;

/// Mutable pass state accumulated while validating Python scopes and declarations.
struct DeclarationState<'a> {
    /// Active lexical scope stack.
    scopes: Vec<ScopeState>,
    /// Active comprehension target name sets.
    comprehensions: Vec<HashSet<BoundName>>,
    /// Accumulated semantic syntax diagnostics.
    errors: Vec<SemanticSyntaxDiagnostic>,
    /// Reusable stack buffer for expression child traversal.
    expr_buf: Vec<&'a Expr>,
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

/// Collects all store-context `Expr::Name` bindings within a comprehension target expression.
fn collect_target_names<'a>(
    root: &'a Expr,
    targets: &mut HashSet<BoundName>,
    stack: &mut Vec<&'a Expr>,
) {
    let base = stack.len();
    stack.push(root);
    while stack.len() > base {
        let Some(expr) = stack.pop() else {
            break;
        };
        if let Expr::Name(name) = expr
            && name.ctx == ExprContext::Store
        {
            let _new_target = targets.insert(BoundName(name.id.as_str().to_owned()));
        }
        let mark = stack.len();
        annotation::push_child_exprs(expr, stack);
        if let Some(pushed) = stack.get_mut(mark..) {
            pushed.reverse();
        }
    }
}

impl<'a> DeclarationState<'a> {
    /// Returns the innermost active scope, if any.
    fn scope(&self) -> Option<&ScopeState> {
        self.scopes.last()
    }

    /// Appends one preserved-tree validation diagnostic to `self.errors`.
    fn report_declaration(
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
    fn bare_starred_target(&mut self, target: &Expr) {
        if let Expr::Starred(starred) = target {
            self.report_declaration(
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
                self.report_declaration(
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
                self.report_declaration(
                    DUPLICATE_TYPE_PARAMETER,
                    DUPLICATE_TYPE_PARAMETER_MESSAGE,
                    parameter.range(),
                );
            }
        }
        let mut saw_default = false;
        for parameter in parameters {
            if saw_default && parameter.default().is_none() {
                self.report_declaration(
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
                self.report_declaration(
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
            self.report_declaration(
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
                self.report_declaration(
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
                self.report_declaration(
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
                self.report_declaration(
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
                    self.report_declaration(
                        ANNOTATED_GLOBAL,
                        format!("annotated name `{}` can't be global", name.id.as_str()),
                        name.range(),
                    );
                }
            }
        }
    }

    /// Walks PEP 695 type parameter bounds and defaults.
    fn check_type_params(&mut self, type_params: &'a TypeParams) {
        for type_param in &type_params.type_params {
            if let TypeParam::TypeVar(variable) = type_param
                && let Some(bound) = &variable.bound
            {
                self.check_expr(bound);
            }
            if let Some(default) = type_param.default() {
                self.check_expr(default);
            }
        }
    }

    /// Walks function or lambda parameter defaults and annotations in AST order.
    fn check_parameters(&mut self, parameters: &'a Parameters) {
        for default in parameters
            .iter_non_variadic_params()
            .filter_map(|param| param.default.as_deref())
        {
            self.check_expr(default);
        }
        for param in parameters.iter().map(AnyParameterRef::as_parameter) {
            if let Some(annotation) = &param.annotation {
                self.check_expr(annotation);
            }
        }
    }

    /// Walks positional and keyword call arguments in AST order.
    fn check_arguments(&mut self, arguments: &'a Arguments) {
        for arg in &arguments.args {
            self.check_expr(arg);
        }
        for keyword in &arguments.keywords {
            self.check_expr(&keyword.value);
        }
    }

    /// Validates a match pattern and walks its child expressions and sub-patterns.
    fn check_pattern(&mut self, pattern: &'a Pattern) {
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
                self.report_declaration(
                    PATTERN_BINDINGS_MISMATCH,
                    ALTERNATIVE_PATTERNS_BIND_DIFFERENT_NAMES,
                    alternatives.range(),
                );
            }
        }
        match pattern {
            Pattern::MatchValue(value) => self.check_expr(&value.value),
            Pattern::MatchSingleton(_) | Pattern::MatchStar(_) => {}
            Pattern::MatchSequence(sequence) => {
                for child in &sequence.patterns {
                    self.check_pattern(child);
                }
            }
            Pattern::MatchMapping(mapping) => {
                for key in &mapping.keys {
                    self.check_expr(key);
                }
                for child in &mapping.patterns {
                    self.check_pattern(child);
                }
            }
            Pattern::MatchClass(class) => {
                self.check_expr(&class.cls);
                for child in &class.arguments.patterns {
                    self.check_pattern(child);
                }
                for keyword in &class.arguments.keywords {
                    self.check_pattern(&keyword.pattern);
                }
            }
            Pattern::MatchAs(capture) => {
                if let Some(child) = &capture.pattern {
                    self.check_pattern(child);
                }
            }
            Pattern::MatchOr(alternatives) => {
                for branch in &alternatives.patterns {
                    self.check_pattern(branch);
                }
            }
        }
    }

    /// Validates a function definition statement and its nested lexical scope.
    fn check_function_def(&mut self, function: &'a StmtFunctionDef) {
        if let Some(parameters) = &function.type_params {
            self.type_parameters(parameters);
        }
        self.duplicate_parameters(&function.parameters);
        self.scopes.push(ScopeState::indexed(
            ScopeKind::Function,
            Some(&function.parameters),
            &function.body,
        ));
        for decorator in &function.decorator_list {
            self.check_expr(&decorator.expression);
        }
        if let Some(type_params) = &function.type_params {
            self.check_type_params(type_params);
        }
        self.check_parameters(&function.parameters);
        if let Some(returns) = &function.returns {
            self.check_expr(returns);
        }
        self.check_stmts(&function.body);
        let _popped_scope = self.scopes.pop();
    }

    /// Validates a class definition statement and its nested lexical scope.
    fn check_class_def(&mut self, class: &'a StmtClassDef) {
        if let Some(parameters) = &class.type_params {
            self.type_parameters(parameters);
        }
        if let Some(arguments) = &class.arguments {
            self.duplicate_keywords(arguments);
        }
        self.scopes
            .push(ScopeState::indexed(ScopeKind::Class, None, &class.body));
        for decorator in &class.decorator_list {
            self.check_expr(&decorator.expression);
        }
        if let Some(type_params) = &class.type_params {
            self.check_type_params(type_params);
        }
        if let Some(arguments) = &class.arguments {
            self.check_arguments(arguments);
        }
        self.check_stmts(&class.body);
        let _popped_scope = self.scopes.pop();
    }

    /// Validates a statement slice in module/block order.
    fn check_stmts(&mut self, stmts: &'a [Stmt]) {
        for stmt in stmts {
            self.check_stmt(stmt);
        }
    }

    /// Validates a single statement and recursively walks its child nodes in AST order.
    fn check_stmt(&mut self, stmt: &'a Stmt) {
        debug_assert!(
            self.scope().is_some(),
            "the module scope is installed before AST traversal"
        );
        match stmt {
            Stmt::Nonlocal(nonlocal) => self.check_nonlocal(nonlocal),
            Stmt::Global(global) => self.check_global(global),
            Stmt::AnnAssign(assignment) => {
                self.check_annotated_global(assignment);
                if let Some(value) = &assignment.value {
                    self.check_expr(value);
                }
                self.check_expr(&assignment.annotation);
                self.check_expr(&assignment.target);
            }
            Stmt::FunctionDef(function) => self.check_function_def(function),
            Stmt::ClassDef(class) => self.check_class_def(class),
            Stmt::TypeAlias(alias) => {
                if let Some(parameters) = &alias.type_params {
                    self.type_parameters(parameters);
                }
                self.check_expr(&alias.value);
                if let Some(type_params) = &alias.type_params {
                    self.check_type_params(type_params);
                }
                self.check_expr(&alias.name);
            }
            Stmt::Assign(assignment) => {
                for target in &assignment.targets {
                    self.bare_starred_target(target);
                }
                self.check_expr(&assignment.value);
                for target in &assignment.targets {
                    self.check_expr(target);
                }
            }
            Stmt::For(for_stmt) => {
                self.bare_starred_target(&for_stmt.target);
                self.check_expr(&for_stmt.iter);
                self.check_expr(&for_stmt.target);
                self.check_stmts(&for_stmt.body);
                self.check_stmts(&for_stmt.orelse);
            }
            Stmt::With(with_stmt) => {
                for item in &with_stmt.items {
                    if let Some(target) = &item.optional_vars {
                        self.bare_starred_target(target);
                    }
                }
                for item in &with_stmt.items {
                    self.check_expr(&item.context_expr);
                    if let Some(target) = &item.optional_vars {
                        self.check_expr(target);
                    }
                }
                self.check_stmts(&with_stmt.body);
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
            | Stmt::IpyEscapeCommand(_) => self.check_other_stmt(stmt),
        }
    }

    /// Walks statements that introduce no scope or target validation of their own.
    fn check_other_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::Return(ret) => {
                if let Some(value) = &ret.value {
                    self.check_expr(value);
                }
            }
            Stmt::Delete(delete) => {
                for target in &delete.targets {
                    self.check_expr(target);
                }
            }
            Stmt::AugAssign(assign) => {
                self.check_expr(&assign.value);
                self.check_expr(&assign.target);
            }
            Stmt::While(while_stmt) => {
                self.check_expr(&while_stmt.test);
                self.check_stmts(&while_stmt.body);
                self.check_stmts(&while_stmt.orelse);
            }
            Stmt::If(if_stmt) => {
                self.check_expr(&if_stmt.test);
                self.check_stmts(&if_stmt.body);
                for clause in &if_stmt.elif_else_clauses {
                    if let Some(condition) = &clause.test {
                        self.check_expr(condition);
                    }
                    self.check_stmts(&clause.body);
                }
            }
            Stmt::Match(match_stmt) => {
                self.check_expr(&match_stmt.subject);
                for case in &match_stmt.cases {
                    self.check_pattern(&case.pattern);
                    if let Some(guard) = &case.guard {
                        self.check_expr(guard);
                    }
                    self.check_stmts(&case.body);
                }
            }
            Stmt::Raise(raise) => {
                if let Some(exc) = &raise.exc {
                    self.check_expr(exc);
                }
                if let Some(cause) = &raise.cause {
                    self.check_expr(cause);
                }
            }
            Stmt::Try(try_stmt) => {
                self.check_stmts(&try_stmt.body);
                for handler in &try_stmt.handlers {
                    let ExceptHandler::ExceptHandler(handler) = handler;
                    if let Some(ty) = &handler.type_ {
                        self.check_expr(ty);
                    }
                    self.check_stmts(&handler.body);
                }
                self.check_stmts(&try_stmt.orelse);
                self.check_stmts(&try_stmt.finalbody);
            }
            Stmt::Assert(assert_stmt) => {
                self.check_expr(&assert_stmt.test);
                if let Some(msg) = &assert_stmt.msg {
                    self.check_expr(msg);
                }
            }
            Stmt::Expr(expr_stmt) => self.check_expr(&expr_stmt.value),
            Stmt::FunctionDef(_)
            | Stmt::ClassDef(_)
            | Stmt::TypeAlias(_)
            | Stmt::Assign(_)
            | Stmt::AnnAssign(_)
            | Stmt::For(_)
            | Stmt::With(_)
            | Stmt::Import(_)
            | Stmt::ImportFrom(_)
            | Stmt::Global(_)
            | Stmt::Nonlocal(_)
            | Stmt::Pass(_)
            | Stmt::Break(_)
            | Stmt::Continue(_)
            | Stmt::IpyEscapeCommand(_) => {}
        }
    }

    /// Validates a comprehension expression and its nested generators.
    fn check_comprehension_expr(
        &mut self,
        generators: &'a [Comprehension],
        key: Option<&'a Expr>,
        value: &'a Expr,
    ) {
        let mut names = HashSet::new();
        for generator in generators {
            self.bare_starred_target(&generator.target);
            collect_target_names(&generator.target, &mut names, &mut self.expr_buf);
        }
        self.comprehensions.push(names);
        for generator in generators {
            self.check_expr(&generator.iter);
            self.check_expr(&generator.target);
            for condition in &generator.ifs {
                self.check_expr(condition);
            }
        }
        if let Some(key) = key {
            self.check_expr(key);
        }
        self.check_expr(value);
        let _finished_comprehension = self.comprehensions.pop();
    }

    /// Validates an expression and walks its children in AST order.
    fn check_expr(&mut self, expr: &'a Expr) {
        debug_assert!(
            self.scope().is_some(),
            "expression traversal always has an enclosing module or lexical scope"
        );
        match expr {
            Expr::ListComp(comp) => {
                self.check_comprehension_expr(&comp.generators, None, &comp.elt);
            }
            Expr::SetComp(comp) => {
                self.check_comprehension_expr(&comp.generators, None, &comp.elt);
            }
            Expr::DictComp(comp) => {
                self.check_comprehension_expr(&comp.generators, comp.key.as_deref(), &comp.value);
            }
            Expr::Generator(generator_expr) => {
                self.check_comprehension_expr(
                    &generator_expr.generators,
                    None,
                    &generator_expr.elt,
                );
            }
            Expr::Lambda(lambda) => {
                if let Some(parameters) = &lambda.parameters {
                    self.duplicate_parameters(parameters);
                    self.check_parameters(parameters);
                }
                // A lambda owns its bindings even when its body occurs inside a comprehension.
                let outer = std::mem::take(&mut self.comprehensions);
                self.check_expr(&lambda.body);
                self.comprehensions = outer;
            }
            Expr::Named(named) => {
                if let Expr::Name(target) = named.target.as_ref()
                    && self
                        .comprehensions
                        .iter()
                        .any(|names| names.contains(target.id.as_str()))
                {
                    self.report_declaration(
                        COMPREHENSION_REBIND,
                        ASSIGNMENT_EXPRESSION_CANNOT_REBIND_COMPREHENSION_VARIABLE,
                        target.range(),
                    );
                }
                self.check_expr(&named.value);
                self.check_expr(&named.target);
            }
            Expr::Call(call) => {
                self.duplicate_keywords(&call.arguments);
                self.check_expr(&call.func);
                self.check_arguments(&call.arguments);
            }
            Expr::BoolOp(_)
            | Expr::BinOp(_)
            | Expr::UnaryOp(_)
            | Expr::If(_)
            | Expr::Dict(_)
            | Expr::Set(_)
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
            | Expr::IpyEscapeCommand(_) => {
                let start = self.expr_buf.len();
                annotation::push_child_exprs(expr, &mut self.expr_buf);
                let end = self.expr_buf.len();
                for idx in start..end {
                    if let Some(&child) = self.expr_buf.get(idx) {
                        self.check_expr(child);
                    }
                }
                self.expr_buf.truncate(start);
            }
        }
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
        let mut state = DeclarationState {
            scopes: vec![scope],
            comprehensions: Vec::new(),
            errors: Vec::new(),
            expr_buf: Vec::new(),
        };
        state.check_stmts(&module.body);
        self.config.instruments.leave(mark, &[]);
        state.errors
    }
}
