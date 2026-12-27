//! Iterative expression, JSX, and class-body early-syntax helpers for `early_syntax`.

use super::super::schemas;
use super::early_syntax::{EarlySyntaxChecker, VisitTask};
use super::early_syntax_redecl::ScriptStrictness;
use oxc_ast::ast::{
    Argument, ArrayExpressionElement, AssignmentTarget, AssignmentTargetMaybeDefault,
    AssignmentTargetPattern, AssignmentTargetProperty, BindingPattern, ChainElement, ClassBody,
    ClassElement, Declaration, Expression, JSXAttributeItem, JSXAttributeValue, JSXChild,
    JSXElement, JSXExpression, MemberExpression, MethodDefinitionKind, ObjectPropertyKind,
    SimpleAssignmentTarget, Statement, TSModuleDeclaration, TSModuleDeclarationBody,
};
use oxc_ast::{
    match_assignment_target_pattern, match_expression, match_member_expression,
    match_simple_assignment_target,
};
use oxc_span::{GetSpan as _, Span};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::Flag;
use std::borrow::Cow;

/// Class member kind for ECMAScript/TypeScript duplicate-element validation.
#[derive(Clone, Copy, PartialEq, Eq)]
enum MemberKind {
    /// Regular class method.
    Method,
    /// Class getter (`get foo()`).
    Getter,
    /// Class setter (`set foo(v)`).
    Setter,
    /// Class field property.
    Property,
    /// Auto-accessor property.
    Accessor,
}

