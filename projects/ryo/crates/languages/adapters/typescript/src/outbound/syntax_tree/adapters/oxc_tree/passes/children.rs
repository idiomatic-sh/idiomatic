//! Direct O(k) `ESTree` child enumeration for JavaScript, JSX, and synthetic `ESTree` nodes.

use super::super::constants::{IMPORT_META, NEW_TARGET};
use super::super::schemas::{self, NodeFormSchema};
use super::super::types::{BindingAnnotation, LexicalContext, OxcKind, OxcNode};
use super::ts_children::push_ts_decl_children;
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use core::cmp::Ordering;
use oxc_ast::ast::{
    Argument, ArrayAssignmentTarget, ArrayExpression, ArrayExpressionElement, ArrayPattern,
    ArrowFunctionExpression, AssignmentTarget, AssignmentTargetMaybeDefault,
    AssignmentTargetPattern, AssignmentTargetProperty, AssignmentTargetPropertyIdentifier,
    AssignmentTargetPropertyProperty, BindingPattern, BindingProperty, CatchClause, ChainElement,
    ChainExpression, Class, ClassBody, ClassElement, Declaration, Decorator, Directive,
    ExportDefaultDeclaration, ExportDefaultDeclarationKind, ExportNamedDeclaration,
    ExportSpecifier, Expression, ForStatement, ForStatementInit, ForStatementLeft, FormalParameter,
    FormalParameters, Function, ImportAttribute, ImportAttributeKey, ImportDeclaration,
    ImportDeclarationSpecifier, JSXAttribute, JSXAttributeItem, JSXAttributeName,
    JSXAttributeValue, JSXChild, JSXElement, JSXElementName, JSXExpression, JSXExpressionContainer,
    JSXFragment, JSXMemberExpression, JSXMemberExpressionObject, JSXOpeningElement,
    MemberExpression, ModuleDeclaration, ModuleExportName, ObjectAssignmentTarget,
    ObjectExpression, ObjectPattern, ObjectProperty, ObjectPropertyKind, PropertyKey,
    SimpleAssignmentTarget, Statement, SwitchCase, TSTypeParameterInstantiation, TemplateLiteral,
    VariableDeclaration, VariableDeclarator, WithClause,
};
use oxc_ast::{
    AstKind, match_assignment_target_pattern, match_declaration, match_expression,
    match_member_expression, match_module_declaration, match_simple_assignment_target,
};
use oxc_span::{GetSpan as _, Span};
use ryo_language::{FieldCode, Offset};

/// Push one native `AstKind` child with its exact `ESTree` field and span.
#[inline]
pub(super) fn push_native<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    kind: AstKind<'ast>,
    field: Field,
    len: Offset,
) {
    let NodeFormSchema::Emit(node) = schemas::map_node_kind(kind) else {
        return;
    };
    let mut span = kind.span();
    if let AstKind::TemplateElement(elem) = kind {
        span.start = span.start.saturating_sub(1);
        span.end = (span.end + if elem.tail { 1 } else { 2 }).min(u32::from(len));
    }
    out.push(OxcNode {
        kind: OxcKind::Native(kind),
        node,
        field: FieldCode::from(field),
        span: schemas::byte_span(span),
        context: LexicalContext::Normal,
    });
}

/// Push an optional native child if present.
#[inline]
pub(super) fn push_opt_native<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    kind: Option<AstKind<'ast>>,
    field: Field,
    len: Offset,
) {
    if let Some(item) = kind {
        push_native(out, item, field, len);
    }
}

/// Push one `JSXIdentifier` override child.
#[inline]
fn push_jsx_ident<'ast>(out: &mut Vec<OxcNode<'ast>>, kind: AstKind<'ast>, field: Field) {
    out.push(OxcNode {
        kind: OxcKind::Native(kind),
        node: Node::JSXIdentifier,
        field: FieldCode::from(field),
        span: schemas::byte_span(kind.span()),
        context: LexicalContext::JsxName,
    });
}

/// Push a synthetic `Identifier` child (`import`/`meta`, `new`/`target`, or `global`).
#[inline]
pub(super) fn push_synth(out: &mut Vec<OxcNode<'_>>, span: Span, field: Field) {
    out.push(OxcNode {
        kind: OxcKind::SyntheticIdentifier(span),
        node: Node::Identifier,
        field: FieldCode::from(field),
        span: schemas::byte_span(span),
        context: LexicalContext::Normal,
    });
}

/// Push the two synthetic identifiers of `import.meta` or `new.target`.
fn push_meta(out: &mut Vec<OxcNode<'_>>, span: Span, words: [&str; 2]) {
    let first = u32::try_from(words[0].len()).unwrap_or(0);
    let last = u32::try_from(words[1].len()).unwrap_or(0);
    push_synth(out, Span::new(span.start, span.start + first), Field::Meta);
    push_synth(out, Span::new(span.end - last, span.end), Field::Property);
}

/// Source-order comparison (wider span first on tie).
#[inline]
fn source_order(left: Span, right: Span) -> Ordering {
    left.start
        .cmp(&right.start)
        .then_with(|| right.end.cmp(&left.end))
}

/// Push an unwrapped `Expression` child.
pub(super) fn push_expr<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    expr: &'ast Expression<'ast>,
    field: Field,
    len: Offset,
) {
    let inner = expr.without_parentheses();
    if let Expression::V8IntrinsicExpression(intr) = inner {
        push_native(out, AstKind::IdentifierName(&intr.name), field, len);
        for arg in &intr.arguments {
            push_arg(out, arg, field, len);
        }
        return;
    }
    push_native(out, AstKind::from_expression(inner), field, len);
}

/// Push an optional expression child if present.
#[inline]
pub(super) fn push_opt_expr<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    expr: Option<&'ast Expression<'ast>>,
    field: Field,
    len: Offset,
) {
    if let Some(item) = expr {
        push_expr(out, item, field, len);
    }
}

/// Push a call/new `Argument`.
fn push_arg<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    arg: &'ast Argument<'ast>,
    field: Field,
    len: Offset,
) {
    match arg {
        Argument::SpreadElement(spread) => {
            push_native(out, AstKind::SpreadElement(spread), field, len);
        }
        match_expression!(Argument) => push_expr(out, arg.to_expression(), field, len),
    }
}

/// Push a `PropertyKey` child.
pub(super) fn push_prop_key<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    key: &'ast PropertyKey<'ast>,
    field: Field,
    len: Offset,
) {
    match key {
        PropertyKey::StaticIdentifier(ident) => {
            push_native(out, AstKind::IdentifierName(ident), field, len);
        }
        PropertyKey::PrivateIdentifier(ident) => {
            push_native(out, AstKind::PrivateIdentifier(ident), field, len);
        }
        match_expression!(PropertyKey) => push_expr(out, key.to_expression(), field, len),
    }
}

/// Push a `MemberExpression` child.
fn push_member<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    member: &'ast MemberExpression<'ast>,
    field: Field,
    len: Offset,
) {
    let kind = match member {
        MemberExpression::ComputedMemberExpression(comp) => AstKind::ComputedMemberExpression(comp),
        MemberExpression::StaticMemberExpression(stat) => AstKind::StaticMemberExpression(stat),
        MemberExpression::PrivateFieldExpression(priv_f) => AstKind::PrivateFieldExpression(priv_f),
    };
    push_native(out, kind, field, len);
}

/// Push a `SimpleAssignmentTarget` child.
fn push_simple_target<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    target: &'ast SimpleAssignmentTarget<'ast>,
    field: Field,
    len: Offset,
) {
    match target {
        SimpleAssignmentTarget::AssignmentTargetIdentifier(ident) => {
            push_native(out, AstKind::IdentifierReference(ident), field, len);
        }
        SimpleAssignmentTarget::TSAsExpression(expr) => {
            push_native(out, AstKind::TSAsExpression(expr), field, len);
        }
        SimpleAssignmentTarget::TSSatisfiesExpression(expr) => {
            push_native(out, AstKind::TSSatisfiesExpression(expr), field, len);
        }
        SimpleAssignmentTarget::TSNonNullExpression(expr) => {
            push_native(out, AstKind::TSNonNullExpression(expr), field, len);
        }
        SimpleAssignmentTarget::TSTypeAssertion(expr) => {
            push_native(out, AstKind::TSTypeAssertion(expr), field, len);
        }
        match_member_expression!(SimpleAssignmentTarget) => {
            push_member(out, target.to_member_expression(), field, len);
        }
    }
}

