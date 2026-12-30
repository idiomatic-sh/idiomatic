//! Iterative expression, pattern, assignment-target, and JSX early-syntax helpers.

use super::early_syntax_redecl::ScriptStrictness;
use super::early_syntax_state::{EarlySyntaxChecker, VisitTask};
use crate::domain::nodes::types::Node;
use oxc_ast::ast::{
    Argument, ArrayExpressionElement, AssignmentTarget, AssignmentTargetMaybeDefault,
    AssignmentTargetPattern, AssignmentTargetProperty, BindingPattern, ChainElement, Expression,
    JSXAttributeItem, JSXAttributeName, JSXAttributeValue, JSXChild, JSXElement, JSXExpression,
    MemberExpression, ObjectAssignmentTarget, ObjectPropertyKind, SimpleAssignmentTarget,
};
use oxc_ast::{
    AstKind, match_assignment_target_pattern, match_expression, match_member_expression,
    match_simple_assignment_target,
};

/// Push call/new argument expressions (including spread arguments) onto `checker.stack` in reverse source order.
pub(super) fn push_arguments<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    args: &'a [Argument<'a>],
) {
    let strict = checker.strict;
    for arg in args.iter().rev() {
        let expr = match arg {
            Argument::SpreadElement(spread) => {
                checker.present.mark(Node::SpreadElement);
                &spread.argument
            }
            match_expression!(Argument) => arg.to_expression(),
        };
        checker.stack.push(VisitTask::Expr(expr, strict));
    }
}

/// Push child expressions of a `ChainElement` onto `checker.stack`.
pub(super) fn push_chain_element<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    chain: &'a ChainElement<'a>,
) {
    let strict = checker.strict;
    match chain {
        ChainElement::CallExpression(call) => {
            checker.present.mark(Node::CallExpression);
            if let Some(item) = call.type_arguments.as_deref() {
                checker
                    .present
                    .mark_subtree(AstKind::TSTypeParameterInstantiation(item));
            }
            push_arguments(checker, &call.arguments);
            checker.stack.push(VisitTask::Expr(&call.callee, strict));
        }
        ChainElement::ComputedMemberExpression(mem) => {
            checker.present.mark(Node::MemberExpression);
            checker.stack.push(VisitTask::Expr(&mem.expression, strict));
            checker.stack.push(VisitTask::Expr(&mem.object, strict));
        }
        ChainElement::StaticMemberExpression(mem) => {
            checker.present.mark(Node::MemberExpression);
            checker.present.mark(Node::Identifier);
            checker.stack.push(VisitTask::Expr(&mem.object, strict));
        }
        ChainElement::PrivateFieldExpression(mem) => {
            checker.present.mark(Node::MemberExpression);
            checker.present.mark(Node::PrivateIdentifier);
            checker.stack.push(VisitTask::Expr(&mem.object, strict));
        }
        ChainElement::TSNonNullExpression(non_null) => {
            checker.present.mark(Node::TSNonNullExpression);
            checker
                .stack
                .push(VisitTask::Expr(&non_null.expression, strict));
        }
    }
}