impl MemberKind {
    /// Whether this member is a getter or setter accessor method.
    #[inline]
    const fn is_getter_or_setter(self) -> Flag {
        if matches!(self, Self::Getter | Self::Setter) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Recorded class element identity used to detect duplicate class members.
#[derive(Clone, Copy)]
struct RecordedElement {
    /// Key span reported on redeclaration.
    span: Span,
    /// Whether the element has the `static` modifier.
    is_static: Flag,
    /// Whether the element key is a `#private` identifier.
    is_private: Flag,
    /// Element kind (`Method`, `Getter`, `Setter`, `Property`, `Accessor`).
    kind: MemberKind,
}

/// Outcome of classifying one `ClassElement` for duplicate-member checking.
enum ClassifiedElement<'a> {
    /// Element does not participate in duplicate-member tracking (constructor, overload, index sig).
    Skip,
    /// Named element participating in duplicate-member tracking.
    Named(Cow<'a, str>, RecordedElement),
}

/// Extract the name and metadata of one `ClassElement` matching Oxc's `ClassTableBuilder`.
fn classify_class_element<'a>(elem: &'a ClassElement<'a>) -> ClassifiedElement<'a> {
    match elem {
        ClassElement::PropertyDefinition(prop) => {
            prop.key.name().map_or(ClassifiedElement::Skip, |name| {
                ClassifiedElement::Named(
                    name,
                    RecordedElement {
                        span: prop.key.span(),
                        is_static: if prop.r#static {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        },
                        is_private: if prop.key.is_private_identifier() {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        },
                        kind: MemberKind::Property,
                    },
                )
            })
        }
        ClassElement::AccessorProperty(prop) => {
            prop.key.name().map_or(ClassifiedElement::Skip, |name| {
                ClassifiedElement::Named(
                    name,
                    RecordedElement {
                        span: prop.key.span(),
                        is_static: if prop.r#static {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        },
                        is_private: if prop.key.is_private_identifier() {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        },
                        kind: MemberKind::Accessor,
                    },
                )
            })
        }
        ClassElement::MethodDefinition(method) => {
            if method.kind.is_constructor() || method.value.is_typescript_syntax() {
                return ClassifiedElement::Skip;
            }
            method.key.name().map_or(ClassifiedElement::Skip, |name| {
                let kind = match method.kind {
                    MethodDefinitionKind::Method | MethodDefinitionKind::Constructor => {
                        MemberKind::Method
                    }
                    MethodDefinitionKind::Get => MemberKind::Getter,
                    MethodDefinitionKind::Set => MemberKind::Setter,
                };
                ClassifiedElement::Named(
                    name,
                    RecordedElement {
                        span: method.key.span(),
                        is_static: if method.r#static {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        },
                        is_private: if method.key.is_private_identifier() {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        },
                        kind,
                    },
                )
            })
        }
        ClassElement::StaticBlock(_) | ClassElement::TSIndexSignature(_) => ClassifiedElement::Skip,
    }
}

/// Check `ClassBody` for duplicate private or TypeScript class elements matching Oxc semantics.
pub(super) fn check_class_body(checker: &mut EarlySyntaxChecker<'_, '_>, body: &ClassBody<'_>) {
    if body.body.len() < 2 {
        return;
    }
    let is_ts = checker.source_type.is_typescript();
    let mut defined: FxHashMap<Cow<'_, str>, RecordedElement> =
        FxHashMap::with_capacity_and_hasher(body.body.len(), FxBuildHasher);
    for elem in &body.body {
        let ClassifiedElement::Named(name, cur) = classify_class_element(elem) else {
            continue;
        };
        if let Some(prev) = defined.insert(name, cur) {
            let pair_dup = cur.is_private == prev.is_private
                && if cur.kind.is_getter_or_setter() == Flag::Raised
                    && prev.kind.is_getter_or_setter() == Flag::Raised
                {
                    cur.kind == prev.kind || cur.is_static != prev.is_static
                } else {
                    true
                };
            let is_dup = if cur.is_private == Flag::Raised {
                pair_dup
            } else if is_ts {
                cur.is_static == prev.is_static && pair_dup
            } else {
                false
            };
            if is_dup {
                checker.out.push(schemas::byte_span(prev.span));
            }
        }
    }
}

/// Whether `stmt` inside a `TSModuleBlock` contributes no runtime instantiation.
fn is_stmt_non_instantiated<'a>(
    stmt: &'a Statement<'a>,
    nested: &mut Vec<&'a TSModuleDeclaration<'a>>,
) -> Flag {
    match stmt {
        Statement::TSTypeAliasDeclaration(_)
        | Statement::TSInterfaceDeclaration(_)
        | Statement::ImportDeclaration(_)
        | Statement::EmptyStatement(_) => Flag::Raised,
        Statement::TSEnumDeclaration(en) => {
            if en.r#const {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        Statement::TSModuleDeclaration(inner) => {
            nested.push(inner);
            Flag::Raised
        }
        Statement::ExportNamedDeclaration(exp) => {
            if exp.export_kind.is_type() {
                return Flag::Raised;
            }
            let Some(decl) = &exp.declaration else {
                return Flag::Raised;
            };
            match decl {
                Declaration::TSTypeAliasDeclaration(_) | Declaration::TSInterfaceDeclaration(_) => {
                    Flag::Raised
                }
                Declaration::TSEnumDeclaration(en) => {
                    if en.r#const {
                        Flag::Raised
                    } else {
                        Flag::Lowered
                    }
                }
                Declaration::TSModuleDeclaration(inner) => {
                    nested.push(inner);
                    Flag::Raised
                }
                Declaration::VariableDeclaration(_)
                | Declaration::FunctionDeclaration(_)
                | Declaration::ClassDeclaration(_)
                | Declaration::TSGlobalDeclaration(_)
                | Declaration::TSImportEqualsDeclaration(_) => Flag::Lowered,
            }
        }
        Statement::ExportAllDeclaration(exp) => {
            if exp.export_kind.is_type() {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        Statement::BlockStatement(_)
        | Statement::BreakStatement(_)
        | Statement::ContinueStatement(_)
        | Statement::DebuggerStatement(_)
        | Statement::DoWhileStatement(_)
        | Statement::ExpressionStatement(_)
        | Statement::ForInStatement(_)
        | Statement::ForOfStatement(_)
        | Statement::ForStatement(_)
        | Statement::IfStatement(_)
        | Statement::LabeledStatement(_)
        | Statement::ReturnStatement(_)
        | Statement::SwitchStatement(_)
        | Statement::ThrowStatement(_)
        | Statement::TryStatement(_)
        | Statement::WhileStatement(_)
        | Statement::WithStatement(_)
        | Statement::VariableDeclaration(_)
        | Statement::FunctionDeclaration(_)
        | Statement::ClassDeclaration(_)
        | Statement::TSGlobalDeclaration(_)
        | Statement::TSImportEqualsDeclaration(_)
        | Statement::ExportDefaultDeclaration(_)
        | Statement::TSExportAssignment(_)
        | Statement::TSNamespaceExportDeclaration(_) => Flag::Lowered,
    }
}

/// Scan one `TSModuleBlock`'s direct statements for runtime instantiation, queueing nested namespaces.
fn scan_module_block<'a>(
    stmts: &'a [Statement<'a>],
    nested: &mut Vec<&'a TSModuleDeclaration<'a>>,
) -> Flag {
    for stmt in stmts {
        if is_stmt_non_instantiated(stmt, nested) == Flag::Lowered {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Iteratively determine whether a `TSModuleDeclaration` is value-instantiated matching Oxc's binder.
pub(super) fn is_module_instantiated(decl: &TSModuleDeclaration<'_>) -> Flag {
    let mut stack = vec![decl];
    while let Some(cur) = stack.pop() {
        let Some(body) = &cur.body else {
            return Flag::Raised;
        };
        match body {
            TSModuleDeclarationBody::TSModuleDeclaration(inner) => stack.push(inner),
            TSModuleDeclarationBody::TSModuleBlock(block) => {
                if scan_module_block(&block.body, &mut stack) == Flag::Raised {
                    return Flag::Raised;
                }
            }
        }
    }
    Flag::Lowered
}

/// Push call/new argument expressions onto `checker.stack` in reverse source order.
fn push_arguments<'a>(checker: &mut EarlySyntaxChecker<'a, '_>, args: &'a [Argument<'a>]) {
    let strict = checker.strict;
    checker.stack.extend(
        args.iter()
            .rev()
            .filter_map(Argument::as_expression)
            .map(|arg_expr| VisitTask::Expr(arg_expr, strict)),
    );
}

/// Push child expressions of a `ChainElement` onto `checker.stack`.
fn push_chain_element<'a>(checker: &mut EarlySyntaxChecker<'a, '_>, chain: &'a ChainElement<'a>) {
    let strict = checker.strict;
    match chain {
        ChainElement::CallExpression(call) => {
            push_arguments(checker, &call.arguments);
            checker.stack.push(VisitTask::Expr(&call.callee, strict));
        }
        ChainElement::ComputedMemberExpression(mem) => {
            checker.stack.push(VisitTask::Expr(&mem.expression, strict));
            checker.stack.push(VisitTask::Expr(&mem.object, strict));
        }
        ChainElement::StaticMemberExpression(mem) => {
            checker.stack.push(VisitTask::Expr(&mem.object, strict));
        }
        ChainElement::PrivateFieldExpression(mem) => {
            checker.stack.push(VisitTask::Expr(&mem.object, strict));
        }
        ChainElement::TSNonNullExpression(non_null) => {
            checker
                .stack
                .push(VisitTask::Expr(&non_null.expression, strict));
        }
    }
}

/// Push child expressions from an `ArrayExpression` or `ObjectExpression`.
fn push_collection_expr<'a>(checker: &mut EarlySyntaxChecker<'a, '_>, expr: &'a Expression<'a>) {
    let strict = checker.strict;
    if let Expression::ArrayExpression(arr) = expr {
        for elem in arr.elements.iter().rev() {
            if let ArrayExpressionElement::SpreadElement(spread) = elem {
                checker
                    .stack
                    .push(VisitTask::Expr(&spread.argument, strict));
            } else if let Some(item) = elem.as_expression() {
                checker.stack.push(VisitTask::Expr(item, strict));
            } else {
                // Array elision hole has no nested expression.
            }
        }
    } else if let Expression::ObjectExpression(obj) = expr {
        for prop in obj.properties.iter().rev() {
            match prop {
                ObjectPropertyKind::ObjectProperty(item) => {
                    checker.stack.push(VisitTask::Expr(&item.value, strict));
                    if item.computed
                        && let Some(key_expr) = item.key.as_expression()
                    {
                        checker.stack.push(VisitTask::Expr(key_expr, strict));
                    }
                }
                ObjectPropertyKind::SpreadProperty(spread) => {
                    checker
                        .stack
                        .push(VisitTask::Expr(&spread.argument, strict));
                }
            }
        }
    } else {
        // Unreachable for callers passing only ArrayExpression or ObjectExpression.
    }
}

/// Push child expressions from member access or template expressions.
fn push_member_or_template<'a>(checker: &mut EarlySyntaxChecker<'a, '_>, expr: &'a Expression<'a>) {
    let strict = checker.strict;
    if let Expression::ComputedMemberExpression(mem) = expr {
        checker.stack.push(VisitTask::Expr(&mem.expression, strict));
        checker.stack.push(VisitTask::Expr(&mem.object, strict));
    } else if let Expression::StaticMemberExpression(mem) = expr {
        checker.stack.push(VisitTask::Expr(&mem.object, strict));
    } else if let Expression::PrivateFieldExpression(mem) = expr {
        checker.stack.push(VisitTask::Expr(&mem.object, strict));
    } else if let Expression::TemplateLiteral(tpl) = expr {
        checker.stack.extend(
            tpl.expressions
                .iter()
                .rev()
                .map(|item| VisitTask::Expr(item, strict)),
        );
    } else if let Expression::TaggedTemplateExpression(tagged) = expr {
        checker.stack.extend(
            tagged
                .quasi
                .expressions
                .iter()
                .rev()
                .map(|item| VisitTask::Expr(item, strict)),
        );
        checker.stack.push(VisitTask::Expr(&tagged.tag, strict));
    } else {
        // Unreachable for callers passing only member or template variants.
    }
}