/// Push an `AssignmentTarget` child.
fn push_target<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    target: &'ast AssignmentTarget<'ast>,
    field: Field,
    len: Offset,
) {
    match target {
        match_simple_assignment_target!(AssignmentTarget) => {
            push_simple_target(out, target.to_simple_assignment_target(), field, len);
        }
        match_assignment_target_pattern!(AssignmentTarget) => {
            match target.to_assignment_target_pattern() {
                AssignmentTargetPattern::ArrayAssignmentTarget(arr) => {
                    push_native(out, AstKind::ArrayAssignmentTarget(arr), field, len);
                }
                AssignmentTargetPattern::ObjectAssignmentTarget(obj) => {
                    push_native(out, AstKind::ObjectAssignmentTarget(obj), field, len);
                }
            }
        }
    }
}

/// Push an `AssignmentTargetMaybeDefault` child.
fn push_target_default<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    target: &'ast AssignmentTargetMaybeDefault<'ast>,
    field: Field,
    len: Offset,
) {
    if let AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(with_def) = target {
        push_native(
            out,
            AstKind::AssignmentTargetWithDefault(with_def),
            field,
            len,
        );
    } else if let Some(inner) = target.as_assignment_target() {
        push_target(out, inner, field, len);
    } else {
        // Exhausted `AssignmentTargetMaybeDefault` variants.
    }
}

/// Convert a `BindingPattern` to its direct `AstKind`.
fn binding_kind<'ast>(pattern: &'ast BindingPattern<'ast>) -> AstKind<'ast> {
    match pattern {
        BindingPattern::BindingIdentifier(ident) => AstKind::BindingIdentifier(ident),
        BindingPattern::ObjectPattern(obj) => AstKind::ObjectPattern(obj),
        BindingPattern::ArrayPattern(arr) => AstKind::ArrayPattern(arr),
        BindingPattern::AssignmentPattern(assign) => AstKind::AssignmentPattern(assign),
    }
}

/// Push an `ESTree` binding node carrying optional decorators and type annotation.
fn push_binding<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    inner: AstKind<'ast>,
    decorators: &'ast [Decorator<'ast>],
    annotation: BindingAnnotation<'ast>,
    end_override: Offset,
    field: Field,
) {
    let NodeFormSchema::Emit(node) = schemas::map_node_kind(inner) else {
        return;
    };
    let mut span = inner.span();
    let override_end = u32::from(end_override);
    if override_end > span.end {
        span.end = override_end;
    }
    let kind = if decorators.is_empty() && matches!(annotation, BindingAnnotation::Absent) {
        OxcKind::Native(inner)
    } else {
        OxcKind::AnnotatedBinding {
            inner,
            decorators,
            annotation,
        }
    };
    out.push(OxcNode {
        kind,
        node,
        field: FieldCode::from(field),
        span: schemas::byte_span(span),
        context: LexicalContext::Normal,
    });
}

/// Push the inner binding or `AssignmentPattern` of a `FormalParameter`.
fn push_param_inner<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    param: &'ast FormalParameter<'ast>,
    field: Field,
    decorators: &'ast [Decorator<'ast>],
) {
    if let Some(init) = &param.initializer {
        let span = Span::new(param.pattern.span().start, init.span().end);
        out.push(OxcNode {
            kind: OxcKind::ParameterDefault(param),
            node: Node::AssignmentPattern,
            field: FieldCode::from(field),
            span: schemas::byte_span(span),
            context: LexicalContext::Normal,
        });
        return;
    }
    let ann = param
        .type_annotation
        .as_deref()
        .map_or(BindingAnnotation::Absent, BindingAnnotation::Present);
    let end = param
        .type_annotation
        .as_ref()
        .map(|ty| ty.span.end)
        .or_else(|| param.optional.then_some(param.pattern.span().end + 1))
        .unwrap_or(0);
    push_binding(
        out,
        binding_kind(&param.pattern),
        decorators,
        ann,
        end.into(),
        field,
    );
}

/// Push formal parameters and rest parameter in `ESTree` shape.
pub(super) fn push_params<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    params: &'ast FormalParameters<'ast>,
    field: Field,
) {
    for param in &params.items {
        if param.accessibility.is_some() || param.readonly || param.r#override {
            out.push(OxcNode {
                kind: OxcKind::ParameterProperty(param),
                node: Node::TSParameterProperty,
                field: FieldCode::from(field),
                span: schemas::byte_span(param.span),
                context: LexicalContext::Normal,
            });
        } else {
            push_param_inner(out, param, field, &param.decorators);
        }
    }
    if let Some(rest) = &params.rest {
        let ann = rest
            .type_annotation
            .as_deref()
            .map_or(BindingAnnotation::Absent, BindingAnnotation::Present);
        let end = rest.type_annotation.as_ref().map_or(0, |ty| ty.span.end);
        push_binding(
            out,
            AstKind::BindingRestElement(&rest.rest),
            &rest.decorators,
            ann,
            end.into(),
            field,
        );
    }
}

/// Push a `Declaration` child.
fn push_decl<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    decl: &'ast Declaration<'ast>,
    field: Field,
    len: Offset,
) {
    let kind = match decl {
        Declaration::VariableDeclaration(item) => AstKind::VariableDeclaration(item),
        Declaration::FunctionDeclaration(item) => AstKind::Function(item),
        Declaration::ClassDeclaration(item) => AstKind::Class(item),
        Declaration::TSTypeAliasDeclaration(item) => AstKind::TSTypeAliasDeclaration(item),
        Declaration::TSInterfaceDeclaration(item) => AstKind::TSInterfaceDeclaration(item),
        Declaration::TSEnumDeclaration(item) => AstKind::TSEnumDeclaration(item),
        Declaration::TSModuleDeclaration(item) => AstKind::TSModuleDeclaration(item),
        Declaration::TSGlobalDeclaration(item) => AstKind::TSGlobalDeclaration(item),
        Declaration::TSImportEqualsDeclaration(item) => AstKind::TSImportEqualsDeclaration(item),
    };
    push_native(out, kind, field, len);
}

/// Push a `ModuleDeclaration` child.
fn push_mod_decl<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    decl: &'ast ModuleDeclaration<'ast>,
    field: Field,
    len: Offset,
) {
    let kind = match decl {
        ModuleDeclaration::ImportDeclaration(item) => AstKind::ImportDeclaration(item),
        ModuleDeclaration::ExportAllDeclaration(item) => AstKind::ExportAllDeclaration(item),
        ModuleDeclaration::ExportDefaultDeclaration(item) => {
            AstKind::ExportDefaultDeclaration(item)
        }
        ModuleDeclaration::ExportNamedDeclaration(item) => AstKind::ExportNamedDeclaration(item),
        ModuleDeclaration::TSExportAssignment(item) => AstKind::TSExportAssignment(item),
        ModuleDeclaration::TSNamespaceExportDeclaration(item) => {
            AstKind::TSNamespaceExportDeclaration(item)
        }
    };
    push_native(out, kind, field, len);
}

