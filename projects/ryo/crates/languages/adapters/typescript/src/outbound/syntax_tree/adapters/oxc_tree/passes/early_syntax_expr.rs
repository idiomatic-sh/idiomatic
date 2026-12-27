//! Iterative expression, JSX, and class-body early-syntax helpers for `early_syntax`.

use super::super::schemas;
use super::early_syntax::{EarlySyntaxChecker, VisitTask};
use super::early_syntax_redecl::ScriptStrictness;
use oxc_ast::ast::{
    Argument, ArrayExpressionElement, AssignmentTarget, AssignmentTargetMaybeDefault,
    AssignmentTargetPattern, AssignmentTargetProperty, BindingPattern, ChainElement, ClassBody,
    ClassElement, Expression, JSXAttributeItem, JSXAttributeValue, JSXChild, JSXElement,
    JSXExpression, MemberExpression, MethodDefinitionKind, ObjectPropertyKind,
    SimpleAssignmentTarget,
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

/// Expression/pattern/class helper wrapper around `EarlySyntaxChecker` avoiding split inherent impls.
pub(super) struct EarlySyntaxExpr<'c, 'a, 'out>(pub(super) &'c mut EarlySyntaxChecker<'a, 'out>);

impl<'a> EarlySyntaxExpr<'_, 'a, '_> {
    /// Check `ClassBody` for duplicate private or TypeScript class elements matching Oxc semantics.
    pub(super) fn check_class_body(&mut self, body: &ClassBody<'_>) {
        if body.body.len() < 2 {
            return;
        }
        let is_ts = self.0.source_type.is_typescript();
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
                    self.0.out.push(schemas::byte_span(prev.span));
                }
            }
        }
    }

    /// Push call/new argument expressions (including spread arguments) onto `self.0.stack` in reverse source order.
    fn push_arguments(&mut self, args: &'a [Argument<'a>]) {
        let strict = self.0.strict;
        for arg in args.iter().rev() {
            let expr = match arg {
                Argument::SpreadElement(spread) => &spread.argument,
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
                self.push_arguments(&call.arguments);
                self.0.stack.push(VisitTask::Expr(&call.callee, strict));
            }
            ChainElement::ComputedMemberExpression(mem) => {
                self.0.stack.push(VisitTask::Expr(&mem.expression, strict));
                self.0.stack.push(VisitTask::Expr(&mem.object, strict));
            }
            ChainElement::StaticMemberExpression(mem) => {
                self.0.stack.push(VisitTask::Expr(&mem.object, strict));
            }
            ChainElement::PrivateFieldExpression(mem) => {
                self.0.stack.push(VisitTask::Expr(&mem.object, strict));
            }
            ChainElement::TSNonNullExpression(non_null) => {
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
            for elem in arr.elements.iter().rev() {
                match elem {
                    ArrayExpressionElement::SpreadElement(spread) => {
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
            for prop in obj.properties.iter().rev() {
                match prop {
                    ObjectPropertyKind::ObjectProperty(item) => {
                        self.0.stack.push(VisitTask::Expr(&item.value, strict));
                        if item.computed
                            && let Some(key_expr) = item.key.as_expression()
                        {
                            self.0.stack.push(VisitTask::Expr(key_expr, strict));
                        }
                    }
                    ObjectPropertyKind::SpreadProperty(spread) => {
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
            self.0.stack.push(VisitTask::Expr(&mem.expression, strict));
            self.0.stack.push(VisitTask::Expr(&mem.object, strict));
        } else if let Expression::StaticMemberExpression(mem) = expr {
            self.0.stack.push(VisitTask::Expr(&mem.object, strict));
        } else if let Expression::PrivateFieldExpression(mem) = expr {
            self.0.stack.push(VisitTask::Expr(&mem.object, strict));
        } else if let Expression::TemplateLiteral(tpl) = expr {
            self.0.stack.extend(
                tpl.expressions
                    .iter()
                    .rev()
                    .map(|item| VisitTask::Expr(item, strict)),
            );
        } else if let Expression::TaggedTemplateExpression(tagged) = expr {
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
            JSXExpression::EmptyExpression(_) => {}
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
                    self.push_jsx_expr(&container.expression);
                }
                JSXChild::Spread(spread) => {
                    self.0
                        .stack
                        .push(VisitTask::Expr(&spread.expression, strict));
                }
                JSXChild::Text(_) => {}
            }
        }
    }

    /// Push JSX element attribute expressions and children onto `self.0.stack`.
    pub(super) fn visit_jsx_element(&mut self, elem: &'a JSXElement<'a>) {
        let strict = self.0.strict;
        self.push_jsx_children(&elem.children);
        for attr in elem.opening_element.attributes.iter().rev() {
            match attr {
                JSXAttributeItem::Attribute(item) => {
                    if let Some(val) = &item.value {
                        match val {
                            JSXAttributeValue::ExpressionContainer(container) => {
                                self.push_jsx_expr(&container.expression);
                            }
                            JSXAttributeValue::Element(child) => {
                                self.0.stack.push(VisitTask::JsxElement(child, strict));
                            }
                            JSXAttributeValue::Fragment(child) => {
                                self.0.stack.push(VisitTask::JsxFragment(child, strict));
                            }
                            JSXAttributeValue::StringLiteral(_) => {}
                        }
                    }
                }
                JSXAttributeItem::SpreadAttribute(spread) => {
                    self.0.stack.push(VisitTask::Expr(&spread.argument, strict));
                }
            }
        }
    }

    /// Push the wrapped child expression of a TypeScript type-wrapper expression.
    fn push_ts_wrapper_expr(&mut self, expr: &'a Expression<'a>) {
        let strict = self.0.strict;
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
        self.0.stack.push(VisitTask::Expr(inner, strict));
    }

    /// Push child expressions from call, `new`, dynamic `import()`, or V8 intrinsic expressions.
    fn push_call_or_import_expr(&mut self, expr: &'a Expression<'a>) {
        let strict = self.0.strict;
        if let Expression::CallExpression(call) = expr {
            self.push_arguments(&call.arguments);
            self.0.stack.push(VisitTask::Expr(&call.callee, strict));
        } else if let Expression::NewExpression(call) = expr {
            self.push_arguments(&call.arguments);
            self.0.stack.push(VisitTask::Expr(&call.callee, strict));
        } else if let Expression::ImportExpression(imp) = expr {
            if let Some(options) = &imp.options {
                self.0.stack.push(VisitTask::Expr(options, strict));
            }
            self.0.stack.push(VisitTask::Expr(&imp.source, strict));
        } else if let Expression::V8IntrinsicExpression(v8) = expr {
            self.push_arguments(&v8.arguments);
        } else {
            // Unreachable for callers passing only call, new, import, or V8 intrinsic variants.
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
            Expression::UnaryExpression(unary) => {
                self.0.stack.push(VisitTask::Expr(&unary.argument, strict));
            }
            Expression::AwaitExpression(await_expr) => {
                self.0
                    .stack
                    .push(VisitTask::Expr(&await_expr.argument, strict));
            }
            Expression::YieldExpression(yield_expr) => {
                if let Some(arg) = &yield_expr.argument {
                    self.0.stack.push(VisitTask::Expr(arg, strict));
                }
            }
            Expression::BinaryExpression(bin) => {
                self.0.stack.push(VisitTask::Expr(&bin.right, strict));
                self.0.stack.push(VisitTask::Expr(&bin.left, strict));
            }
            Expression::LogicalExpression(log) => {
                self.0.stack.push(VisitTask::Expr(&log.right, strict));
                self.0.stack.push(VisitTask::Expr(&log.left, strict));
            }
            Expression::ConditionalExpression(cond) => {
                self.0.stack.push(VisitTask::Expr(&cond.alternate, strict));
                self.0.stack.push(VisitTask::Expr(&cond.consequent, strict));
                self.0.stack.push(VisitTask::Expr(&cond.test, strict));
            }
            Expression::AssignmentExpression(assign) => {
                self.0.stack.push(VisitTask::Expr(&assign.right, strict));
                self.0
                    .stack
                    .push(VisitTask::AssignTarget(&assign.left, strict));
            }
            Expression::SequenceExpression(seq) => {
                self.0.stack.extend(
                    seq.expressions
                        .iter()
                        .rev()
                        .map(|item| VisitTask::Expr(item, strict)),
                );
            }
            Expression::CallExpression(_)
            | Expression::NewExpression(_)
            | Expression::ImportExpression(_)
            | Expression::V8IntrinsicExpression(_) => self.push_call_or_import_expr(expr),
            Expression::ArrayExpression(_) | Expression::ObjectExpression(_) => {
                self.push_collection_expr(expr);
            }
            Expression::ChainExpression(chain) => self.push_chain_element(&chain.expression),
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
                self.push_simple_assignment_target(&upd.argument);
            }
            Expression::PrivateInExpression(priv_in) => {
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
            | Expression::NewTarget(_) => {}
        }
    }

    /// Push nested default expressions and computed property keys inside a `BindingPattern`.
    pub(super) fn push_binding_pattern_children(&mut self, pat: &'a BindingPattern<'a>) {
        let strict = self.0.strict;
        match pat {
            BindingPattern::BindingIdentifier(_) => {}
            BindingPattern::AssignmentPattern(assign) => {
                self.0.stack.push(VisitTask::Expr(&assign.right, strict));
                self.0
                    .stack
                    .push(VisitTask::BindingPat(&assign.left, strict));
            }
            BindingPattern::ObjectPattern(obj) => {
                if let Some(rest) = &obj.rest {
                    self.0
                        .stack
                        .push(VisitTask::BindingPat(&rest.argument, strict));
                }
                for prop in obj.properties.iter().rev() {
                    self.0
                        .stack
                        .push(VisitTask::BindingPat(&prop.value, strict));
                    if prop.computed
                        && let Some(key_expr) = prop.key.as_expression()
                    {
                        self.0.stack.push(VisitTask::Expr(key_expr, strict));
                    }
                }
            }
            BindingPattern::ArrayPattern(arr) => {
                if let Some(rest) = &arr.rest {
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
        match mem {
            MemberExpression::ComputedMemberExpression(comp) => {
                self.0.stack.push(VisitTask::Expr(&comp.expression, strict));
                self.0.stack.push(VisitTask::Expr(&comp.object, strict));
            }
            MemberExpression::StaticMemberExpression(stat) => {
                self.0.stack.push(VisitTask::Expr(&stat.object, strict));
            }
            MemberExpression::PrivateFieldExpression(priv_mem) => {
                self.0.stack.push(VisitTask::Expr(&priv_mem.object, strict));
            }
        }
    }

    /// Push child tasks from an `AssignmentTargetMaybeDefault`.
    fn push_target_maybe_default(&mut self, target: &'a AssignmentTargetMaybeDefault<'a>) {
        let strict = self.0.strict;
        if let AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(with_def) = target {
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
            SimpleAssignmentTarget::AssignmentTargetIdentifier(_) => {}
            SimpleAssignmentTarget::TSAsExpression(cast) => {
                self.0.stack.push(VisitTask::Expr(&cast.expression, strict));
            }
            SimpleAssignmentTarget::TSSatisfiesExpression(cast) => {
                self.0.stack.push(VisitTask::Expr(&cast.expression, strict));
            }
            SimpleAssignmentTarget::TSNonNullExpression(non_null) => {
                self.0
                    .stack
                    .push(VisitTask::Expr(&non_null.expression, strict));
            }
            SimpleAssignmentTarget::TSTypeAssertion(cast) => {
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
                        if let Some(rest) = &arr.rest {
                            self.0
                                .stack
                                .push(VisitTask::AssignTarget(&rest.target, strict));
                        }
                        for elem in arr.elements.iter().rev().flatten() {
                            self.push_target_maybe_default(elem);
                        }
                    }
                    AssignmentTargetPattern::ObjectAssignmentTarget(obj) => {
                        if let Some(rest) = &obj.rest {
                            self.0
                                .stack
                                .push(VisitTask::AssignTarget(&rest.target, strict));
                        }
                        for prop in obj.properties.iter().rev() {
                            match prop {
                                AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(
                                    item,
                                ) => {
                                    if let Some(init) = &item.init {
                                        self.0.stack.push(VisitTask::Expr(init, strict));
                                    }
                                }
                                AssignmentTargetProperty::AssignmentTargetPropertyProperty(
                                    item,
                                ) => {
                                    self.push_target_maybe_default(&item.binding);
                                    if item.computed
                                        && let Some(key_expr) = item.name.as_expression()
                                    {
                                        self.0.stack.push(VisitTask::Expr(key_expr, strict));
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
