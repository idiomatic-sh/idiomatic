//! Iterative expression, JSX, and class-body early-syntax helpers for `early_syntax`.

mod class_body;

pub(super) use self::class_body::ClassBodyHelper;

use super::early_syntax::{EarlySyntaxChecker, VisitTask};
use super::early_syntax_redecl::ScriptStrictness;
use crate::domain::nodes::types::Node;
use oxc_ast::ast::{
    Argument, ArrayExpressionElement, AssignmentTarget, AssignmentTargetMaybeDefault,
    AssignmentTargetPattern, AssignmentTargetProperty, BindingPattern, ChainElement, Expression,
    JSXAttributeItem, JSXAttributeName, JSXAttributeValue, JSXChild, JSXElement, JSXExpression,
    MemberExpression, ObjectPropertyKind, SimpleAssignmentTarget,
};
use oxc_ast::{
    AstKind, match_assignment_target_pattern, match_expression, match_member_expression,
    match_simple_assignment_target,
};

/// Expression/pattern/class helper wrapper around `EarlySyntaxChecker` avoiding split inherent impls.
pub(super) struct EarlySyntaxExpr<'c, 'a, 'out>(pub(super) &'c mut EarlySyntaxChecker<'a, 'out>);

impl<'a> EarlySyntaxExpr<'_, 'a, '_> {
    /// Push call/new argument expressions (including spread arguments) onto `self.0.stack` in reverse source order.
    fn push_arguments(&mut self, args: &'a [Argument<'a>]) {
        let strict = self.0.strict;
        for arg in args.iter().rev() {
            let expr = match arg {
                Argument::SpreadElement(spread) => {
                    self.0.present.mark(Node::SpreadElement);
                    &spread.argument
                }
                match_expression!(Argument) => arg.to_expression(),
            };
            self.0.stack.push(VisitTask::Expr(expr, strict));
        }
    }

    /// Push child expressions of a `ChainElement` onto `self.0.stack`.
    fn push_chain_element(&mut self, chain: &'a ChainElement<'a>) {
        let strict = self.0.strict;
        match chain {
            ChainElement::CallExpression(call) => {
                self.0.present.mark(Node::CallExpression);
                if let Some(item) = call.type_arguments.as_deref() {
                    self.0
                        .present
                        .mark_subtree(AstKind::TSTypeParameterInstantiation(item));
                }
                self.push_arguments(&call.arguments);
                self.0.stack.push(VisitTask::Expr(&call.callee, strict));
            }
            ChainElement::ComputedMemberExpression(mem) => {
                self.0.present.mark(Node::MemberExpression);
                self.0.stack.push(VisitTask::Expr(&mem.expression, strict));
                self.0.stack.push(VisitTask::Expr(&mem.object, strict));
            }
            ChainElement::StaticMemberExpression(mem) => {
                self.0.present.mark(Node::MemberExpression);
                self.0.present.mark(Node::Identifier);
                self.0.stack.push(VisitTask::Expr(&mem.object, strict));
            }
            ChainElement::PrivateFieldExpression(mem) => {
                self.0.present.mark(Node::MemberExpression);
                self.0.present.mark(Node::PrivateIdentifier);
                self.0.stack.push(VisitTask::Expr(&mem.object, strict));
            }
            ChainElement::TSNonNullExpression(non_null) => {
                self.0.present.mark(Node::TSNonNullExpression);
                self.0
                    .stack
                    .push(VisitTask::Expr(&non_null.expression, strict));
            }
        }
    }

    /// Push child expressions from an `ArrayExpression` or `ObjectExpression`.
    fn push_collection_expr(&mut self, expr: &'a Expression<'a>) {
        let strict = self.0.strict;
        if let Expression::ArrayExpression(arr) = expr {
            self.0.present.mark(Node::ArrayExpression);
            for elem in arr.elements.iter().rev() {
                match elem {
                    ArrayExpressionElement::SpreadElement(spread) => {
                        self.0.present.mark(Node::SpreadElement);
                        self.0.stack.push(VisitTask::Expr(&spread.argument, strict));
                    }
                    ArrayExpressionElement::Elision(_) => {}
                    match_expression!(ArrayExpressionElement) => {
                        self.0
                            .stack
                            .push(VisitTask::Expr(elem.to_expression(), strict));
                    }
                }
            }
        } else if let Expression::ObjectExpression(obj) = expr {
            self.0.present.mark(Node::ObjectExpression);
            for prop in obj.properties.iter().rev() {
                match prop {
                    ObjectPropertyKind::ObjectProperty(item) => {
                        self.0.present.mark(Node::Property);
                        self.0.stack.push(VisitTask::Expr(&item.value, strict));
                        if item.computed {
                            if let Some(key_expr) = item.key.as_expression() {
                                self.0.stack.push(VisitTask::Expr(key_expr, strict));
                            }
                        } else {
                            self.0.present.mark_non_computed_prop_key(&item.key);
                        }
                    }
                    ObjectPropertyKind::SpreadProperty(spread) => {
                        self.0.present.mark(Node::SpreadElement);
                        self.0.stack.push(VisitTask::Expr(&spread.argument, strict));
                    }
                }
            }
        } else {
            // Unreachable for callers passing only ArrayExpression or ObjectExpression.
        }
    }

    /// Push child expressions from member access or template expressions.
    fn push_member_or_template(&mut self, expr: &'a Expression<'a>) {
        let strict = self.0.strict;
        if let Expression::ComputedMemberExpression(mem) = expr {
            self.0.present.mark(Node::MemberExpression);
            self.0.stack.push(VisitTask::Expr(&mem.expression, strict));
            self.0.stack.push(VisitTask::Expr(&mem.object, strict));
        } else if let Expression::StaticMemberExpression(mem) = expr {
            self.0.present.mark(Node::MemberExpression);
            self.0.present.mark(Node::Identifier);
            self.0.stack.push(VisitTask::Expr(&mem.object, strict));
        } else if let Expression::PrivateFieldExpression(mem) = expr {
            self.0.present.mark(Node::MemberExpression);
            self.0.present.mark(Node::PrivateIdentifier);
            self.0.stack.push(VisitTask::Expr(&mem.object, strict));
        } else if let Expression::TemplateLiteral(tpl) = expr {
            self.0.present.mark(Node::TemplateLiteral);
            if !tpl.quasis.is_empty() {
                self.0.present.mark(Node::TemplateElement);
            }
            self.0.stack.extend(
                tpl.expressions
                    .iter()
                    .rev()
                    .map(|item| VisitTask::Expr(item, strict)),
            );
        } else if let Expression::TaggedTemplateExpression(tagged) = expr {
            self.0.present.mark(Node::TaggedTemplateExpression);
            if let Some(item) = tagged.type_arguments.as_deref() {
                self.0
                    .present
                    .mark_subtree(AstKind::TSTypeParameterInstantiation(item));
            }
            self.0.present.mark(Node::TemplateLiteral);
            if !tagged.quasi.quasis.is_empty() {
                self.0.present.mark(Node::TemplateElement);
            }
            self.0.stack.extend(
                tagged
                    .quasi
                    .expressions
                    .iter()
                    .rev()
                    .map(|item| VisitTask::Expr(item, strict)),
            );
            self.0.stack.push(VisitTask::Expr(&tagged.tag, strict));
        } else {
            // Unreachable for callers passing only member or template variants.
        }
    }

    /// Push the underlying expression of a `JSXExpression` if non-empty.
    fn push_jsx_expr(&mut self, expr: &'a JSXExpression<'a>) {
        let strict = self.0.strict;
        match expr {
            JSXExpression::EmptyExpression(_) => self.0.present.mark(Node::JSXEmptyExpression),
            match_expression!(JSXExpression) => {
                self.0
                    .stack
                    .push(VisitTask::Expr(expr.to_expression(), strict));
            }
        }
    }

    /// Push JSX expression containers and children onto `self.0.stack`.
    pub(super) fn push_jsx_children(&mut self, children: &'a [JSXChild<'a>]) {
        let strict = self.0.strict;
        for child in children.iter().rev() {
            match child {
                JSXChild::Element(elem) => self.0.stack.push(VisitTask::JsxElement(elem, strict)),
                JSXChild::Fragment(frag) => self.0.stack.push(VisitTask::JsxFragment(frag, strict)),
                JSXChild::ExpressionContainer(container) => {
                    self.0.present.mark(Node::JSXExpressionContainer);
                    self.push_jsx_expr(&container.expression);
                }
                JSXChild::Spread(spread) => {
                    self.0.present.mark(Node::JSXSpreadChild);
                    self.0
                        .stack
                        .push(VisitTask::Expr(&spread.expression, strict));
                }
                JSXChild::Text(_) => self.0.present.mark(Node::JSXText),
            }
        }
    }

    /// Push JSX element attribute expressions and children onto `self.0.stack`.
    pub(super) fn visit_jsx_element(&mut self, elem: &'a JSXElement<'a>) {
        let strict = self.0.strict;
        self.0.present.mark(Node::JSXElement);
        self.0.present.mark(Node::JSXOpeningElement);
        self.0.present.mark_jsx_name(&elem.opening_element.name);
        if let Some(item) = elem.opening_element.type_arguments.as_deref() {
            self.0
                .present
                .mark_subtree(AstKind::TSTypeParameterInstantiation(item));
        }
        if let Some(closing) = elem.closing_element.as_deref() {
            self.0.present.mark(Node::JSXClosingElement);
            self.0.present.mark_jsx_name(&closing.name);
        }
        self.push_jsx_children(&elem.children);
        for attr in elem.opening_element.attributes.iter().rev() {
            match attr {
                JSXAttributeItem::Attribute(item) => {
                    self.0.present.mark(Node::JSXAttribute);
                    match &item.name {
                        JSXAttributeName::Identifier(_) => self.0.present.mark(Node::JSXIdentifier),
                        JSXAttributeName::NamespacedName(_) => {
                            self.0.present.mark(Node::JSXNamespacedName);
                            self.0.present.mark(Node::JSXIdentifier);
                        }
                    }
                    if let Some(val) = &item.value {
                        match val {
                            JSXAttributeValue::ExpressionContainer(container) => {
                                self.0.present.mark(Node::JSXExpressionContainer);
                                self.push_jsx_expr(&container.expression);
                            }
                            JSXAttributeValue::Element(child) => {
                                self.0.stack.push(VisitTask::JsxElement(child, strict));
                            }
                            JSXAttributeValue::Fragment(child) => {
                                self.0.stack.push(VisitTask::JsxFragment(child, strict));
                            }
                            JSXAttributeValue::StringLiteral(_) => {
                                self.0.present.mark(Node::Literal);
                            }
                        }
                    }
                }
                JSXAttributeItem::SpreadAttribute(spread) => {
                    self.0.present.mark(Node::JSXSpreadAttribute);
                    self.0.stack.push(VisitTask::Expr(&spread.argument, strict));
                }
            }
        }
    }

    /// Push the wrapped child expression of a TypeScript type-wrapper expression.
    fn push_ts_wrapper_expr(&mut self, expr: &'a Expression<'a>) {
        let strict = self.0.strict;
        let inner = if let Expression::TSAsExpression(cast) = expr {
            self.0.present.mark(Node::TSAsExpression);
            self.0.present.mark_type(&cast.type_annotation);
            &cast.expression
        } else if let Expression::TSSatisfiesExpression(cast) = expr {
            self.0.present.mark(Node::TSSatisfiesExpression);
            self.0.present.mark_type(&cast.type_annotation);
            &cast.expression
        } else if let Expression::TSTypeAssertion(cast) = expr {
            self.0.present.mark(Node::TSTypeAssertion);
            self.0.present.mark_type(&cast.type_annotation);
            &cast.expression
        } else if let Expression::TSNonNullExpression(non_null) = expr {
            self.0.present.mark(Node::TSNonNullExpression);
            &non_null.expression
        } else if let Expression::TSInstantiationExpression(inst) = expr {
            self.0.present.mark(Node::TSInstantiationExpression);
            self.0
                .present
                .mark_subtree(AstKind::TSTypeParameterInstantiation(&inst.type_arguments));
            &inst.expression
        } else {
            return;
        };
        self.0.stack.push(VisitTask::Expr(inner, strict));
    }

    /// Push child expressions from call, `new`, dynamic `import()`, or V8 intrinsic expressions.
    fn push_call_or_import_expr(&mut self, expr: &'a Expression<'a>) {
        let strict = self.0.strict;
        if let Expression::CallExpression(call) = expr {
            self.0.present.mark(Node::CallExpression);
            if let Some(item) = call.type_arguments.as_deref() {
                self.0
                    .present
                    .mark_subtree(AstKind::TSTypeParameterInstantiation(item));
            }
            self.push_arguments(&call.arguments);
            self.0.stack.push(VisitTask::Expr(&call.callee, strict));
        } else if let Expression::NewExpression(call) = expr {
            self.0.present.mark(Node::NewExpression);
            if let Some(item) = call.type_arguments.as_deref() {
                self.0
                    .present
                    .mark_subtree(AstKind::TSTypeParameterInstantiation(item));
            }
            self.push_arguments(&call.arguments);
            self.0.stack.push(VisitTask::Expr(&call.callee, strict));
        } else if let Expression::ImportExpression(imp) = expr {
            self.0.present.mark(Node::ImportExpression);
            if let Some(options) = &imp.options {
                self.0.stack.push(VisitTask::Expr(options, strict));
            }
            self.0.stack.push(VisitTask::Expr(&imp.source, strict));
        } else if let Expression::V8IntrinsicExpression(v8) = expr {
            self.0.present.mark(Node::Identifier);
            self.push_arguments(&v8.arguments);
        } else {
            // Unreachable for callers passing only call, new, import, or V8 intrinsic variants.
        }
    }

    /// Push child expressions of unary, binary, logical, conditional, assignment, or sequence expressions.
    fn push_op_expr(&mut self, expr: &'a Expression<'a>) {
        let strict = self.0.strict;
        if let Expression::UnaryExpression(unary) = expr {
            self.0.present.mark(Node::UnaryExpression);
            self.0.stack.push(VisitTask::Expr(&unary.argument, strict));
        } else if let Expression::AwaitExpression(await_expr) = expr {
            self.0.present.mark(Node::AwaitExpression);
            self.0
                .stack
                .push(VisitTask::Expr(&await_expr.argument, strict));
        } else if let Expression::YieldExpression(yield_expr) = expr {
            self.0.present.mark(Node::YieldExpression);
            if let Some(arg) = &yield_expr.argument {
                self.0.stack.push(VisitTask::Expr(arg, strict));
            }
        } else if let Expression::BinaryExpression(bin) = expr {
            self.0.present.mark(Node::BinaryExpression);
            self.0.stack.push(VisitTask::Expr(&bin.right, strict));
            self.0.stack.push(VisitTask::Expr(&bin.left, strict));
        } else if let Expression::LogicalExpression(log) = expr {
            self.0.present.mark(Node::LogicalExpression);
            self.0.stack.push(VisitTask::Expr(&log.right, strict));
            self.0.stack.push(VisitTask::Expr(&log.left, strict));
        } else if let Expression::ConditionalExpression(cond) = expr {
            self.0.present.mark(Node::ConditionalExpression);
            self.0.stack.push(VisitTask::Expr(&cond.alternate, strict));
            self.0.stack.push(VisitTask::Expr(&cond.consequent, strict));
            self.0.stack.push(VisitTask::Expr(&cond.test, strict));
        } else if let Expression::AssignmentExpression(assign) = expr {
            self.0.present.mark(Node::AssignmentExpression);
            self.0.stack.push(VisitTask::Expr(&assign.right, strict));
            self.0
                .stack
                .push(VisitTask::AssignTarget(&assign.left, strict));
        } else if let Expression::SequenceExpression(seq) = expr {
            self.0.present.mark(Node::SequenceExpression);
            self.0.stack.extend(
                seq.expressions
                    .iter()
                    .rev()
                    .map(|item| VisitTask::Expr(item, strict)),
            );
        } else {
            // Exhausted operator expression variants.
        }
    }

    /// Push child expressions/statements of `expr` that can contain classes, functions, JSX, or `with`.
    pub(super) fn push_expr_children(&mut self, expr: &'a Expression<'a>) {
        let strict: ScriptStrictness = self.0.strict;
        match expr {
            Expression::FunctionExpression(func) => {
                self.0.stack.push(VisitTask::Function(func, strict));
            }
            Expression::ClassExpression(class) => self.0.stack.push(VisitTask::Class(class)),
            Expression::ArrowFunctionExpression(arrow) => {
                self.0.stack.push(VisitTask::Arrow(arrow, strict));
            }
            Expression::JSXElement(elem) => self.0.stack.push(VisitTask::JsxElement(elem, strict)),
            Expression::JSXFragment(frag) => {
                self.0.stack.push(VisitTask::JsxFragment(frag, strict));
            }
            Expression::ParenthesizedExpression(paren) => {
                self.0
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
            | Expression::SequenceExpression(_) => self.push_op_expr(expr),
            Expression::CallExpression(_)
            | Expression::NewExpression(_)
            | Expression::ImportExpression(_)
            | Expression::V8IntrinsicExpression(_) => self.push_call_or_import_expr(expr),
            Expression::ArrayExpression(_) | Expression::ObjectExpression(_) => {
                self.push_collection_expr(expr);
            }
            Expression::ChainExpression(chain) => {
                self.0.present.mark(Node::ChainExpression);
                self.push_chain_element(&chain.expression);
            }
            Expression::ComputedMemberExpression(_)
            | Expression::StaticMemberExpression(_)
            | Expression::PrivateFieldExpression(_)
            | Expression::TemplateLiteral(_)
            | Expression::TaggedTemplateExpression(_) => self.push_member_or_template(expr),
            Expression::TSAsExpression(_)
            | Expression::TSSatisfiesExpression(_)
            | Expression::TSTypeAssertion(_)
            | Expression::TSNonNullExpression(_)
            | Expression::TSInstantiationExpression(_) => self.push_ts_wrapper_expr(expr),
            Expression::UpdateExpression(upd) => {
                self.0.present.mark(Node::UpdateExpression);
                self.push_simple_assignment_target(&upd.argument);
            }
            Expression::PrivateInExpression(priv_in) => {
                self.0.present.mark(Node::BinaryExpression);
                self.0.present.mark(Node::PrivateIdentifier);
                self.0.stack.push(VisitTask::Expr(&priv_in.right, strict));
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
            | Expression::NewTarget(_) => self.mark_leaf_expr(expr),
        }
    }

    /// Record present node kinds for terminal leaf expressions.
    #[inline]
    fn mark_leaf_expr(&mut self, expr: &Expression<'_>) {
        if matches!(expr, Expression::Identifier(_)) {
            self.0.present.mark(Node::Identifier);
        } else if matches!(expr, Expression::Super(_)) {
            self.0.present.mark(Node::Super);
        } else if matches!(expr, Expression::ThisExpression(_)) {
            self.0.present.mark(Node::ThisExpression);
        } else if matches!(expr, Expression::ImportMeta(_) | Expression::NewTarget(_)) {
            self.0.present.mark(Node::MetaProperty);
            self.0.present.mark(Node::Identifier);
        } else {
            self.0.present.mark(Node::Literal);
        }
    }

    /// Push nested default expressions and computed property keys inside a `BindingPattern`.
    pub(super) fn push_binding_pattern_children(&mut self, pat: &'a BindingPattern<'a>) {
        let strict = self.0.strict;
        match pat {
            BindingPattern::BindingIdentifier(_) => self.0.present.mark(Node::Identifier),
            BindingPattern::AssignmentPattern(assign) => {
                self.0.present.mark(Node::AssignmentPattern);
                self.0.stack.push(VisitTask::Expr(&assign.right, strict));
                self.0
                    .stack
                    .push(VisitTask::BindingPat(&assign.left, strict));
            }
            BindingPattern::ObjectPattern(obj) => {
                self.0.present.mark(Node::ObjectPattern);
                if let Some(rest) = &obj.rest {
                    self.0.present.mark(Node::RestElement);
                    self.0
                        .stack
                        .push(VisitTask::BindingPat(&rest.argument, strict));
                }
                for prop in obj.properties.iter().rev() {
                    self.0.present.mark(Node::Property);
                    self.0
                        .stack
                        .push(VisitTask::BindingPat(&prop.value, strict));
                    if prop.computed {
                        if let Some(key_expr) = prop.key.as_expression() {
                            self.0.stack.push(VisitTask::Expr(key_expr, strict));
                        }
                    } else {
                        self.0.present.mark_non_computed_prop_key(&prop.key);
                    }
                }
            }
            BindingPattern::ArrayPattern(arr) => {
                self.0.present.mark(Node::ArrayPattern);
                if let Some(rest) = &arr.rest {
                    self.0.present.mark(Node::RestElement);
                    self.0
                        .stack
                        .push(VisitTask::BindingPat(&rest.argument, strict));
                }
                self.0.stack.extend(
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
    fn push_member_target(&mut self, mem: &'a MemberExpression<'a>) {
        let strict = self.0.strict;
        self.0.present.mark(Node::MemberExpression);
        match mem {
            MemberExpression::ComputedMemberExpression(comp) => {
                self.0.stack.push(VisitTask::Expr(&comp.expression, strict));
                self.0.stack.push(VisitTask::Expr(&comp.object, strict));
            }
            MemberExpression::StaticMemberExpression(stat) => {
                self.0.present.mark(Node::Identifier);
                self.0.stack.push(VisitTask::Expr(&stat.object, strict));
            }
            MemberExpression::PrivateFieldExpression(priv_mem) => {
                self.0.present.mark(Node::PrivateIdentifier);
                self.0.stack.push(VisitTask::Expr(&priv_mem.object, strict));
            }
        }
    }

    /// Push child tasks from an `AssignmentTargetMaybeDefault`.
    fn push_target_maybe_default(&mut self, target: &'a AssignmentTargetMaybeDefault<'a>) {
        let strict = self.0.strict;
        if let AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(with_def) = target {
            self.0.present.mark(Node::AssignmentPattern);
            self.0.stack.push(VisitTask::Expr(&with_def.init, strict));
            self.0
                .stack
                .push(VisitTask::AssignTarget(&with_def.binding, strict));
        } else if let Some(inner) = target.as_assignment_target() {
            self.0.stack.push(VisitTask::AssignTarget(inner, strict));
        } else {
            // Exhausted `AssignmentTargetMaybeDefault` variants.
        }
    }

    /// Push nested expressions from a `SimpleAssignmentTarget`.
    fn push_simple_assignment_target(&mut self, simple: &'a SimpleAssignmentTarget<'a>) {
        let strict = self.0.strict;
        match simple {
            SimpleAssignmentTarget::AssignmentTargetIdentifier(_) => {
                self.0.present.mark(Node::Identifier);
            }
            SimpleAssignmentTarget::TSAsExpression(cast) => {
                self.0.present.mark(Node::TSAsExpression);
                self.0.present.mark_type(&cast.type_annotation);
                self.0.stack.push(VisitTask::Expr(&cast.expression, strict));
            }
            SimpleAssignmentTarget::TSSatisfiesExpression(cast) => {
                self.0.present.mark(Node::TSSatisfiesExpression);
                self.0.present.mark_type(&cast.type_annotation);
                self.0.stack.push(VisitTask::Expr(&cast.expression, strict));
            }
            SimpleAssignmentTarget::TSNonNullExpression(non_null) => {
                self.0.present.mark(Node::TSNonNullExpression);
                self.0
                    .stack
                    .push(VisitTask::Expr(&non_null.expression, strict));
            }
            SimpleAssignmentTarget::TSTypeAssertion(cast) => {
                self.0.present.mark(Node::TSTypeAssertion);
                self.0.present.mark_type(&cast.type_annotation);
                self.0.stack.push(VisitTask::Expr(&cast.expression, strict));
            }
            match_member_expression!(SimpleAssignmentTarget) => {
                self.push_member_target(simple.to_member_expression());
            }
        }
    }

    /// Push nested default initializers, computed keys, and member expressions in an `AssignmentTarget`.
    pub(super) fn push_assignment_target_children(&mut self, target: &'a AssignmentTarget<'a>) {
        let strict = self.0.strict;
        match target {
            match_simple_assignment_target!(AssignmentTarget) => {
                self.push_simple_assignment_target(target.to_simple_assignment_target());
            }
            match_assignment_target_pattern!(AssignmentTarget) => {
                match target.to_assignment_target_pattern() {
                    AssignmentTargetPattern::ArrayAssignmentTarget(arr) => {
                        self.0.present.mark(Node::ArrayPattern);
                        if let Some(rest) = &arr.rest {
                            self.0.present.mark(Node::RestElement);
                            self.0
                                .stack
                                .push(VisitTask::AssignTarget(&rest.target, strict));
                        }
                        for elem in arr.elements.iter().rev().flatten() {
                            self.push_target_maybe_default(elem);
                        }
                    }
                    AssignmentTargetPattern::ObjectAssignmentTarget(obj) => {
                        self.0.present.mark(Node::ObjectPattern);
                        if let Some(rest) = &obj.rest {
                            self.0.present.mark(Node::RestElement);
                            self.0
                                .stack
                                .push(VisitTask::AssignTarget(&rest.target, strict));
                        }
                        for prop in obj.properties.iter().rev() {
                            self.0.present.mark(Node::Property);
                            match prop {
                                AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(
                                    item,
                                ) => {
                                    self.0.present.mark(Node::Identifier);
                                    if let Some(init) = &item.init {
                                        self.0.present.mark(Node::AssignmentPattern);
                                        self.0.stack.push(VisitTask::Expr(init, strict));
                                    }
                                }
                                AssignmentTargetProperty::AssignmentTargetPropertyProperty(
                                    item,
                                ) => {
                                    self.push_target_maybe_default(&item.binding);
                                    if item.computed {
                                        if let Some(key_expr) = item.name.as_expression() {
                                            self.0.stack.push(VisitTask::Expr(key_expr, strict));
                                        }
                                    } else {
                                        self.0.present.mark_non_computed_prop_key(&item.name);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