/// Push the underlying expression of a `JSXExpression` if non-empty.
fn push_jsx_expr<'a>(checker: &mut EarlySyntaxChecker<'a, '_>, expr: &'a JSXExpression<'a>) {
    let strict = checker.strict;
    match expr {
        JSXExpression::EmptyExpression(_) => {}
        match_expression!(JSXExpression) => {
            checker
                .stack
                .push(VisitTask::Expr(expr.to_expression(), strict));
        }
    }
}

/// Push JSX expression containers and children onto `checker.stack`.
pub(super) fn push_jsx_children<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    children: &'a [JSXChild<'a>],
) {
    let strict = checker.strict;
    for child in children.iter().rev() {
        match child {
            JSXChild::Element(elem) => checker.stack.push(VisitTask::JsxElement(elem, strict)),
            JSXChild::Fragment(frag) => checker.stack.push(VisitTask::JsxFragment(frag, strict)),
            JSXChild::ExpressionContainer(container) => {
                push_jsx_expr(checker, &container.expression);
            }
            JSXChild::Spread(spread) => {
                checker
                    .stack
                    .push(VisitTask::Expr(&spread.expression, strict));
            }
            JSXChild::Text(_) => {}
        }
    }
}

/// Push JSX element attribute expressions and children onto `checker.stack`.
pub(super) fn visit_jsx_element<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    elem: &'a JSXElement<'a>,
) {
    let strict = checker.strict;
    push_jsx_children(checker, &elem.children);
    for attr in elem.opening_element.attributes.iter().rev() {
        match attr {
            JSXAttributeItem::Attribute(item) => {
                if let Some(val) = &item.value {
                    match val {
                        JSXAttributeValue::ExpressionContainer(container) => {
                            push_jsx_expr(checker, &container.expression);
                        }
                        JSXAttributeValue::Element(child) => {
                            checker.stack.push(VisitTask::JsxElement(child, strict));
                        }
                        JSXAttributeValue::Fragment(child) => {
                            checker.stack.push(VisitTask::JsxFragment(child, strict));
                        }
                        JSXAttributeValue::StringLiteral(_) => {}
                    }
                }
            }
            JSXAttributeItem::SpreadAttribute(spread) => {
                checker
                    .stack
                    .push(VisitTask::Expr(&spread.argument, strict));
            }
        }
    }
}

