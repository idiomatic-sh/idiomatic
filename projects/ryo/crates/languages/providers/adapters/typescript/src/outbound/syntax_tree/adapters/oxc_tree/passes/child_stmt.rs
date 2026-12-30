//! Statement, declaration, binding, parameter, and assignment-target child emitters.

use super::super::schemas;
use super::super::types::{
    ChildCollector, DecoratorPlacement, DeferredFacts, LexicalContext, ListIndex, ListLen,
    NativeLookup, NodeForm, OptionalKind, OxcKind, OxcNode, PrevSibling, TagBits,
};
use super::child_emit;
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use oxc_ast::ast::{
    AssignmentTarget, AssignmentTargetMaybeDefault, AssignmentTargetPattern, BindingPattern,
    Declaration, Decorator, Directive, FormalParameter, FormalParameters, MemberExpression,
    ModuleDeclaration, ModuleExportName, SimpleAssignmentTarget, Statement, WithClause,
};
use oxc_ast::{
    AstKind, match_assignment_target_pattern, match_declaration, match_member_expression,
    match_module_declaration, match_simple_assignment_target,
};
use oxc_span::{GetSpan as _, Span};
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{FieldCode, Flag, Offset};

/// Extract the underlying native `AstKind` for fact evaluation.
pub(in super::super) fn native_kind(kind: OxcKind<'_>) -> NativeLookup<'_> {
    match kind {
        OxcKind::Native(native) => NativeLookup::Native(native),
        OxcKind::AnnotatedParam(param) | OxcKind::AnnotatedParamBare(param) => {
            NativeLookup::Native(binding_kind(&param.pattern))
        }
        OxcKind::AnnotatedRest(rest) => {
            NativeLookup::Native(AstKind::BindingRestElement(&rest.rest))
        }
        OxcKind::AnnotatedCatch(param) => NativeLookup::Native(binding_kind(&param.pattern)),
        OxcKind::AnnotatedVarDecl(decl) => NativeLookup::Native(binding_kind(&decl.id)),
        OxcKind::ParameterProperty(_)
        | OxcKind::ParameterDefault(_)
        | OxcKind::AssignTargetDefault(_)
        | OxcKind::SyntheticIdentifier(_) => NativeLookup::Synthetic,
    }
}

/// Push a `MemberExpression` child.
pub(super) fn push_member<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    member: &'ast MemberExpression<'ast>,
    field: Field,
    len: Offset,
) {
    let kind = match member {
        MemberExpression::ComputedMemberExpression(comp) => AstKind::ComputedMemberExpression(comp),
        MemberExpression::StaticMemberExpression(stat) => AstKind::StaticMemberExpression(stat),
        MemberExpression::PrivateFieldExpression(priv_f) => AstKind::PrivateFieldExpression(priv_f),
    };
    child_emit::push_native(out, kind, field, len);
}

/// Push a `SimpleAssignmentTarget` child.
pub(super) fn push_simple_target<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    target: &'ast SimpleAssignmentTarget<'ast>,
    field: Field,
    len: Offset,
) {
    match target {
        SimpleAssignmentTarget::AssignmentTargetIdentifier(ident) => {
            child_emit::push_native(out, AstKind::IdentifierReference(ident), field, len);
        }
        SimpleAssignmentTarget::TSAsExpression(expr) => {
            child_emit::push_native(out, AstKind::TSAsExpression(expr), field, len);
        }
        SimpleAssignmentTarget::TSSatisfiesExpression(expr) => {
            child_emit::push_native(out, AstKind::TSSatisfiesExpression(expr), field, len);
        }
        SimpleAssignmentTarget::TSNonNullExpression(expr) => {
            child_emit::push_native(out, AstKind::TSNonNullExpression(expr), field, len);
        }
        SimpleAssignmentTarget::TSTypeAssertion(expr) => {
            child_emit::push_native(out, AstKind::TSTypeAssertion(expr), field, len);
        }
        match_member_expression!(SimpleAssignmentTarget) => {
            push_member(out, target.to_member_expression(), field, len);
        }
    }
}

/// Push an `AssignmentTarget` child.
pub(super) fn push_target<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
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
                    child_emit::push_native(out, AstKind::ArrayAssignmentTarget(arr), field, len);
                }
                AssignmentTargetPattern::ObjectAssignmentTarget(obj) => {
                    child_emit::push_native(out, AstKind::ObjectAssignmentTarget(obj), field, len);
                }
            }
        }
    }
}