/// Push a `Statement` child.
pub(super) fn push_stmt<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    stmt: &'ast Statement<'ast>,
    field: Field,
    len: Offset,
) {
    match stmt {
        Statement::BlockStatement(item) => {
            push_native(out, AstKind::BlockStatement(item), field, len);
        }
        Statement::BreakStatement(item) => {
            push_native(out, AstKind::BreakStatement(item), field, len);
        }
        Statement::ContinueStatement(item) => {
            push_native(out, AstKind::ContinueStatement(item), field, len);
        }
        Statement::DebuggerStatement(item) => {
            push_native(out, AstKind::DebuggerStatement(item), field, len);
        }
        Statement::DoWhileStatement(item) => {
            push_native(out, AstKind::DoWhileStatement(item), field, len);
        }
        Statement::EmptyStatement(item) => {
            push_native(out, AstKind::EmptyStatement(item), field, len);
        }
        Statement::ExpressionStatement(item) => {
            push_native(out, AstKind::ExpressionStatement(item), field, len);
        }
        Statement::ForInStatement(item) => {
            push_native(out, AstKind::ForInStatement(item), field, len);
        }
        Statement::ForOfStatement(item) => {
            push_native(out, AstKind::ForOfStatement(item), field, len);
        }
        Statement::ForStatement(item) => {
            push_native(out, AstKind::ForStatement(item), field, len);
        }
        Statement::IfStatement(item) => push_native(out, AstKind::IfStatement(item), field, len),
        Statement::LabeledStatement(item) => {
            push_native(out, AstKind::LabeledStatement(item), field, len);
        }
        Statement::ReturnStatement(item) => {
            push_native(out, AstKind::ReturnStatement(item), field, len);
        }
        Statement::SwitchStatement(item) => {
            push_native(out, AstKind::SwitchStatement(item), field, len);
        }
        Statement::ThrowStatement(item) => {
            push_native(out, AstKind::ThrowStatement(item), field, len);
        }
        Statement::TryStatement(item) => {
            push_native(out, AstKind::TryStatement(item), field, len);
        }
        Statement::WhileStatement(item) => {
            push_native(out, AstKind::WhileStatement(item), field, len);
        }
        Statement::WithStatement(item) => {
            push_native(out, AstKind::WithStatement(item), field, len);
        }
        match_declaration!(Statement) => push_decl(out, stmt.to_declaration(), field, len),
        match_module_declaration!(Statement) => {
            push_mod_decl(out, stmt.to_module_declaration(), field, len);
        }
    }
}

/// Push an optional statement child if present.
#[inline]
fn push_opt_stmt<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    stmt: Option<&'ast Statement<'ast>>,
    field: Field,
    len: Offset,
) {
    if let Some(item) = stmt {
        push_stmt(out, item, field, len);
    }
}

/// Push a slice of directives and statements in `Field::Body`.
pub(super) fn push_body_stmts<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    directives: &'ast [Directive<'ast>],
    stmts: &'ast [Statement<'ast>],
    len: Offset,
) {
    for dir in directives {
        push_native(out, AstKind::Directive(dir), Field::Body, len);
    }
    for stmt in stmts {
        push_stmt(out, stmt, Field::Body, len);
    }
}

/// Push decorators in `Field::Decorators`.
fn push_decorators<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    decorators: &'ast [Decorator<'ast>],
    len: Offset,
) {
    for dec in decorators {
        push_native(out, AstKind::Decorator(dec), Field::Decorators, len);
    }
}

/// Push `WithClause` attributes in `Field::Attributes`.
fn push_with_clause<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    clause: Option<&'ast WithClause<'ast>>,
    len: Offset,
) {
    if let Some(inner) = clause {
        for attr in &inner.with_entries {
            push_native(out, AstKind::ImportAttribute(attr), Field::Attributes, len);
        }
    }
}

/// Push a `ModuleExportName` child.
fn push_export_name<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    name: &'ast ModuleExportName<'ast>,
    field: Field,
    len: Offset,
) {
    let kind = match name {
        ModuleExportName::IdentifierName(item) => AstKind::IdentifierName(item),
        ModuleExportName::IdentifierReference(item) => AstKind::IdentifierReference(item),
        ModuleExportName::StringLiteral(item) => AstKind::StringLiteral(item),
    };
    push_native(out, kind, field, len);
}

/// Push a `JSXElementName` child.
fn push_jsx_name<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    name: &'ast JSXElementName<'ast>,
    field: Field,
    len: Offset,
) {
    match name {
        JSXElementName::Identifier(item) => {
            push_jsx_ident(out, AstKind::JSXIdentifier(item), field);
        }
        JSXElementName::IdentifierReference(item) => {
            push_jsx_ident(out, AstKind::IdentifierReference(item), field);
        }
        JSXElementName::NamespacedName(item) => {
            push_native(out, AstKind::JSXNamespacedName(item), field, len);
        }
        JSXElementName::MemberExpression(item) => {
            push_native(out, AstKind::JSXMemberExpression(item), field, len);
        }
        JSXElementName::ThisExpression(item) => {
            push_native(out, AstKind::ThisExpression(item), field, len);
        }
    }
}

/// Push a `JSXChild` child.
fn push_jsx_child<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    child: &'ast JSXChild<'ast>,
    field: Field,
    len: Offset,
) {
    let kind = match child {
        JSXChild::Text(item) => AstKind::JSXText(item),
        JSXChild::Element(item) => AstKind::JSXElement(item),
        JSXChild::Fragment(item) => AstKind::JSXFragment(item),
        JSXChild::ExpressionContainer(item) => AstKind::JSXExpressionContainer(item),
        JSXChild::Spread(item) => AstKind::JSXSpreadChild(item),
    };
    push_native(out, kind, field, len);
}

/// Push the left side of a `for-in` or `for-of` loop.
fn push_for_left<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    left: &'ast ForStatementLeft<'ast>,
    len: Offset,
) {
    if let ForStatementLeft::VariableDeclaration(decl) = left {
        push_native(out, AstKind::VariableDeclaration(decl), Field::Left, len);
    } else if let Some(target) = left.as_assignment_target() {
        push_target(out, target, Field::Left, len);
    } else {
        // Exhausted `ForStatementLeft` variants.
    }
}

/// Push children of a `ForStatement`.
fn push_for_stmt<'ast>(out: &mut Vec<OxcNode<'ast>>, stmt: &'ast ForStatement<'ast>, len: Offset) {
    if let Some(init) = &stmt.init {
        match init {
            ForStatementInit::VariableDeclaration(decl) => {
                push_native(out, AstKind::VariableDeclaration(decl), Field::Init, len);
            }
            match_expression!(ForStatementInit) => {
                push_expr(out, init.to_expression(), Field::Init, len);
            }
        }
    }
    push_opt_expr(out, stmt.test.as_ref(), Field::Test, len);
    push_opt_expr(out, stmt.update.as_ref(), Field::Update, len);
    push_stmt(out, &stmt.body, Field::Body, len);
}

/// Push children of a `CatchClause`.
fn push_catch_clause<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    clause: &'ast CatchClause<'ast>,
    len: Offset,
) {
    if let Some(param) = &clause.param {
        let ann = param
            .type_annotation
            .as_deref()
            .map_or(BindingAnnotation::Absent, BindingAnnotation::Present);
        let end = param.type_annotation.as_ref().map_or(0, |ty| ty.span.end);
        push_binding(
            out,
            binding_kind(&param.pattern),
            &[],
            ann,
            end.into(),
            Field::Param,
        );
    }
    push_native(out, AstKind::BlockStatement(&clause.body), Field::Body, len);
}

/// Push children of an `ArrayExpression`.
fn push_array_expr<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    arr: &'ast ArrayExpression<'ast>,
    len: Offset,
) {
    for elem in &arr.elements {
        match elem {
            ArrayExpressionElement::SpreadElement(spread) => {
                push_native(out, AstKind::SpreadElement(spread), Field::Elements, len);
            }
            ArrayExpressionElement::Elision(_) => {}
            match_expression!(ArrayExpressionElement) => {
                push_expr(out, elem.to_expression(), Field::Elements, len);
            }
        }
    }
}

/// Push children of an `ObjectExpression`.
fn push_object_expr<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    obj: &'ast ObjectExpression<'ast>,
    len: Offset,
) {
    for prop in &obj.properties {
        match prop {
            ObjectPropertyKind::ObjectProperty(obj_prop) => {
                push_native(
                    out,
                    AstKind::ObjectProperty(obj_prop),
                    Field::Properties,
                    len,
                );
            }
            ObjectPropertyKind::SpreadProperty(spread) => {
                push_native(out, AstKind::SpreadElement(spread), Field::Properties, len);
            }
        }
    }
}