/// Push the wrapped child expression of a TypeScript type-wrapper expression.
fn push_ts_wrapper_expr<'a>(checker: &mut EarlySyntaxChecker<'a, '_>, expr: &'a Expression<'a>) {
    let strict = checker.strict;
    let inner = if let Expression::TSAsExpression(cast) = expr {
        &cast.expression
    } else if let Expression::TSSatisfiesExpression(cast) = expr {
        &cast.expression
    } else if let Expression::TSTypeAssertion(cast) = expr {
        &cast.expression
    } else if let Expression::TSNonNullExpression(non_null) = expr {
        &non_null.expression
    } else if let Expression::TSInstantiationExpression(inst) = expr {
        &inst.expression
    } else {
        return;
    };
    checker.stack.push(VisitTask::Expr(inner, strict));
}

/// Push child expressions/statements of `expr` that can contain classes, functions, JSX, or `with`.
pub(super) fn push_expr_children<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    expr: &'a Expression<'a>,
) {
    let strict: ScriptStrictness = checker.strict;
    match expr {
        Expression::FunctionExpression(func) => {
            checker.stack.push(VisitTask::Function(func, strict));
        }
        Expression::ClassExpression(class) => checker.stack.push(VisitTask::Class(class)),
        Expression::ArrowFunctionExpression(arrow) => {
            checker.stack.push(VisitTask::Arrow(arrow, strict));
        }
        Expression::JSXElement(elem) => checker.stack.push(VisitTask::JsxElement(elem, strict)),
        Expression::JSXFragment(frag) => checker.stack.push(VisitTask::JsxFragment(frag, strict)),
        Expression::ParenthesizedExpression(paren) => {
            checker
                .stack
                .push(VisitTask::Expr(&paren.expression, strict));
        }
        Expression::UnaryExpression(unary) => {
            checker.stack.push(VisitTask::Expr(&unary.argument, strict));
        }
        Expression::AwaitExpression(await_expr) => {
            checker
                .stack
                .push(VisitTask::Expr(&await_expr.argument, strict));
        }
        Expression::YieldExpression(yield_expr) => {
            if let Some(arg) = &yield_expr.argument {
                checker.stack.push(VisitTask::Expr(arg, strict));
            }
        }
        Expression::BinaryExpression(bin) => {
            checker.stack.push(VisitTask::Expr(&bin.right, strict));
            checker.stack.push(VisitTask::Expr(&bin.left, strict));
        }
        Expression::LogicalExpression(log) => {
            checker.stack.push(VisitTask::Expr(&log.right, strict));
            checker.stack.push(VisitTask::Expr(&log.left, strict));
        }
        Expression::ConditionalExpression(cond) => {
            checker.stack.push(VisitTask::Expr(&cond.alternate, strict));
            checker
                .stack
                .push(VisitTask::Expr(&cond.consequent, strict));
            checker.stack.push(VisitTask::Expr(&cond.test, strict));
        }
        Expression::AssignmentExpression(assign) => {
            checker.stack.push(VisitTask::Expr(&assign.right, strict));
            checker
                .stack
                .push(VisitTask::AssignTarget(&assign.left, strict));
        }
        Expression::SequenceExpression(seq) => {
            checker.stack.extend(
                seq.expressions
                    .iter()
                    .rev()
                    .map(|item| VisitTask::Expr(item, strict)),
            );
        }
        Expression::CallExpression(call) => {
            push_arguments(checker, &call.arguments);
            checker.stack.push(VisitTask::Expr(&call.callee, strict));
        }
        Expression::NewExpression(call) => {
            push_arguments(checker, &call.arguments);
            checker.stack.push(VisitTask::Expr(&call.callee, strict));
        }
        Expression::ArrayExpression(_) | Expression::ObjectExpression(_) => {
            push_collection_expr(checker, expr);
        }
        Expression::ChainExpression(chain) => push_chain_element(checker, &chain.expression),
        Expression::ComputedMemberExpression(_)
        | Expression::StaticMemberExpression(_)
        | Expression::PrivateFieldExpression(_)
        | Expression::TemplateLiteral(_)
        | Expression::TaggedTemplateExpression(_) => push_member_or_template(checker, expr),
        Expression::TSAsExpression(_)
        | Expression::TSSatisfiesExpression(_)
        | Expression::TSTypeAssertion(_)
        | Expression::TSNonNullExpression(_)
        | Expression::TSInstantiationExpression(_) => push_ts_wrapper_expr(checker, expr),
        Expression::BooleanLiteral(_)
        | Expression::NullLiteral(_)
        | Expression::NumericLiteral(_)
        | Expression::BigIntLiteral(_)
        | Expression::RegExpLiteral(_)
        | Expression::StringLiteral(_)
        | Expression::Identifier(_)
        | Expression::Super(_)
        | Expression::ImportExpression(_)
        | Expression::ThisExpression(_)
        | Expression::UpdateExpression(_)
        | Expression::PrivateInExpression(_)
        | Expression::ImportMeta(_)
        | Expression::NewTarget(_)
        | Expression::V8IntrinsicExpression(_) => {}
    }
}