/// Push an `AssignmentTargetMaybeDefault` child.
pub(super) fn push_target_default<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    target: &'ast AssignmentTargetMaybeDefault<'ast>,
    field: Field,
    len: Offset,
) {
    if let AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(with_def) = target {
        child_emit::push_native(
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
pub(super) fn binding_kind<'ast>(pattern: &'ast BindingPattern<'ast>) -> AstKind<'ast> {
    match pattern {
        BindingPattern::BindingIdentifier(ident) => AstKind::BindingIdentifier(ident),
        BindingPattern::ObjectPattern(obj) => AstKind::ObjectPattern(obj),
        BindingPattern::ArrayPattern(arr) => AstKind::ArrayPattern(arr),
        BindingPattern::AssignmentPattern(assign) => AstKind::AssignmentPattern(assign),
    }
}

/// Push an `ESTree` binding node carrying optional decorators and type annotation.
pub(super) fn push_binding<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    inner: AstKind<'ast>,
    annotated: OptionalKind<'ast>,
    end_override: Offset,
    field: Field,
) {
    let NodeForm::Emit(node) = schemas::map_node_kind(inner) else {
        return;
    };
    let mut span = inner.span();
    let override_end = u32::from(end_override);
    if override_end > span.end {
        span.end = override_end;
    }
    let (kind, leaf) = match annotated {
        OptionalKind::Present(wrapped) => (wrapped, Flag::Lowered),
        OptionalKind::Absent => (OxcKind::Native(inner), child_emit::is_native_leaf(inner)),
    };
    child_emit::push_item(
        out,
        OxcNode {
            kind,
            node,
            field: FieldCode::from(field),
            span: schemas::byte_span(span),
            tag_raw: TagBits(u16::MAX),
            context: LexicalContext::Normal,
            leaf,
            sib_edges: SiblingEdges::Both,
            facts_state: DeferredFacts::Materialized,
        },
    );
}

/// Push the inner binding or `AssignmentPattern` of a `FormalParameter`.
pub(super) fn push_param_inner<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    param: &'ast FormalParameter<'ast>,
    field: Field,
    decorators: DecoratorPlacement,
) {
    if let Some(init) = &param.initializer {
        let span = Span::new(param.pattern.span().start, init.span().end);
        child_emit::push_item(
            out,
            OxcNode {
                kind: OxcKind::ParameterDefault(param),
                node: Node::AssignmentPattern,
                field: FieldCode::from(field),
                span: schemas::byte_span(span),
                tag_raw: TagBits(u16::MAX),
                context: LexicalContext::Normal,
                leaf: Flag::Lowered,
                sib_edges: SiblingEdges::Both,
                facts_state: DeferredFacts::Materialized,
            },
        );
        return;
    }
    let has_dec = decorators == DecoratorPlacement::Inline && !param.decorators.is_empty();
    let annotated = if has_dec {
        OptionalKind::Present(OxcKind::AnnotatedParam(param))
    } else if param.type_annotation.is_some() {
        OptionalKind::Present(OxcKind::AnnotatedParamBare(param))
    } else {
        OptionalKind::Absent
    };
    let end = param
        .type_annotation
        .as_ref()
        .map(|ty| ty.span.end)
        .or_else(|| param.optional.then_some(param.span.end))
        .unwrap_or(0);
    push_binding(
        out,
        binding_kind(&param.pattern),
        annotated,
        end.into(),
        field,
    );
}

/// TypeScript parameter properties introduce an additional wrapper node.
pub(super) fn parameter_property(param: &FormalParameter<'_>) -> Flag {
    if param.accessibility.is_some() || param.readonly || param.r#override {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Push formal parameters and rest parameter in `ESTree` shape.
pub(super) fn push_params<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    params: &'ast FormalParameters<'ast>,
    field: Field,
) {
    if child_emit::wants(out, field) == Flag::Lowered {
        return;
    }
    for param in &params.items {
        if parameter_property(param) == Flag::Raised {
            child_emit::push_item(
                out,
                OxcNode {
                    kind: OxcKind::ParameterProperty(param),
                    node: Node::TSParameterProperty,
                    field: FieldCode::from(field),
                    span: schemas::byte_span(param.span),
                    tag_raw: TagBits(u16::MAX),
                    context: LexicalContext::Normal,
                    leaf: Flag::Lowered,
                    sib_edges: SiblingEdges::Both,
                    facts_state: DeferredFacts::Materialized,
                },
            );
        } else {
            push_param_inner(out, param, field, DecoratorPlacement::Inline);
        }
    }
    if let Some(rest) = &params.rest {
        let annotated = if !rest.decorators.is_empty() || rest.type_annotation.is_some() {
            OptionalKind::Present(OxcKind::AnnotatedRest(rest))
        } else {
            OptionalKind::Absent
        };
        let end = rest.type_annotation.as_ref().map_or(0, |ty| ty.span.end);
        push_binding(
            out,
            AstKind::BindingRestElement(&rest.rest),
            annotated,
            end.into(),
            field,
        );
    }
}

/// Push a `Declaration` child.
pub(super) fn push_decl<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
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
    child_emit::push_native(out, kind, field, len);
}

/// Push a `ModuleDeclaration` child.
pub(super) fn push_mod_decl<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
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
    child_emit::push_native(out, kind, field, len);
}