/// Push key/value pair in source order.
fn push_object_prop<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    prop: &'ast ObjectProperty<'ast>,
    len: Offset,
) {
    if source_order(prop.value.span(), prop.key.span()) == Ordering::Less {
        push_expr(out, &prop.value, Field::Value, len);
        push_prop_key(out, &prop.key, Field::Key, len);
    } else {
        push_prop_key(out, &prop.key, Field::Key, len);
        push_expr(out, &prop.value, Field::Value, len);
    }
}

/// Push interleaved template quasis and expressions.
fn push_template_lit<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    tpl: &'ast TemplateLiteral<'ast>,
    len: Offset,
) {
    let mut exprs = tpl.expressions.iter();
    for quasi in &tpl.quasis {
        push_native(out, AstKind::TemplateElement(quasi), Field::Quasis, len);
        push_opt_expr(out, exprs.next(), Field::Expressions, len);
    }
}

/// Push callee, type arguments, and call/new arguments.
fn push_invocation<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    callee: &'ast Expression<'ast>,
    type_args: Option<&'ast TSTypeParameterInstantiation<'ast>>,
    args: &'ast [Argument<'ast>],
    len: Offset,
) {
    push_expr(out, callee, Field::Callee, len);
    push_opt_native(
        out,
        type_args.map(AstKind::TSTypeParameterInstantiation),
        Field::TypeArguments,
        len,
    );
    for arg in args {
        push_arg(out, arg, Field::Arguments, len);
    }
}

/// Push children of a `ChainExpression`.
fn push_chain_expr<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    chain: &'ast ChainExpression<'ast>,
    len: Offset,
) {
    match &chain.expression {
        ChainElement::CallExpression(call) => {
            push_native(out, AstKind::CallExpression(call), Field::Expression, len);
        }
        ChainElement::TSNonNullExpression(non_null) => {
            push_native(
                out,
                AstKind::TSNonNullExpression(non_null),
                Field::Expression,
                len,
            );
        }
        match_member_expression!(ChainElement) => {
            push_member(
                out,
                chain.expression.to_member_expression(),
                Field::Expression,
                len,
            );
        }
    }
}

/// Push children of an `ArrowFunctionExpression`.
fn push_arrow_fn<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    func: &'ast ArrowFunctionExpression<'ast>,
    len: Offset,
) {
    push_opt_native(
        out,
        func.type_parameters
            .as_deref()
            .map(AstKind::TSTypeParameterDeclaration),
        Field::TypeParameters,
        len,
    );
    push_params(out, &func.params, Field::Params);
    push_opt_native(
        out,
        func.return_type.as_deref().map(AstKind::TSTypeAnnotation),
        Field::ReturnType,
        len,
    );
    if let Some(expr) = func.get_expression() {
        push_expr(out, expr, Field::Body, len);
    } else {
        push_native(out, AstKind::FunctionBody(&func.body), Field::Body, len);
    }
}

/// Push children of a `Function`.
fn push_function<'ast>(out: &mut Vec<OxcNode<'ast>>, func: &'ast Function<'ast>, len: Offset) {
    push_opt_native(
        out,
        func.id.as_ref().map(AstKind::BindingIdentifier),
        Field::Id,
        len,
    );
    push_opt_native(
        out,
        func.type_parameters
            .as_deref()
            .map(AstKind::TSTypeParameterDeclaration),
        Field::TypeParameters,
        len,
    );
    push_opt_native(
        out,
        func.this_param.as_deref().map(AstKind::TSThisParameter),
        Field::Params,
        len,
    );
    push_params(out, &func.params, Field::Params);
    push_opt_native(
        out,
        func.return_type.as_deref().map(AstKind::TSTypeAnnotation),
        Field::ReturnType,
        len,
    );
    push_opt_native(
        out,
        func.body.as_deref().map(AstKind::FunctionBody),
        Field::Body,
        len,
    );
}

/// Push children of a `Class`.
fn push_class<'ast>(out: &mut Vec<OxcNode<'ast>>, class: &'ast Class<'ast>, len: Offset) {
    push_decorators(out, &class.decorators, len);
    push_opt_native(
        out,
        class.id.as_ref().map(AstKind::BindingIdentifier),
        Field::Id,
        len,
    );
    push_opt_native(
        out,
        class
            .type_parameters
            .as_deref()
            .map(AstKind::TSTypeParameterDeclaration),
        Field::TypeParameters,
        len,
    );
    push_opt_expr(out, class.super_class.as_ref(), Field::SuperClass, len);
    push_opt_native(
        out,
        class
            .super_type_arguments
            .as_deref()
            .map(AstKind::TSTypeParameterInstantiation),
        Field::SuperTypeArguments,
        len,
    );
    for imp in &class.implements {
        push_native(out, AstKind::TSClassImplements(imp), Field::Implements, len);
    }
    push_native(out, AstKind::ClassBody(&class.body), Field::Body, len);
}

/// Push children of a `ClassBody`.
fn push_class_body<'ast>(out: &mut Vec<OxcNode<'ast>>, body: &'ast ClassBody<'ast>, len: Offset) {
    for elem in &body.body {
        let child = match elem {
            ClassElement::StaticBlock(item) => AstKind::StaticBlock(item),
            ClassElement::MethodDefinition(item) => AstKind::MethodDefinition(item),
            ClassElement::PropertyDefinition(item) => AstKind::PropertyDefinition(item),
            ClassElement::AccessorProperty(item) => AstKind::AccessorProperty(item),
            ClassElement::TSIndexSignature(item) => AstKind::TSIndexSignature(item),
        };
        push_native(out, child, Field::Body, len);
    }
}

/// Push children of an `ImportDeclaration`.
fn push_import_decl<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    decl: &'ast ImportDeclaration<'ast>,
    len: Offset,
) {
    if let Some(specs) = &decl.specifiers {
        for spec in specs {
            let child = match spec {
                ImportDeclarationSpecifier::ImportSpecifier(item) => AstKind::ImportSpecifier(item),
                ImportDeclarationSpecifier::ImportDefaultSpecifier(item) => {
                    AstKind::ImportDefaultSpecifier(item)
                }
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(item) => {
                    AstKind::ImportNamespaceSpecifier(item)
                }
            };
            push_native(out, child, Field::Specifiers, len);
        }
    }
    push_native(
        out,
        AstKind::StringLiteral(&decl.source),
        Field::Source,
        len,
    );
    push_with_clause(out, decl.with_clause.as_deref(), len);
}

/// Push children of an `ExportDefaultDeclaration`.
fn push_export_default<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    decl: &'ast ExportDefaultDeclaration<'ast>,
    len: Offset,
) {
    match &decl.declaration {
        ExportDefaultDeclarationKind::FunctionDeclaration(item) => {
            push_native(out, AstKind::Function(item), Field::Declaration, len);
        }
        ExportDefaultDeclarationKind::ClassDeclaration(item) => {
            push_native(out, AstKind::Class(item), Field::Declaration, len);
        }
        ExportDefaultDeclarationKind::TSInterfaceDeclaration(item) => {
            push_native(
                out,
                AstKind::TSInterfaceDeclaration(item),
                Field::Declaration,
                len,
            );
        }
        match_expression!(ExportDefaultDeclarationKind) => {
            push_expr(
                out,
                decl.declaration.to_expression(),
                Field::Declaration,
                len,
            );
        }
    }
}

/// Push children of an `ExportNamedDeclaration`.
fn push_export_named<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    decl: &'ast ExportNamedDeclaration<'ast>,
    len: Offset,
) {
    if let Some(inner) = &decl.declaration {
        push_decl(out, inner, Field::Declaration, len);
    }
    for spec in &decl.specifiers {
        push_native(out, AstKind::ExportSpecifier(spec), Field::Specifiers, len);
    }
    push_opt_native(
        out,
        decl.source.as_ref().map(AstKind::StringLiteral),
        Field::Source,
        len,
    );
    push_with_clause(out, decl.with_clause.as_deref(), len);
}

/// Push children of `ExportSpecifier` in source order.
fn push_export_spec<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    spec: &'ast ExportSpecifier<'ast>,
    len: Offset,
) {
    if spec.local.span().start == spec.exported.span().start {
        push_export_name(out, &spec.local, Field::Exported, len);
        push_export_name(out, &spec.exported, Field::Local, len);
    } else {
        push_export_name(out, &spec.local, Field::Local, len);
        push_export_name(out, &spec.exported, Field::Exported, len);
    }
}