/// Push child expressions from an `ArrayExpression` or `ObjectExpression`.
pub(super) fn push_collection_expr<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    expr: &'a Expression<'a>,
) {
    let strict = checker.strict;
    if let Expression::ArrayExpression(arr) = expr {
        checker.present.mark(Node::ArrayExpression);
        for elem in arr.elements.iter().rev() {
            match elem {
                ArrayExpressionElement::SpreadElement(spread) => {
                    checker.present.mark(Node::SpreadElement);
                    checker
                        .stack
                        .push(VisitTask::Expr(&spread.argument, strict));
                }
                ArrayExpressionElement::Elision(_) => {}
                match_expression!(ArrayExpressionElement) => {
                    checker
                        .stack
                        .push(VisitTask::Expr(elem.to_expression(), strict));
                }
            }
        }
    } else if let Expression::ObjectExpression(obj) = expr {
        checker.present.mark(Node::ObjectExpression);
        for prop in obj.properties.iter().rev() {
            match prop {
                ObjectPropertyKind::ObjectProperty(item) => {
                    checker.present.mark(Node::Property);
                    checker.stack.push(VisitTask::Expr(&item.value, strict));
                    if item.computed {
                        if let Some(key_expr) = item.key.as_expression() {
                            checker.stack.push(VisitTask::Expr(key_expr, strict));
                        }
                    } else {
                        checker.present.mark_non_computed_prop_key(&item.key);
                    }
                }
                ObjectPropertyKind::SpreadProperty(spread) => {
                    checker.present.mark(Node::SpreadElement);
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
pub(super) fn push_member_or_template<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    expr: &'a Expression<'a>,
) {
    let strict = checker.strict;
    if let Expression::ComputedMemberExpression(mem) = expr {
        checker.present.mark(Node::MemberExpression);
        checker.stack.push(VisitTask::Expr(&mem.expression, strict));
        checker.stack.push(VisitTask::Expr(&mem.object, strict));
    } else if let Expression::StaticMemberExpression(mem) = expr {
        checker.present.mark(Node::MemberExpression);
        checker.present.mark(Node::Identifier);
        checker.stack.push(VisitTask::Expr(&mem.object, strict));
    } else if let Expression::PrivateFieldExpression(mem) = expr {
        checker.present.mark(Node::MemberExpression);
        checker.present.mark(Node::PrivateIdentifier);
        checker.stack.push(VisitTask::Expr(&mem.object, strict));
    } else if let Expression::TemplateLiteral(tpl) = expr {
        checker.present.mark(Node::TemplateLiteral);
        if !tpl.quasis.is_empty() {
            checker.present.mark(Node::TemplateElement);
        }
        checker.stack.extend(
            tpl.expressions
                .iter()
                .rev()
                .map(|item| VisitTask::Expr(item, strict)),
        );
    } else if let Expression::TaggedTemplateExpression(tagged) = expr {
        checker.present.mark(Node::TaggedTemplateExpression);
        if let Some(item) = tagged.type_arguments.as_deref() {
            checker
                .present
                .mark_subtree(AstKind::TSTypeParameterInstantiation(item));
        }
        checker.present.mark(Node::TemplateLiteral);
        if !tagged.quasi.quasis.is_empty() {
            checker.present.mark(Node::TemplateElement);
        }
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
pub(super) fn push_jsx_expr<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    expr: &'a JSXExpression<'a>,
) {
    let strict = checker.strict;
    match expr {
        JSXExpression::EmptyExpression(_) => checker.present.mark(Node::JSXEmptyExpression),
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
                checker.present.mark(Node::JSXExpressionContainer);
                push_jsx_expr(checker, &container.expression);
            }
            JSXChild::Spread(spread) => {
                checker.present.mark(Node::JSXSpreadChild);
                checker
                    .stack
                    .push(VisitTask::Expr(&spread.expression, strict));
            }
            JSXChild::Text(_) => checker.present.mark(Node::JSXText),
        }
    }
}

/// Push JSX element attribute expressions and children onto `checker.stack`.
pub(super) fn visit_jsx_element<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    elem: &'a JSXElement<'a>,
) {
    let strict = checker.strict;
    checker.present.mark(Node::JSXElement);
    checker.present.mark(Node::JSXOpeningElement);
    checker.present.mark_jsx_name(&elem.opening_element.name);
    if let Some(item) = elem.opening_element.type_arguments.as_deref() {
        checker
            .present
            .mark_subtree(AstKind::TSTypeParameterInstantiation(item));
    }
    if let Some(closing) = elem.closing_element.as_deref() {
        checker.present.mark(Node::JSXClosingElement);
        checker.present.mark_jsx_name(&closing.name);
    }
    push_jsx_children(checker, &elem.children);
    for attr in elem.opening_element.attributes.iter().rev() {
        match attr {
            JSXAttributeItem::Attribute(item) => {
                checker.present.mark(Node::JSXAttribute);
                match &item.name {
                    JSXAttributeName::Identifier(_) => checker.present.mark(Node::JSXIdentifier),
                    JSXAttributeName::NamespacedName(_) => {
                        checker.present.mark(Node::JSXNamespacedName);
                        checker.present.mark(Node::JSXIdentifier);
                    }
                }
                if let Some(val) = &item.value {
                    match val {
                        JSXAttributeValue::ExpressionContainer(container) => {
                            checker.present.mark(Node::JSXExpressionContainer);
                            push_jsx_expr(checker, &container.expression);
                        }
                        JSXAttributeValue::Element(child) => {
                            checker.stack.push(VisitTask::JsxElement(child, strict));
                        }
                        JSXAttributeValue::Fragment(child) => {
                            checker.stack.push(VisitTask::JsxFragment(child, strict));
                        }
                        JSXAttributeValue::StringLiteral(_) => {
                            checker.present.mark(Node::Literal);
                        }
                    }
                }
            }
            JSXAttributeItem::SpreadAttribute(spread) => {
                checker.present.mark(Node::JSXSpreadAttribute);
                checker
                    .stack
                    .push(VisitTask::Expr(&spread.argument, strict));
            }
        }
    }
}

/// Push the wrapped child expression of a TypeScript type-wrapper expression.
pub(super) fn push_ts_wrapper_expr<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    expr: &'a Expression<'a>,
) {
    let strict = checker.strict;
    let inner = if let Expression::TSAsExpression(cast) = expr {
        checker.present.mark(Node::TSAsExpression);
        checker.present.mark_type(&cast.type_annotation);
        &cast.expression
    } else if let Expression::TSSatisfiesExpression(cast) = expr {
        checker.present.mark(Node::TSSatisfiesExpression);
        checker.present.mark_type(&cast.type_annotation);
        &cast.expression
    } else if let Expression::TSTypeAssertion(cast) = expr {
        checker.present.mark(Node::TSTypeAssertion);
        checker.present.mark_type(&cast.type_annotation);
        &cast.expression
    } else if let Expression::TSNonNullExpression(non_null) = expr {
        checker.present.mark(Node::TSNonNullExpression);
        &non_null.expression
    } else if let Expression::TSInstantiationExpression(inst) = expr {
        checker.present.mark(Node::TSInstantiationExpression);
        checker
            .present
            .mark_subtree(AstKind::TSTypeParameterInstantiation(&inst.type_arguments));
        &inst.expression
    } else {
        return;
    };
    checker.stack.push(VisitTask::Expr(inner, strict));
}

/// Push child expressions from call, `new`, dynamic `import()`, or V8 intrinsic expressions.
pub(super) fn push_call_or_import_expr<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    expr: &'a Expression<'a>,
) {
    let strict = checker.strict;
    if let Expression::CallExpression(call) = expr {
        checker.present.mark(Node::CallExpression);
        if let Some(item) = call.type_arguments.as_deref() {
            checker
                .present
                .mark_subtree(AstKind::TSTypeParameterInstantiation(item));
        }
        push_arguments(checker, &call.arguments);
        checker.stack.push(VisitTask::Expr(&call.callee, strict));
    } else if let Expression::NewExpression(call) = expr {
        checker.present.mark(Node::NewExpression);
        if let Some(item) = call.type_arguments.as_deref() {
            checker
                .present
                .mark_subtree(AstKind::TSTypeParameterInstantiation(item));
        }
        push_arguments(checker, &call.arguments);
        checker.stack.push(VisitTask::Expr(&call.callee, strict));
    } else if let Expression::ImportExpression(imp) = expr {
        checker.present.mark(Node::ImportExpression);
        if let Some(options) = &imp.options {
            checker.stack.push(VisitTask::Expr(options, strict));
        }
        checker.stack.push(VisitTask::Expr(&imp.source, strict));
    } else if let Expression::V8IntrinsicExpression(v8) = expr {
        checker.present.mark(Node::Identifier);
        push_arguments(checker, &v8.arguments);
    } else {
        // Unreachable for callers passing only call, new, import, or V8 intrinsic variants.
    }
}