/// Push nested default expressions and computed property keys inside a `BindingPattern`.
pub(super) fn push_binding_pattern_children<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    pat: &'a BindingPattern<'a>,
) {
    let strict = checker.strict;
    match pat {
        BindingPattern::BindingIdentifier(_) => {}
        BindingPattern::AssignmentPattern(assign) => {
            checker.stack.push(VisitTask::Expr(&assign.right, strict));
            checker
                .stack
                .push(VisitTask::BindingPat(&assign.left, strict));
        }
        BindingPattern::ObjectPattern(obj) => {
            if let Some(rest) = &obj.rest {
                checker
                    .stack
                    .push(VisitTask::BindingPat(&rest.argument, strict));
            }
            for prop in obj.properties.iter().rev() {
                checker
                    .stack
                    .push(VisitTask::BindingPat(&prop.value, strict));
                if prop.computed
                    && let Some(key_expr) = prop.key.as_expression()
                {
                    checker.stack.push(VisitTask::Expr(key_expr, strict));
                }
            }
        }
        BindingPattern::ArrayPattern(arr) => {
            if let Some(rest) = &arr.rest {
                checker
                    .stack
                    .push(VisitTask::BindingPat(&rest.argument, strict));
            }
            checker.stack.extend(
                arr.elements
                    .iter()
                    .rev()
                    .flatten()
                    .map(|elem| VisitTask::BindingPat(elem, strict)),
            );
        }
    }
}