/// Push `ESTree` children of shorthand destructuring `({ x } = obj)` or `({ x = 1 } = obj)`.
fn push_assign_ident_prop<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    prop: &'ast AssignmentTargetPropertyIdentifier<'ast>,
    len: Offset,
) {
    // Property key is a non-binding identifier; only the value holds the writable reference.
    out.push(OxcNode {
        kind: OxcKind::SyntheticIdentifier(prop.binding.span),
        node: Node::Identifier,
        field: FieldCode::from(Field::Key),
        span: schemas::byte_span(prop.binding.span),
        context: LexicalContext::Normal,
    });
    if prop.init.is_some() {
        out.push(OxcNode {
            kind: OxcKind::AssignTargetDefault(prop),
            node: Node::AssignmentPattern,
            field: FieldCode::from(Field::Value),
            span: schemas::byte_span(prop.span),
            context: LexicalContext::Normal,
        });
    } else {
        push_native(
            out,
            AstKind::IdentifierReference(&prop.binding),
            Field::Value,
            len,
        );
    }
}

/// Push children of an `ObjectAssignmentTarget`.
fn push_object_assign_target<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    obj: &'ast ObjectAssignmentTarget<'ast>,
    len: Offset,
) {
    for prop in &obj.properties {
        match prop {
            AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(item) => {
                push_native(
                    out,
                    AstKind::AssignmentTargetPropertyIdentifier(item),
                    Field::Properties,
                    len,
                );
            }
            AssignmentTargetProperty::AssignmentTargetPropertyProperty(item) => {
                push_native(
                    out,
                    AstKind::AssignmentTargetPropertyProperty(item),
                    Field::Properties,
                    len,
                );
            }
        }
    }
    push_opt_native(
        out,
        obj.rest.as_deref().map(AstKind::AssignmentTargetRest),
        Field::Properties,
        len,
    );
}

/// Push children of a `JSXOpeningElement`.
fn push_jsx_opening<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    open: &'ast JSXOpeningElement<'ast>,
    len: Offset,
) {
    push_jsx_name(out, &open.name, Field::Name, len);
    push_opt_native(
        out,
        open.type_arguments
            .as_deref()
            .map(AstKind::TSTypeParameterInstantiation),
        Field::TypeArguments,
        len,
    );
    for attr in &open.attributes {
        match attr {
            JSXAttributeItem::Attribute(item) => {
                push_native(out, AstKind::JSXAttribute(item), Field::Attributes, len);
            }
            JSXAttributeItem::SpreadAttribute(item) => {
                push_native(
                    out,
                    AstKind::JSXSpreadAttribute(item),
                    Field::Attributes,
                    len,
                );
            }
        }
    }
}

/// Push children of a `JSXAttribute`.
fn push_jsx_attr<'ast>(out: &mut Vec<OxcNode<'ast>>, attr: &'ast JSXAttribute<'ast>, len: Offset) {
    match &attr.name {
        JSXAttributeName::Identifier(ident) => {
            push_jsx_ident(out, AstKind::JSXIdentifier(ident), Field::Name);
        }
        JSXAttributeName::NamespacedName(ns) => {
            push_native(out, AstKind::JSXNamespacedName(ns), Field::Name, len);
        }
    }
    if let Some(val) = &attr.value {
        let child = match val {
            JSXAttributeValue::StringLiteral(item) => AstKind::StringLiteral(item),
            JSXAttributeValue::ExpressionContainer(item) => AstKind::JSXExpressionContainer(item),
            JSXAttributeValue::Element(item) => AstKind::JSXElement(item),
            JSXAttributeValue::Fragment(item) => AstKind::JSXFragment(item),
        };
        push_native(out, child, Field::Value, len);
    }
}

/// Push children of a `JSXMemberExpression`.
fn push_jsx_member<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    expr: &'ast JSXMemberExpression<'ast>,
    len: Offset,
) {
    match &expr.object {
        JSXMemberExpressionObject::IdentifierReference(ident) => {
            push_jsx_ident(out, AstKind::IdentifierReference(ident), Field::Object);
        }
        JSXMemberExpressionObject::MemberExpression(member) => {
            push_native(
                out,
                AstKind::JSXMemberExpression(member),
                Field::Object,
                len,
            );
        }
        JSXMemberExpressionObject::ThisExpression(this_e) => {
            push_native(out, AstKind::ThisExpression(this_e), Field::Object, len);
        }
    }
    push_jsx_ident(out, AstKind::JSXIdentifier(&expr.property), Field::Property);
}

/// Push children of a `SwitchCase`.
fn push_switch_case<'ast>(out: &mut Vec<OxcNode<'ast>>, case: &'ast SwitchCase<'ast>, len: Offset) {
    push_opt_expr(out, case.test.as_ref(), Field::Test, len);
    for stmt in &case.consequent {
        push_stmt(out, stmt, Field::Consequent, len);
    }
}

/// Push a slice of `SwitchCase`s.
fn push_switch_cases<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    branches: &'ast [SwitchCase<'ast>],
    len: Offset,
) {
    for branch in branches {
        push_native(out, AstKind::SwitchCase(branch), Field::Cases, len);
    }
}

/// Push a slice of `Expression`s in one field.
fn push_expr_slice<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    exprs: &'ast [Expression<'ast>],
    field: Field,
    len: Offset,
) {
    for expr in exprs {
        push_expr(out, expr, field, len);
    }
}

/// Push children of a `VariableDeclaration`.
fn push_var_decl<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    decl: &'ast VariableDeclaration<'ast>,
    len: Offset,
) {
    for item in &decl.declarations {
        push_native(
            out,
            AstKind::VariableDeclarator(item),
            Field::Declarations,
            len,
        );
    }
}

/// Push children of a `VariableDeclarator`.
fn push_var_declarator<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    decl: &'ast VariableDeclarator<'ast>,
    len: Offset,
) {
    let ann = decl
        .type_annotation
        .as_deref()
        .map_or(BindingAnnotation::Absent, BindingAnnotation::Present);
    let end = decl.type_annotation.as_ref().map_or(0, |ty| ty.span.end);
    push_binding(out, binding_kind(&decl.id), &[], ann, end.into(), Field::Id);
    push_opt_expr(out, decl.init.as_ref(), Field::Init, len);
}

/// Push children of an `ImportAttribute`.
fn push_import_attr<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    attr: &'ast ImportAttribute<'ast>,
    len: Offset,
) {
    let key = match &attr.key {
        ImportAttributeKey::Identifier(ident) => AstKind::IdentifierName(ident),
        ImportAttributeKey::StringLiteral(lit) => AstKind::StringLiteral(lit),
    };
    push_native(out, key, Field::Key, len);
    push_native(out, AstKind::StringLiteral(&attr.value), Field::Value, len);
}

/// Push children of an `ArrayAssignmentTarget`.
fn push_array_assign_target<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    arr: &'ast ArrayAssignmentTarget<'ast>,
    len: Offset,
) {
    for elem in arr.elements.iter().flatten() {
        push_target_default(out, elem, Field::Elements, len);
    }
    push_opt_native(
        out,
        arr.rest.as_deref().map(AstKind::AssignmentTargetRest),
        Field::Elements,
        len,
    );
}

/// Push children of an `AssignmentTargetPropertyProperty`.
fn push_assign_prop<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    prop: &'ast AssignmentTargetPropertyProperty<'ast>,
    len: Offset,
) {
    if source_order(prop.binding.span(), prop.name.span()) == Ordering::Less {
        push_target_default(out, &prop.binding, Field::Value, len);
        push_prop_key(out, &prop.name, Field::Key, len);
    } else {
        push_prop_key(out, &prop.name, Field::Key, len);
        push_target_default(out, &prop.binding, Field::Value, len);
    }
}