/// Push a `Statement` child.
pub(super) fn push_stmt<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    stmt: &'ast Statement<'ast>,
    field: Field,
    len: Offset,
) {
    match stmt {
        Statement::BlockStatement(item) => {
            child_emit::push_native(out, AstKind::BlockStatement(item), field, len);
        }
        Statement::BreakStatement(item) => {
            child_emit::push_native(out, AstKind::BreakStatement(item), field, len);
        }
        Statement::ContinueStatement(item) => {
            child_emit::push_native(out, AstKind::ContinueStatement(item), field, len);
        }
        Statement::DebuggerStatement(item) => {
            child_emit::push_native(out, AstKind::DebuggerStatement(item), field, len);
        }
        Statement::DoWhileStatement(item) => {
            child_emit::push_native(out, AstKind::DoWhileStatement(item), field, len);
        }
        Statement::EmptyStatement(item) => {
            child_emit::push_native(out, AstKind::EmptyStatement(item), field, len);
        }
        Statement::ExpressionStatement(item) => {
            child_emit::push_native(out, AstKind::ExpressionStatement(item), field, len);
        }
        Statement::ForInStatement(item) => {
            child_emit::push_native(out, AstKind::ForInStatement(item), field, len);
        }
        Statement::ForOfStatement(item) => {
            child_emit::push_native(out, AstKind::ForOfStatement(item), field, len);
        }
        Statement::ForStatement(item) => {
            child_emit::push_native(out, AstKind::ForStatement(item), field, len);
        }
        Statement::IfStatement(item) => {
            child_emit::push_native(out, AstKind::IfStatement(item), field, len);
        }
        Statement::LabeledStatement(item) => {
            child_emit::push_native(out, AstKind::LabeledStatement(item), field, len);
        }
        Statement::ReturnStatement(item) => {
            child_emit::push_native(out, AstKind::ReturnStatement(item), field, len);
        }
        Statement::SwitchStatement(item) => {
            child_emit::push_native(out, AstKind::SwitchStatement(item), field, len);
        }
        Statement::ThrowStatement(item) => {
            child_emit::push_native(out, AstKind::ThrowStatement(item), field, len);
        }
        Statement::TryStatement(item) => {
            child_emit::push_native(out, AstKind::TryStatement(item), field, len);
        }
        Statement::WhileStatement(item) => {
            child_emit::push_native(out, AstKind::WhileStatement(item), field, len);
        }
        Statement::WithStatement(item) => {
            child_emit::push_native(out, AstKind::WithStatement(item), field, len);
        }
        match_declaration!(Statement) => push_decl(out, stmt.to_declaration(), field, len),
        match_module_declaration!(Statement) => {
            push_mod_decl(out, stmt.to_module_declaration(), field, len);
        }
    }
}

/// Push a slice of directives and statements in `Field::Body`.
pub(super) fn push_body_stmts<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    directives: &'ast [Directive<'ast>],
    stmts: &'ast [Statement<'ast>],
    len: Offset,
) {
    if child_emit::wants(out, Field::Body) == Flag::Lowered {
        return;
    }
    let total = ListLen(directives.len() + stmts.len());
    for (i, dir) in directives.iter().enumerate() {
        out.sib_edges = child_emit::list_sib_edges(ListIndex(i), total, PrevSibling::None);
        child_emit::push_native(out, AstKind::Directive(dir), Field::Body, len);
    }
    let base = directives.len();
    for (i, stmt) in stmts.iter().enumerate() {
        out.sib_edges = child_emit::list_sib_edges(ListIndex(base + i), total, PrevSibling::None);
        push_stmt(out, stmt, Field::Body, len);
    }
    out.sib_edges = SiblingEdges::Both;
}

/// Push decorators in `Field::Decorators`.
pub(super) fn push_decorators<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    decorators: &'ast [Decorator<'ast>],
    len: Offset,
) {
    if child_emit::wants(out, Field::Decorators) == Flag::Lowered {
        return;
    }
    for dec in decorators {
        child_emit::push_native(out, AstKind::Decorator(dec), Field::Decorators, len);
    }
}

/// Push `WithClause` attributes in `Field::Attributes`.
pub(super) fn push_with_clause<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    clause: &'ast WithClause<'ast>,
    len: Offset,
) {
    for attr in &clause.with_entries {
        child_emit::push_native(out, AstKind::ImportAttribute(attr), Field::Attributes, len);
    }
}

/// Push a `ModuleExportName` child.
pub(super) fn push_export_name<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    name: &'ast ModuleExportName<'ast>,
    field: Field,
    len: Offset,
) {
    let kind = match name {
        ModuleExportName::IdentifierName(item) => AstKind::IdentifierName(item),
        ModuleExportName::IdentifierReference(item) => AstKind::IdentifierReference(item),
        ModuleExportName::StringLiteral(item) => AstKind::StringLiteral(item),
    };
    child_emit::push_native(out, kind, field, len);
}