/// Push child expressions from a `MemberExpression` inside an assignment target.
fn push_member_target<'a>(checker: &mut EarlySyntaxChecker<'a, '_>, mem: &'a MemberExpression<'a>) {
    let strict = checker.strict;
    match mem {
        MemberExpression::ComputedMemberExpression(comp) => {
            checker
                .stack
                .push(VisitTask::Expr(&comp.expression, strict));
            checker.stack.push(VisitTask::Expr(&comp.object, strict));
        }
        MemberExpression::StaticMemberExpression(stat) => {
            checker.stack.push(VisitTask::Expr(&stat.object, strict));
        }
        MemberExpression::PrivateFieldExpression(priv_mem) => {
            checker
                .stack
                .push(VisitTask::Expr(&priv_mem.object, strict));
        }
    }
}

/// Push child tasks from an `AssignmentTargetMaybeDefault`.
fn push_target_maybe_default<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    target: &'a AssignmentTargetMaybeDefault<'a>,
) {
    let strict = checker.strict;
    if let AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(with_def) = target {
        checker.stack.push(VisitTask::Expr(&with_def.init, strict));
        checker
            .stack
            .push(VisitTask::AssignTarget(&with_def.binding, strict));
    } else if let Some(inner) = target.as_assignment_target() {
        checker.stack.push(VisitTask::AssignTarget(inner, strict));
    } else {
        // Exhausted `AssignmentTargetMaybeDefault` variants.
    }
}

/// Push nested default initializers, computed keys, and member expressions in an `AssignmentTarget`.
pub(super) fn push_assignment_target_children<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    target: &'a AssignmentTarget<'a>,
) {
    let strict = checker.strict;
    match target {
        match_simple_assignment_target!(AssignmentTarget) => {
            let simple = target.to_simple_assignment_target();
            match simple {
                SimpleAssignmentTarget::AssignmentTargetIdentifier(_) => {}
                SimpleAssignmentTarget::TSAsExpression(cast) => {
                    checker
                        .stack
                        .push(VisitTask::Expr(&cast.expression, strict));
                }
                SimpleAssignmentTarget::TSSatisfiesExpression(cast) => {
                    checker
                        .stack
                        .push(VisitTask::Expr(&cast.expression, strict));
                }
                SimpleAssignmentTarget::TSNonNullExpression(non_null) => {
                    checker
                        .stack
                        .push(VisitTask::Expr(&non_null.expression, strict));
                }
                SimpleAssignmentTarget::TSTypeAssertion(cast) => {
                    checker
                        .stack
                        .push(VisitTask::Expr(&cast.expression, strict));
                }
                match_member_expression!(SimpleAssignmentTarget) => {
                    push_member_target(checker, simple.to_member_expression());
                }
            }
        }
        match_assignment_target_pattern!(AssignmentTarget) => {
            match target.to_assignment_target_pattern() {
                AssignmentTargetPattern::ArrayAssignmentTarget(arr) => {
                    if let Some(rest) = &arr.rest {
                        checker
                            .stack
                            .push(VisitTask::AssignTarget(&rest.target, strict));
                    }
                    for elem in arr.elements.iter().rev().flatten() {
                        push_target_maybe_default(checker, elem);
                    }
                }
                AssignmentTargetPattern::ObjectAssignmentTarget(obj) => {
                    if let Some(rest) = &obj.rest {
                        checker
                            .stack
                            .push(VisitTask::AssignTarget(&rest.target, strict));
                    }
                    for prop in obj.properties.iter().rev() {
                        match prop {
                            AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(item) => {
                                if let Some(init) = &item.init {
                                    checker.stack.push(VisitTask::Expr(init, strict));
                                }
                            }
                            AssignmentTargetProperty::AssignmentTargetPropertyProperty(item) => {
                                push_target_maybe_default(checker, &item.binding);
                                if item.computed
                                    && let Some(key_expr) = item.name.as_expression()
                                {
                                    checker.stack.push(VisitTask::Expr(key_expr, strict));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