/// Push children of a `BindingProperty`.
fn push_binding_prop<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    prop: &'ast BindingProperty<'ast>,
    len: Offset,
) {
    if source_order(prop.value.span(), prop.key.span()) == Ordering::Less {
        push_native(out, binding_kind(&prop.value), Field::Value, len);
        push_prop_key(out, &prop.key, Field::Key, len);
    } else {
        push_prop_key(out, &prop.key, Field::Key, len);
        push_native(out, binding_kind(&prop.value), Field::Value, len);
    }
}

/// Push children of an `ObjectPattern`.
fn push_object_pattern<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    obj: &'ast ObjectPattern<'ast>,
    len: Offset,
) {
    for prop in &obj.properties {
        push_native(out, AstKind::BindingProperty(prop), Field::Properties, len);
    }
    push_opt_native(
        out,
        obj.rest.as_deref().map(AstKind::BindingRestElement),
        Field::Properties,
        len,
    );
}

/// Push children of an `ArrayPattern`.
fn push_array_pattern<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    arr: &'ast ArrayPattern<'ast>,
    len: Offset,
) {
    for elem in arr.elements.iter().flatten() {
        push_native(out, binding_kind(elem), Field::Elements, len);
    }
    push_opt_native(
        out,
        arr.rest.as_deref().map(AstKind::BindingRestElement),
        Field::Elements,
        len,
    );
}

/// Push children of a `JSXElement`.
fn push_jsx_element<'ast>(out: &mut Vec<OxcNode<'ast>>, elem: &'ast JSXElement<'ast>, len: Offset) {
    push_native(
        out,
        AstKind::JSXOpeningElement(&elem.opening_element),
        Field::OpeningElement,
        len,
    );
    for child in &elem.children {
        push_jsx_child(out, child, Field::Children, len);
    }
    push_opt_native(
        out,
        elem.closing_element
            .as_deref()
            .map(AstKind::JSXClosingElement),
        Field::ClosingElement,
        len,
    );
}

/// Push children of a `JSXFragment`.
fn push_jsx_fragment<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    frag: &'ast JSXFragment<'ast>,
    len: Offset,
) {
    push_native(
        out,
        AstKind::JSXOpeningFragment(&frag.opening_fragment),
        Field::OpeningFragment,
        len,
    );
    for child in &frag.children {
        push_jsx_child(out, child, Field::Children, len);
    }
    push_native(
        out,
        AstKind::JSXClosingFragment(&frag.closing_fragment),
        Field::ClosingFragment,
        len,
    );
}

/// Push children of a `JSXExpressionContainer`.
fn push_jsx_expr_container<'ast>(
    out: &mut Vec<OxcNode<'ast>>,
    container: &'ast JSXExpressionContainer<'ast>,
    len: Offset,
) {
    match &container.expression {
        JSXExpression::EmptyExpression(empty) => {
            push_native(
                out,
                AstKind::JSXEmptyExpression(empty),
                Field::Expression,
                len,
            );
        }
        match_expression!(JSXExpression) => {
            push_expr(
                out,
                container.expression.to_expression(),
                Field::Expression,
                len,
            );
        }
    }
}

