//! Annotation scopes: named expressions are restricted in deferred and generic annotations.
use super::super::constants::{NAMED_EXPRESSION_IN_ANNOTATION_MESSAGE, PARSER_ERROR};
use super::super::types::{
    DeferredAnnotations, FutureAnnotations, GenericScope, SemanticSyntaxDiagnostic,
};
use super::{RuffPasses, RuffReader};
use ruff_python_ast::{
    AnyParameterRef, Arguments, Comprehension, DictItem, ExceptHandler, Expr, FStringPartRef,
    InterpolatedStringElement, ModModule, PythonVersion, Stmt, TypeParam, TypeParams,
};
use ruff_text_size::Ranged as _;
use ryo_language::DiagnosticPhase;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::TreeImpact;

/// Mutable pass state accumulated while validating deferred and generic annotation scopes.
struct AnnotationState<'a> {
    /// Whether a valid module-prefix future statement enables postponed annotations.
    future_annotations: FutureAnnotations,
    /// Whether the configured language version uses native deferred annotations.
    deferred_runtime_annotations: DeferredAnnotations,
    /// Language validity diagnostics accumulated without discarding the parsed tree.
    errors: Vec<SemanticSyntaxDiagnostic>,
    /// Reusable stack for iterative expression traversal.
    stack: Vec<&'a Expr>,
}

/// Pushes child expressions of an interpolated string element onto `out` in AST visit order.
fn push_interpolated_exprs<'a>(element: &'a InterpolatedStringElement, out: &mut Vec<&'a Expr>) {
    if let InterpolatedStringElement::Interpolation(interpolation) = element {
        out.push(&interpolation.expression);
        if let Some(format_spec) = &interpolation.format_spec {
            for part in &format_spec.elements {
                push_interpolated_exprs(part, out);
            }
        }
    }
}

/// Pushes child expressions of a comprehension generator clause onto `out` in AST visit order.
fn push_comprehension_exprs<'a>(comprehension: &'a Comprehension, out: &mut Vec<&'a Expr>) {
    out.push(&comprehension.iter);
    out.push(&comprehension.target);
    out.extend(comprehension.ifs.iter());
}

/// Pushes child expressions of call arguments onto `out` in AST visit order.
fn push_argument_exprs<'a>(arguments: &'a Arguments, out: &mut Vec<&'a Expr>) {
    out.extend(arguments.args.iter());
    out.extend(arguments.keywords.iter().map(|keyword| &keyword.value));
}

/// Pushes child expressions of container, comprehension, and interpolated-string `expr` variants.
fn push_compound_exprs<'a>(expr: &'a Expr, out: &mut Vec<&'a Expr>) {
    match expr {
        Expr::Dict(dict) => {
            for DictItem { key, value } in &dict.items {
                if let Some(key) = key {
                    out.push(key);
                }
                out.push(value);
            }
        }
        Expr::Set(set) => out.extend(set.elts.iter()),
        Expr::ListComp(comp) => {
            for generator in &comp.generators {
                push_comprehension_exprs(generator, out);
            }
            out.push(&comp.elt);
        }
        Expr::SetComp(comp) => {
            for generator in &comp.generators {
                push_comprehension_exprs(generator, out);
            }
            out.push(&comp.elt);
        }
        Expr::DictComp(comp) => {
            for generator in &comp.generators {
                push_comprehension_exprs(generator, out);
            }
            if let Some(key) = &comp.key {
                out.push(key);
            }
            out.push(&comp.value);
        }
        Expr::Generator(generator_expr) => {
            for generator in &generator_expr.generators {
                push_comprehension_exprs(generator, out);
            }
            out.push(&generator_expr.elt);
        }
        Expr::FString(f_string) => {
            for part in &f_string.value {
                if let FStringPartRef::FString(part) = part {
                    for element in &part.elements {
                        push_interpolated_exprs(element, out);
                    }
                }
            }
        }
        Expr::TString(t_string) => {
            for part in &t_string.value {
                for element in &part.elements {
                    push_interpolated_exprs(element, out);
                }
            }
        }
        Expr::List(list) => out.extend(list.elts.iter()),
        Expr::Tuple(tuple) => out.extend(tuple.elts.iter()),
        Expr::BoolOp(_)
        | Expr::Named(_)
        | Expr::BinOp(_)
        | Expr::UnaryOp(_)
        | Expr::Lambda(_)
        | Expr::If(_)
        | Expr::Await(_)
        | Expr::Yield(_)
        | Expr::YieldFrom(_)
        | Expr::Compare(_)
        | Expr::Call(_)
        | Expr::Attribute(_)
        | Expr::Subscript(_)
        | Expr::Starred(_)
        | Expr::Slice(_)
        | Expr::StringLiteral(_)
        | Expr::BytesLiteral(_)
        | Expr::NumberLiteral(_)
        | Expr::BooleanLiteral(_)
        | Expr::NoneLiteral(_)
        | Expr::EllipsisLiteral(_)
        | Expr::Name(_)
        | Expr::IpyEscapeCommand(_) => {}
    }
}