/// Push child expressions of unary, binary, logical, conditional, assignment, or sequence expressions.
pub(super) fn push_op_expr<'a>(checker: &mut EarlySyntaxChecker<'a, '_>, expr: &'a Expression<'a>) {
    let strict = checker.strict;
    if let Expression::UnaryExpression(unary) = expr {
        checker.present.mark(Node::UnaryExpression);
        checker.stack.push(VisitTask::Expr(&unary.argument, strict));
    } else if let Expression::AwaitExpression(await_expr) = expr {
        checker.present.mark(Node::AwaitExpression);
        checker
            .stack
            .push(VisitTask::Expr(&await_expr.argument, strict));
    } else if let Expression::YieldExpression(yield_expr) = expr {
        checker.present.mark(Node::YieldExpression);
        if let Some(arg) = &yield_expr.argument {
            checker.stack.push(VisitTask::Expr(arg, strict));
        }
    } else if let Expression::BinaryExpression(bin) = expr {
        checker.present.mark(Node::BinaryExpression);
        checker.stack.push(VisitTask::Expr(&bin.right, strict));
        checker.stack.push(VisitTask::Expr(&bin.left, strict));
    } else if let Expression::LogicalExpression(log) = expr {
        checker.present.mark(Node::LogicalExpression);
        checker.stack.push(VisitTask::Expr(&log.right, strict));
        checker.stack.push(VisitTask::Expr(&log.left, strict));
    } else if let Expression::ConditionalExpression(cond) = expr {
        checker.present.mark(Node::ConditionalExpression);
        checker.stack.push(VisitTask::Expr(&cond.alternate, strict));
        checker
            .stack
            .push(VisitTask::Expr(&cond.consequent, strict));
        checker.stack.push(VisitTask::Expr(&cond.test, strict));
    } else if let Expression::AssignmentExpression(assign) = expr {
        checker.present.mark(Node::AssignmentExpression);
        checker.stack.push(VisitTask::Expr(&assign.right, strict));
        checker
            .stack
            .push(VisitTask::AssignTarget(&assign.left, strict));
    } else if let Expression::SequenceExpression(seq) = expr {
        checker.present.mark(Node::SequenceExpression);
        checker.stack.extend(
            seq.expressions
                .iter()
                .rev()
                .map(|item| VisitTask::Expr(item, strict)),
        );
    } else {
        // Exhausted operator expression variants.
    }
}