/// Exhaustive O(k) direct child enumeration across all 189 `AstKind` variants (zero wildcards).
macro_rules! push_ast_children {
    ($kind:expr, $len:expr, $out:expr) => {
        match $kind {
            AstKind::Program(it) => push_body_stmts($out, &it.directives, &it.body, $len),
            AstKind::Directive(it) => push_native(
                $out,
                AstKind::StringLiteral(&it.expression),
                Field::Expression,
                $len,
            ),
            AstKind::BlockStatement(it) => push_body_stmts($out, &[], &it.body, $len),
            AstKind::FunctionBody(it) => {
                push_body_stmts($out, &it.directives, &it.statements, $len)
            }
            AstKind::StaticBlock(it) => push_body_stmts($out, &[], &it.body, $len),
            AstKind::ExpressionStatement(it) => {
                push_expr($out, &it.expression, Field::Expression, $len)
            }
            AstKind::IfStatement(it) => {
                push_expr($out, &it.test, Field::Test, $len);
                push_stmt($out, &it.consequent, Field::Consequent, $len);
                push_opt_stmt($out, it.alternate.as_ref(), Field::Alternate, $len);
            }
            AstKind::DoWhileStatement(it) => {
                push_stmt($out, &it.body, Field::Body, $len);
                push_expr($out, &it.test, Field::Test, $len);
            }
            AstKind::WhileStatement(it) => {
                push_expr($out, &it.test, Field::Test, $len);
                push_stmt($out, &it.body, Field::Body, $len);
            }
            AstKind::ForStatement(it) => push_for_stmt($out, it, $len),
            AstKind::ForInStatement(it) => {
                push_for_left($out, &it.left, $len);
                push_expr($out, &it.right, Field::Right, $len);
                push_stmt($out, &it.body, Field::Body, $len);
            }
            AstKind::ForOfStatement(it) => {
                push_for_left($out, &it.left, $len);
                push_expr($out, &it.right, Field::Right, $len);
                push_stmt($out, &it.body, Field::Body, $len);
            }
            AstKind::ContinueStatement(it) => push_opt_native(
                $out,
                it.label.as_ref().map(AstKind::LabelIdentifier),
                Field::Label,
                $len,
            ),
            AstKind::BreakStatement(it) => push_opt_native(
                $out,
                it.label.as_ref().map(AstKind::LabelIdentifier),
                Field::Label,
                $len,
            ),
            AstKind::ReturnStatement(it) => {
                push_opt_expr($out, it.argument.as_ref(), Field::Argument, $len)
            }
            AstKind::WithStatement(it) => {
                push_expr($out, &it.object, Field::Object, $len);
                push_stmt($out, &it.body, Field::Body, $len);
            }
            AstKind::SwitchStatement(it) => {
                push_expr($out, &it.discriminant, Field::Discriminant, $len);
                push_switch_cases($out, &it.cases, $len);
            }
            AstKind::SwitchCase(it) => push_switch_case($out, it, $len),
            AstKind::LabeledStatement(it) => {
                push_native(
                    $out,
                    AstKind::LabelIdentifier(&it.label),
                    Field::Label,
                    $len,
                );
                push_stmt($out, &it.body, Field::Body, $len);
            }
            AstKind::ThrowStatement(it) => push_expr($out, &it.argument, Field::Argument, $len),
            AstKind::TryStatement(it) => {
                push_native($out, AstKind::BlockStatement(&it.block), Field::Block, $len);
                push_opt_native(
                    $out,
                    it.handler.as_deref().map(AstKind::CatchClause),
                    Field::Handler,
                    $len,
                );
                push_opt_native(
                    $out,
                    it.finalizer.as_deref().map(AstKind::BlockStatement),
                    Field::Finalizer,
                    $len,
                );
            }
            AstKind::CatchClause(it) => push_catch_clause($out, it, $len),
            AstKind::ArrayExpression(it) => push_array_expr($out, it, $len),
            AstKind::ObjectExpression(it) => push_object_expr($out, it, $len),
            AstKind::ObjectProperty(it) => push_object_prop($out, it, $len),
            AstKind::TemplateLiteral(it) => push_template_lit($out, it, $len),
            AstKind::TaggedTemplateExpression(it) => {
                push_expr($out, &it.tag, Field::Tag, $len);
                push_opt_native(
                    $out,
                    it.type_arguments
                        .as_deref()
                        .map(AstKind::TSTypeParameterInstantiation),
                    Field::TypeArguments,
                    $len,
                );
                push_native(
                    $out,
                    AstKind::TemplateLiteral(&it.quasi),
                    Field::Quasi,
                    $len,
                );
            }
            AstKind::ComputedMemberExpression(it) => {
                push_expr($out, &it.object, Field::Object, $len);
                push_expr($out, &it.expression, Field::Property, $len);
            }
            AstKind::StaticMemberExpression(it) => {
                push_expr($out, &it.object, Field::Object, $len);
                push_native(
                    $out,
                    AstKind::IdentifierName(&it.property),
                    Field::Property,
                    $len,
                );
            }
            AstKind::PrivateFieldExpression(it) => {
                push_expr($out, &it.object, Field::Object, $len);
                push_native(
                    $out,
                    AstKind::PrivateIdentifier(&it.field),
                    Field::Property,
                    $len,
                );
            }
            AstKind::CallExpression(it) => push_invocation(
                $out,
                &it.callee,
                it.type_arguments.as_deref(),
                &it.arguments,
                $len,
            ),
            AstKind::NewExpression(it) => push_invocation(
                $out,
                &it.callee,
                it.type_arguments.as_deref(),
                &it.arguments,
                $len,
            ),
            AstKind::ImportMeta(it) => push_meta($out, it.span, IMPORT_META),
            AstKind::NewTarget(it) => push_meta($out, it.span, NEW_TARGET),
            AstKind::SpreadElement(it) => push_expr($out, &it.argument, Field::Argument, $len),
            AstKind::UpdateExpression(it) => {
                push_simple_target($out, &it.argument, Field::Argument, $len)
            }
            AstKind::UnaryExpression(it) => push_expr($out, &it.argument, Field::Argument, $len),
            AstKind::BinaryExpression(it) => {
                push_expr($out, &it.left, Field::Left, $len);
                push_expr($out, &it.right, Field::Right, $len);
            }
            AstKind::PrivateInExpression(it) => {
                push_native(
                    $out,
                    AstKind::PrivateIdentifier(&it.left),
                    Field::Left,
                    $len,
                );
                push_expr($out, &it.right, Field::Right, $len);
            }
            AstKind::LogicalExpression(it) => {
                push_expr($out, &it.left, Field::Left, $len);
                push_expr($out, &it.right, Field::Right, $len);
            }
            AstKind::ConditionalExpression(it) => {
                push_expr($out, &it.test, Field::Test, $len);
                push_expr($out, &it.consequent, Field::Consequent, $len);
                push_expr($out, &it.alternate, Field::Alternate, $len);
            }
            AstKind::AssignmentExpression(it) => {
                push_target($out, &it.left, Field::Left, $len);
                push_expr($out, &it.right, Field::Right, $len);
            }
            AstKind::SequenceExpression(it) => {
                push_expr_slice($out, &it.expressions, Field::Expressions, $len)
            }
            AstKind::AwaitExpression(it) => push_expr($out, &it.argument, Field::Argument, $len),
            AstKind::YieldExpression(it) => {
                push_opt_expr($out, it.argument.as_ref(), Field::Argument, $len)
            }
            AstKind::ChainExpression(it) => push_chain_expr($out, it, $len),
            AstKind::ImportExpression(it) => {
                push_expr($out, &it.source, Field::Source, $len);
                push_opt_expr($out, it.options.as_ref(), Field::Options, $len);
            }
            AstKind::ArrowFunctionExpression(it) => push_arrow_fn($out, it, $len),
            AstKind::VariableDeclaration(it) => push_var_decl($out, it, $len),
            AstKind::VariableDeclarator(it) => push_var_declarator($out, it, $len),
            AstKind::Function(it) => push_function($out, it, $len),
            AstKind::Class(it) => push_class($out, it, $len),
            AstKind::ClassBody(it) => push_class_body($out, it, $len),
            AstKind::MethodDefinition(it) => {
                push_decorators($out, &it.decorators, $len);
                push_prop_key($out, &it.key, Field::Key, $len);
                push_native($out, AstKind::Function(&it.value), Field::Value, $len);
            }
            AstKind::PropertyDefinition(it) => {
                push_decorators($out, &it.decorators, $len);
                push_prop_key($out, &it.key, Field::Key, $len);
                push_opt_native(
                    $out,
                    it.type_annotation.as_deref().map(AstKind::TSTypeAnnotation),
                    Field::TypeAnnotation,
                    $len,
                );
                push_opt_expr($out, it.value.as_ref(), Field::Value, $len);
            }
            AstKind::AccessorProperty(it) => {
                push_decorators($out, &it.decorators, $len);
                push_prop_key($out, &it.key, Field::Key, $len);
                push_opt_native(
                    $out,
                    it.type_annotation.as_deref().map(AstKind::TSTypeAnnotation),
                    Field::TypeAnnotation,
                    $len,
                );
                push_opt_expr($out, it.value.as_ref(), Field::Value, $len);
            }
            AstKind::ImportDeclaration(it) => push_import_decl($out, it, $len),
            AstKind::ImportSpecifier(it) => {
                push_export_name($out, &it.imported, Field::Imported, $len);
                push_native(
                    $out,
                    AstKind::BindingIdentifier(&it.local),
                    Field::Local,
                    $len,
                );
            }
            AstKind::ImportDefaultSpecifier(it) => push_native(
                $out,
                AstKind::BindingIdentifier(&it.local),
                Field::Local,
                $len,
            ),
            AstKind::ImportNamespaceSpecifier(it) => push_native(
                $out,
                AstKind::BindingIdentifier(&it.local),
                Field::Local,
                $len,
            ),
            AstKind::ImportAttribute(it) => push_import_attr($out, it, $len),
            AstKind::ExportNamedDeclaration(it) => push_export_named($out, it, $len),
            AstKind::ExportDefaultDeclaration(it) => push_export_default($out, it, $len),
            AstKind::ExportAllDeclaration(it) => {
                if let Some(exported) = &it.exported {
                    push_export_name($out, exported, Field::Exported, $len);
                }
                push_native(
                    $out,
                    AstKind::StringLiteral(&it.source),
                    Field::Source,
                    $len,
                );
                push_with_clause($out, it.with_clause.as_deref(), $len);
            }
            AstKind::ExportSpecifier(it) => push_export_spec($out, it, $len),
            AstKind::ArrayAssignmentTarget(it) => push_array_assign_target($out, it, $len),
            AstKind::ObjectAssignmentTarget(it) => push_object_assign_target($out, it, $len),
            AstKind::AssignmentTargetRest(it) => {
                push_target($out, &it.target, Field::Argument, $len)
            }
            AstKind::AssignmentTargetWithDefault(it) => {
                push_target($out, &it.binding, Field::Left, $len);
                push_expr($out, &it.init, Field::Right, $len);
            }
            AstKind::AssignmentTargetPropertyIdentifier(it) => {
                push_assign_ident_prop($out, it, $len)
            }
            AstKind::AssignmentTargetPropertyProperty(it) => push_assign_prop($out, it, $len),
            AstKind::AssignmentPattern(it) => {
                push_native($out, binding_kind(&it.left), Field::Left, $len);
                push_expr($out, &it.right, Field::Right, $len);
            }
            AstKind::ObjectPattern(it) => push_object_pattern($out, it, $len),
            AstKind::BindingProperty(it) => push_binding_prop($out, it, $len),
            AstKind::ArrayPattern(it) => push_array_pattern($out, it, $len),
            AstKind::BindingRestElement(it) => {
                push_native($out, binding_kind(&it.argument), Field::Argument, $len)
            }
            AstKind::JSXElement(it) => push_jsx_element($out, it, $len),
            AstKind::JSXOpeningElement(it) => push_jsx_opening($out, it, $len),
            AstKind::JSXClosingElement(it) => push_jsx_name($out, &it.name, Field::Name, $len),
            AstKind::JSXFragment(it) => push_jsx_fragment($out, it, $len),
            AstKind::JSXNamespacedName(it) => {
                push_jsx_ident(
                    $out,
                    AstKind::JSXIdentifier(&it.namespace),
                    Field::Namespace,
                );
                push_jsx_ident($out, AstKind::JSXIdentifier(&it.name), Field::Name);
            }
            AstKind::JSXMemberExpression(it) => push_jsx_member($out, it, $len),
            AstKind::JSXExpressionContainer(it) => push_jsx_expr_container($out, it, $len),
            AstKind::JSXAttribute(it) => push_jsx_attr($out, it, $len),
            AstKind::JSXSpreadAttribute(it) => push_expr($out, &it.argument, Field::Argument, $len),
            AstKind::JSXSpreadChild(it) => push_expr($out, &it.expression, Field::Expression, $len),
            AstKind::TSThisParameter(_)
            | AstKind::TSIndexSignatureName(_)
            | AstKind::TSEnumDeclaration(_)
            | AstKind::TSEnumBody(_)
            | AstKind::TSEnumMember(_)
            | AstKind::TSTypeAnnotation(_)
            | AstKind::TSLiteralType(_)
            | AstKind::TSConditionalType(_)
            | AstKind::TSUnionType(_)
            | AstKind::TSIntersectionType(_)
            | AstKind::TSTypeOperator(_)
            | AstKind::TSArrayType(_)
            | AstKind::TSIndexedAccessType(_)
            | AstKind::TSTupleType(_)
            | AstKind::TSNamedTupleMember(_)
            | AstKind::TSOptionalType(_)
            | AstKind::TSRestType(_)
            | AstKind::TSTypeReference(_)
            | AstKind::TSQualifiedName(_)
            | AstKind::TSTypeParameterInstantiation(_)
            | AstKind::TSTypeParameter(_)
            | AstKind::TSTypeParameterDeclaration(_)
            | AstKind::TSTypeAliasDeclaration(_)
            | AstKind::TSClassImplements(_)
            | AstKind::TSInterfaceDeclaration(_)
            | AstKind::TSInterfaceBody(_)
            | AstKind::TSPropertySignature(_)
            | AstKind::TSIndexSignature(_)
            | AstKind::TSCallSignatureDeclaration(_)
            | AstKind::TSMethodSignature(_)
            | AstKind::TSConstructSignatureDeclaration(_)
            | AstKind::TSInterfaceHeritage(_)
            | AstKind::TSTypePredicate(_)
            | AstKind::TSModuleDeclaration(_)
            | AstKind::TSGlobalDeclaration(_)
            | AstKind::TSModuleBlock(_)
            | AstKind::TSTypeLiteral(_)
            | AstKind::TSInferType(_)
            | AstKind::TSTypeQuery(_)
            | AstKind::TSImportType(_)
            | AstKind::TSImportTypeQualifiedName(_)
            | AstKind::TSFunctionType(_)
            | AstKind::TSConstructorType(_)
            | AstKind::TSMappedType(_)
            | AstKind::TSTemplateLiteralType(_)
            | AstKind::TSAsExpression(_)
            | AstKind::TSSatisfiesExpression(_)
            | AstKind::TSTypeAssertion(_)
            | AstKind::TSImportEqualsDeclaration(_)
            | AstKind::TSExternalModuleReference(_)
            | AstKind::TSNonNullExpression(_)
            | AstKind::Decorator(_)
            | AstKind::TSExportAssignment(_)
            | AstKind::TSNamespaceExportDeclaration(_)
            | AstKind::TSInstantiationExpression(_) => push_ts_decl_children($kind, $len, $out),
            AstKind::IdentifierName(_)
            | AstKind::IdentifierReference(_)
            | AstKind::BindingIdentifier(_)
            | AstKind::LabelIdentifier(_)
            | AstKind::ThisExpression(_)
            | AstKind::Elision(_)
            | AstKind::TemplateElement(_)
            | AstKind::Super(_)
            | AstKind::ParenthesizedExpression(_)
            | AstKind::Hashbang(_)
            | AstKind::EmptyStatement(_)
            | AstKind::DebuggerStatement(_)
            | AstKind::CatchParameter(_)
            | AstKind::FormalParameters(_)
            | AstKind::FormalParameter(_)
            | AstKind::FormalParameterRest(_)
            | AstKind::PrivateIdentifier(_)
            | AstKind::WithClause(_)
            | AstKind::V8IntrinsicExpression(_)
            | AstKind::BooleanLiteral(_)
            | AstKind::NullLiteral(_)
            | AstKind::NumericLiteral(_)
            | AstKind::StringLiteral(_)
            | AstKind::BigIntLiteral(_)
            | AstKind::RegExpLiteral(_)
            | AstKind::JSXOpeningFragment(_)
            | AstKind::JSXClosingFragment(_)
            | AstKind::JSXEmptyExpression(_)
            | AstKind::JSXIdentifier(_)
            | AstKind::JSXText(_)
            | AstKind::TSParenthesizedType(_)
            | AstKind::TSAnyKeyword(_)
            | AstKind::TSStringKeyword(_)
            | AstKind::TSBooleanKeyword(_)
            | AstKind::TSNumberKeyword(_)
            | AstKind::TSNeverKeyword(_)
            | AstKind::TSIntrinsicKeyword(_)
            | AstKind::TSUnknownKeyword(_)
            | AstKind::TSNullKeyword(_)
            | AstKind::TSUndefinedKeyword(_)
            | AstKind::TSVoidKeyword(_)
            | AstKind::TSSymbolKeyword(_)
            | AstKind::TSThisType(_)
            | AstKind::TSObjectKeyword(_)
            | AstKind::TSBigIntKeyword(_)
            | AstKind::JSDocNullableType(_)
            | AstKind::JSDocNonNullableType(_)
            | AstKind::JSDocUnknownType(_) => {}
        }
    };
}