/// Pushes every direct child expression of `expr` onto `out` in `ruff_python_ast::visitor::walk_expr` order.
pub(super) fn push_child_exprs<'a>(expr: &'a Expr, out: &mut Vec<&'a Expr>) {
    match expr {
        Expr::BoolOp(bool_op) => out.extend(bool_op.values.iter()),
        Expr::Named(named) => {
            out.push(&named.value);
            out.push(&named.target);
        }
        Expr::BinOp(bin_op) => {
            out.push(&bin_op.left);
            out.push(&bin_op.right);
        }
        Expr::UnaryOp(unary) => out.push(&unary.operand),
        Expr::Lambda(lambda) => {
            if let Some(parameters) = &lambda.parameters {
                out.extend(
                    parameters
                        .iter_non_variadic_params()
                        .filter_map(|param| param.default.as_deref()),
                );
                out.extend(
                    parameters
                        .iter()
                        .map(AnyParameterRef::as_parameter)
                        .filter_map(|param| param.annotation.as_deref()),
                );
            }
            out.push(&lambda.body);
        }
        Expr::If(if_expr) => {
            out.push(&if_expr.test);
            out.push(&if_expr.body);
            out.push(&if_expr.orelse);
        }
        Expr::Await(await_expr) => out.push(&await_expr.value),
        Expr::Yield(yield_expr) => {
            if let Some(value) = &yield_expr.value {
                out.push(value);
            }
        }
        Expr::YieldFrom(yield_from) => out.push(&yield_from.value),
        Expr::Compare(compare) => {
            out.push(compare.first_operand());
            out.extend(compare.comparators());
        }
        Expr::Call(call) => {
            out.push(&call.func);
            push_argument_exprs(&call.arguments, out);
        }
        Expr::Attribute(attribute) => out.push(&attribute.value),
        Expr::Subscript(subscript) => {
            out.push(&subscript.value);
            out.push(&subscript.slice);
        }
        Expr::Starred(starred) => out.push(&starred.value),
        Expr::Slice(slice) => {
            if let Some(lower) = &slice.lower {
                out.push(lower);
            }
            if let Some(upper) = &slice.upper {
                out.push(upper);
            }
            if let Some(step) = &slice.step {
                out.push(step);
            }
        }
        Expr::Dict(_)
        | Expr::Set(_)
        | Expr::ListComp(_)
        | Expr::SetComp(_)
        | Expr::DictComp(_)
        | Expr::Generator(_)
        | Expr::FString(_)
        | Expr::TString(_)
        | Expr::List(_)
        | Expr::Tuple(_) => push_compound_exprs(expr, out),
        Expr::StringLiteral(_)
        | Expr::BytesLiteral(_)
        | Expr::NumberLiteral(_)
        | Expr::BooleanLiteral(_)
        | Expr::NoneLiteral(_)
        | Expr::EllipsisLiteral(_)
        | Expr::Name(_)
        | Expr::IpyEscapeCommand(_) => {}
    }
}

/// Walks every sub-expression of `root` inside a restricted annotation scope in AST order,
/// reporting any `Expr::Named` outside nested lambda bodies.
fn check_restricted_expr<'a>(root: &'a Expr, state: &mut AnnotationState<'a>) {
    state.stack.clear();
    state.stack.push(root);
    while let Some(expr) = state.stack.pop() {
        let mark = state.stack.len();
        match expr {
            Expr::Lambda(lambda) => {
                if let Some(parameters) = &lambda.parameters {
                    state.stack.extend(
                        parameters
                            .iter_non_variadic_params()
                            .filter_map(|parameter| parameter.default.as_deref()),
                    );
                }
                // A lambda body introduces a nested scope; its defaults stay in the annotation scope.
            }
            Expr::Named(named) => {
                state.errors.push(SemanticSyntaxDiagnostic {
                    message: NAMED_EXPRESSION_IN_ANNOTATION_MESSAGE.into(),
                    range: named.range(),
                    code: PARSER_ERROR,
                    phase: DiagnosticPhase::Parse,
                    // This language validity error preserves the accepted AST and complete
                    // token stream; diagnostics and usable syntax facts coexist.
                    impact: TreeImpact::Preserved,
                });
                state.stack.push(&named.value);
                state.stack.push(&named.target);
            }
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
            | Expr::Call(_)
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
            | Expr::IpyEscapeCommand(_) => push_child_exprs(expr, &mut state.stack),
        }
        if let Some(pushed) = state.stack.get_mut(mark..) {
            pushed.reverse();
        }
    }
}

/// Checks an annotation when its language scope imposes the restricted grammar.
fn check_annotation<'a>(
    expression: &'a Expr,
    generic: GenericScope,
    state: &mut AnnotationState<'a>,
) {
    if state.future_annotations.0 || state.deferred_runtime_annotations.0 || generic.0 {
        check_restricted_expr(expression, state);
    }
}