/// Record present node kinds for terminal leaf expressions.
#[inline]
pub(super) fn mark_leaf_expr(checker: &mut EarlySyntaxChecker<'_, '_>, expr: &Expression<'_>) {
    if matches!(expr, Expression::Identifier(_)) {
        checker.present.mark(Node::Identifier);
    } else if matches!(expr, Expression::Super(_)) {
        checker.present.mark(Node::Super);
    } else if matches!(expr, Expression::ThisExpression(_)) {
        checker.present.mark(Node::ThisExpression);
    } else if matches!(expr, Expression::ImportMeta(_) | Expression::NewTarget(_)) {
        checker.present.mark(Node::MetaProperty);
        checker.present.mark(Node::Identifier);
    } else {
        checker.present.mark(Node::Literal);
    }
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
        Expression::JSXFragment(frag) => {
            checker.stack.push(VisitTask::JsxFragment(frag, strict));
        }
        Expression::ParenthesizedExpression(paren) => {
            checker
                .stack
                .push(VisitTask::Expr(&paren.expression, strict));
        }
        Expression::UnaryExpression(_)
        | Expression::AwaitExpression(_)
        | Expression::YieldExpression(_)
        | Expression::BinaryExpression(_)
        | Expression::LogicalExpression(_)
        | Expression::ConditionalExpression(_)
        | Expression::AssignmentExpression(_)
        | Expression::SequenceExpression(_) => push_op_expr(checker, expr),
        Expression::CallExpression(_)
        | Expression::NewExpression(_)
        | Expression::ImportExpression(_)
        | Expression::V8IntrinsicExpression(_) => push_call_or_import_expr(checker, expr),
        Expression::ArrayExpression(_) | Expression::ObjectExpression(_) => {
            push_collection_expr(checker, expr);
        }
        Expression::ChainExpression(chain) => {
            checker.present.mark(Node::ChainExpression);
            push_chain_element(checker, &chain.expression);
        }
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
        Expression::UpdateExpression(upd) => {
            checker.present.mark(Node::UpdateExpression);
            push_simple_assignment_target(checker, &upd.argument);
        }
        Expression::PrivateInExpression(priv_in) => {
            checker.present.mark(Node::BinaryExpression);
            checker.present.mark(Node::PrivateIdentifier);
            checker.stack.push(VisitTask::Expr(&priv_in.right, strict));
        }
        Expression::BooleanLiteral(_)
        | Expression::NullLiteral(_)
        | Expression::NumericLiteral(_)
        | Expression::BigIntLiteral(_)
        | Expression::RegExpLiteral(_)
        | Expression::StringLiteral(_)
        | Expression::Identifier(_)
        | Expression::Super(_)
        | Expression::ThisExpression(_)
        | Expression::ImportMeta(_)
        | Expression::NewTarget(_) => mark_leaf_expr(checker, expr),
    }
}