/// Propagate parent-owned lexical token contexts (`JsxString`, `ImportOptions`) to direct children.
fn propagate_child_contexts(parent: OxcNode<'_>, children: &mut [OxcNode<'_>]) {
    if let OxcKind::Native(AstKind::JSXAttribute(_)) = parent.kind {
        for child in children {
            if let OxcKind::Native(AstKind::StringLiteral(_)) = child.kind {
                child.context = LexicalContext::JsxString;
            }
        }
    } else if let OxcKind::Native(AstKind::TSImportType(_)) = parent.kind {
        for child in children {
            if let OxcKind::Native(AstKind::ObjectExpression(_)) = child.kind {
                child.context = LexicalContext::ImportOptions;
            }
        }
    } else if parent.context == LexicalContext::ImportOptions {
        for child in children {
            if let OxcKind::Native(AstKind::ObjectProperty(_)) = child.kind {
                child.context = LexicalContext::ImportOptions;
            } else if let OxcKind::Native(AstKind::IdentifierName(ident)) = child.kind
                && ident.name == "with"
            {
                child.context = LexicalContext::ImportOptions;
            } else {
                // Other children inside import options keep normal context.
            }
        }
    } else {
        // Other parents do not override child lexical token contexts.
    }
}

/// Push direct `ESTree` children of any `OxcNode` in O(k) source order with zero shadow tree.
pub(in super::super) fn push_children<'ast>(
    node: OxcNode<'ast>,
    len: Offset,
    out: &mut Vec<OxcNode<'ast>>,
) {
    let start_len = out.len();
    match node.kind {
        OxcKind::SyntheticIdentifier(_) => {}
        OxcKind::ParameterProperty(param) => {
            push_decorators(out, &param.decorators, len);
            push_param_inner(out, param, Field::Parameter, &[]);
        }
        OxcKind::ParameterDefault(param) => {
            if param.accessibility.is_none() && !param.readonly && !param.r#override {
                push_decorators(out, &param.decorators, len);
            }
            let ann = param
                .type_annotation
                .as_deref()
                .map_or(BindingAnnotation::Absent, BindingAnnotation::Present);
            let end = param
                .type_annotation
                .as_ref()
                .map(|ty| ty.span.end)
                .or_else(|| param.optional.then_some(param.pattern.span().end + 1))
                .unwrap_or(0);
            push_binding(
                out,
                binding_kind(&param.pattern),
                &[],
                ann,
                end.into(),
                Field::Left,
            );
            push_opt_expr(out, param.initializer.as_deref(), Field::Right, len);
        }
        OxcKind::AssignTargetDefault(prop) => {
            push_native(
                out,
                AstKind::IdentifierReference(&prop.binding),
                Field::Left,
                len,
            );
            push_opt_expr(out, prop.init.as_ref(), Field::Right, len);
        }
        OxcKind::AnnotatedBinding {
            inner,
            decorators,
            annotation,
        } => {
            push_decorators(out, decorators, len);
            push_ast_children!(inner, len, out);
            if let BindingAnnotation::Present(ty) = annotation {
                push_native(
                    out,
                    AstKind::TSTypeAnnotation(ty),
                    Field::TypeAnnotation,
                    len,
                );
            }
        }
        OxcKind::Native(kind) => push_ast_children!(kind, len, out),
    }
    if let Some(added) = out.get_mut(start_len..) {
        propagate_child_contexts(node, added);
    }
}