/// Checks bounds and defaults of PEP 695 type parameters.
fn check_type_params<'a>(type_params: &'a TypeParams, state: &mut AnnotationState<'a>) {
    for type_param in &type_params.type_params {
        if let TypeParam::TypeVar(variable) = type_param
            && let Some(bound) = &variable.bound
        {
            check_restricted_expr(bound, state);
        }
        if let Some(default) = type_param.default() {
            check_restricted_expr(default, state);
        }
    }
}

/// Checks statements in module/block order for restricted annotation scopes.
fn check_annotation_stmts<'a>(stmts: &'a [Stmt], state: &mut AnnotationState<'a>) {
    for stmt in stmts {
        match stmt {
            Stmt::FunctionDef(function) => {
                let generic = GenericScope(function.type_params.is_some());
                for parameter in function.parameters.iter_non_variadic_params() {
                    if let Some(annotation) = parameter.annotation() {
                        check_annotation(annotation, generic, state);
                    }
                }
                for parameter in [&function.parameters.vararg, &function.parameters.kwarg]
                    .into_iter()
                    .flatten()
                {
                    if let Some(annotation) = parameter.annotation() {
                        check_annotation(annotation, generic, state);
                    }
                }
                if let Some(returns) = function.returns.as_deref() {
                    check_annotation(returns, generic, state);
                }
                if let Some(type_params) = &function.type_params {
                    check_type_params(type_params, state);
                }
                check_annotation_stmts(&function.body, state);
            }
            Stmt::ClassDef(class) => {
                if class.type_params.is_some()
                    && let Some(arguments) = &class.arguments
                {
                    for argument in &arguments.args {
                        check_restricted_expr(argument, state);
                    }
                    for keyword in &arguments.keywords {
                        check_restricted_expr(&keyword.value, state);
                    }
                }
                if let Some(type_params) = &class.type_params {
                    check_type_params(type_params, state);
                }
                check_annotation_stmts(&class.body, state);
            }
            Stmt::AnnAssign(assignment) => {
                if state.future_annotations.0 || state.deferred_runtime_annotations.0 {
                    check_restricted_expr(&assignment.annotation, state);
                }
            }
            Stmt::TypeAlias(alias) => {
                check_restricted_expr(&alias.value, state);
                if let Some(type_params) = &alias.type_params {
                    check_type_params(type_params, state);
                }
            }
            Stmt::For(for_stmt) => {
                check_annotation_stmts(&for_stmt.body, state);
                check_annotation_stmts(&for_stmt.orelse, state);
            }
            Stmt::While(while_stmt) => {
                check_annotation_stmts(&while_stmt.body, state);
                check_annotation_stmts(&while_stmt.orelse, state);
            }
            Stmt::If(if_stmt) => {
                check_annotation_stmts(&if_stmt.body, state);
                for clause in &if_stmt.elif_else_clauses {
                    check_annotation_stmts(&clause.body, state);
                }
            }
            Stmt::With(with_stmt) => check_annotation_stmts(&with_stmt.body, state),
            Stmt::Match(match_stmt) => {
                for case in &match_stmt.cases {
                    check_annotation_stmts(&case.body, state);
                }
            }
            Stmt::Try(try_stmt) => {
                check_annotation_stmts(&try_stmt.body, state);
                for handler in &try_stmt.handlers {
                    let ExceptHandler::ExceptHandler(handler) = handler;
                    check_annotation_stmts(&handler.body, state);
                }
                check_annotation_stmts(&try_stmt.orelse, state);
                check_annotation_stmts(&try_stmt.finalbody, state);
            }
            Stmt::ImportFrom(_)
            | Stmt::Return(_)
            | Stmt::Delete(_)
            | Stmt::Assign(_)
            | Stmt::AugAssign(_)
            | Stmt::Raise(_)
            | Stmt::Assert(_)
            | Stmt::Import(_)
            | Stmt::Global(_)
            | Stmt::Nonlocal(_)
            | Stmt::Expr(_)
            | Stmt::Pass(_)
            | Stmt::Break(_)
            | Stmt::Continue(_)
            | Stmt::IpyEscapeCommand(_) => {}
        }
    }
}

/// Checks named expressions in annotations under the active Python version.
pub(in super::super) trait AnnotationCheckServicePort {
    /// Checks named expressions in annotations under the active Python version.
    fn annotations(
        &self,
        module: &ModModule,
        target_version: PythonVersion,
        future_annotations: FutureAnnotations,
    ) -> Vec<SemanticSyntaxDiagnostic>;
}

impl<I: Instruments, N, G, T, H> AnnotationCheckServicePort
    for RuffReader<'_, RuffPasses<I, N, G>, T, H>
{
    fn annotations(
        &self,
        module: &ModModule,
        target_version: PythonVersion,
        future_annotations: FutureAnnotations,
    ) -> Vec<SemanticSyntaxDiagnostic> {
        let mark = self.config.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RuffPasses.annotations)
        )));
        let mut state = AnnotationState {
            future_annotations,
            deferred_runtime_annotations: DeferredAnnotations(
                target_version > PythonVersion::PY313,
            ),
            errors: Vec::new(),
            stack: Vec::new(),
        };
        check_annotation_stmts(&module.body, &mut state);
        self.config.instruments.leave(mark, &[]);
        state.errors
    }
}