/// Push nested default expressions and computed property keys inside a `BindingPattern`.
pub(super) fn push_binding_pattern_children<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    pat: &'a BindingPattern<'a>,
) {
    let strict = checker.strict;
    match pat {
        BindingPattern::BindingIdentifier(_) => checker.present.mark(Node::Identifier),
        BindingPattern::AssignmentPattern(assign) => {
            checker.present.mark(Node::AssignmentPattern);
            checker.stack.push(VisitTask::Expr(&assign.right, strict));
            checker
                .stack
                .push(VisitTask::BindingPat(&assign.left, strict));
        }
        BindingPattern::ObjectPattern(obj) => {
            checker.present.mark(Node::ObjectPattern);
            if let Some(rest) = &obj.rest {
                checker.present.mark(Node::RestElement);
                checker
                    .stack
                    .push(VisitTask::BindingPat(&rest.argument, strict));
            }
            for prop in obj.properties.iter().rev() {
                checker.present.mark(Node::Property);
                checker
                    .stack
                    .push(VisitTask::BindingPat(&prop.value, strict));
                if prop.computed {
                    if let Some(key_expr) = prop.key.as_expression() {
                        checker.stack.push(VisitTask::Expr(key_expr, strict));
                    }
                } else {
                    checker.present.mark_non_computed_prop_key(&prop.key);
                }
            }
        }
        BindingPattern::ArrayPattern(arr) => {
            checker.present.mark(Node::ArrayPattern);
            if let Some(rest) = &arr.rest {
                checker.present.mark(Node::RestElement);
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
pub(super) fn push_member_target<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    mem: &'a MemberExpression<'a>,
) {
    let strict = checker.strict;
    checker.present.mark(Node::MemberExpression);
    match mem {
        MemberExpression::ComputedMemberExpression(comp) => {
            checker
                .stack
                .push(VisitTask::Expr(&comp.expression, strict));
            checker.stack.push(VisitTask::Expr(&comp.object, strict));
        }
        MemberExpression::StaticMemberExpression(stat) => {
            checker.present.mark(Node::Identifier);
            checker.stack.push(VisitTask::Expr(&stat.object, strict));
        }
        MemberExpression::PrivateFieldExpression(priv_mem) => {
            checker.present.mark(Node::PrivateIdentifier);
            checker
                .stack
                .push(VisitTask::Expr(&priv_mem.object, strict));
        }
    }
}

/// Push child tasks from an `AssignmentTargetMaybeDefault`.
pub(super) fn push_target_maybe_default<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    target: &'a AssignmentTargetMaybeDefault<'a>,
) {
    let strict = checker.strict;
    if let AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(with_def) = target {
        checker.present.mark(Node::AssignmentPattern);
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

/// Push nested expressions from a `SimpleAssignmentTarget`.
pub(super) fn push_simple_assignment_target<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    simple: &'a SimpleAssignmentTarget<'a>,
) {
    let strict = checker.strict;
    match simple {
        SimpleAssignmentTarget::AssignmentTargetIdentifier(_) => {
            checker.present.mark(Node::Identifier);
        }
        SimpleAssignmentTarget::TSAsExpression(cast) => {
            checker.present.mark(Node::TSAsExpression);
            checker.present.mark_type(&cast.type_annotation);
            checker
                .stack
                .push(VisitTask::Expr(&cast.expression, strict));
        }
        SimpleAssignmentTarget::TSSatisfiesExpression(cast) => {
            checker.present.mark(Node::TSSatisfiesExpression);
            checker.present.mark_type(&cast.type_annotation);
            checker
                .stack
                .push(VisitTask::Expr(&cast.expression, strict));
        }
        SimpleAssignmentTarget::TSNonNullExpression(non_null) => {
            checker.present.mark(Node::TSNonNullExpression);
            checker
                .stack
                .push(VisitTask::Expr(&non_null.expression, strict));
        }
        SimpleAssignmentTarget::TSTypeAssertion(cast) => {
            checker.present.mark(Node::TSTypeAssertion);
            checker.present.mark_type(&cast.type_annotation);
            checker
                .stack
                .push(VisitTask::Expr(&cast.expression, strict));
        }
        match_member_expression!(SimpleAssignmentTarget) => {
            push_member_target(checker, simple.to_member_expression());
        }
    }
}

/// Push nested default initializers and computed keys from an `ObjectAssignmentTarget`.
pub(super) fn push_object_assignment_target<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    obj: &'a ObjectAssignmentTarget<'a>,
) {
    let strict = checker.strict;
    checker.present.mark(Node::ObjectPattern);
    if let Some(rest) = &obj.rest {
        checker.present.mark(Node::RestElement);
        checker
            .stack
            .push(VisitTask::AssignTarget(&rest.target, strict));
    }
    for prop in obj.properties.iter().rev() {
        checker.present.mark(Node::Property);
        match prop {
            AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(item) => {
                checker.present.mark(Node::Identifier);
                if let Some(init) = &item.init {
                    checker.present.mark(Node::AssignmentPattern);
                    checker.stack.push(VisitTask::Expr(init, strict));
                }
            }
            AssignmentTargetProperty::AssignmentTargetPropertyProperty(item) => {
                push_target_maybe_default(checker, &item.binding);
                if item.computed {
                    if let Some(key_expr) = item.name.as_expression() {
                        checker.stack.push(VisitTask::Expr(key_expr, strict));
                    }
                } else {
                    checker.present.mark_non_computed_prop_key(&item.name);
                }
            }
        }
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
            push_simple_assignment_target(checker, target.to_simple_assignment_target());
        }
        match_assignment_target_pattern!(AssignmentTarget) => {
            match target.to_assignment_target_pattern() {
                AssignmentTargetPattern::ArrayAssignmentTarget(arr) => {
                    checker.present.mark(Node::ArrayPattern);
                    if let Some(rest) = &arr.rest {
                        checker.present.mark(Node::RestElement);
                        checker
                            .stack
                            .push(VisitTask::AssignTarget(&rest.target, strict));
                    }
                    for elem in arr.elements.iter().rev().flatten() {
                        push_target_maybe_default(checker, elem);
                    }
                }
                AssignmentTargetPattern::ObjectAssignmentTarget(obj) => {
                    push_object_assignment_target(checker, obj);
                }
            }
        }
    }
}
