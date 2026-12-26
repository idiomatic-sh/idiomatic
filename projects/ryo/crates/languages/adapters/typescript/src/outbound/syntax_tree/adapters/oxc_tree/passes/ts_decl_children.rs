//! Direct O(k) `ESTree` child dispatch for TypeScript AST productions.

use super::super::types::ChildCollector;
use super::{child_emit, child_stmt, ts_type_children};
use crate::domain::fields::types::Field;
use oxc_ast::AstKind;
use ryo_language::{Flag, Offset};

/// Push children of TypeScript type-level productions.
#[inline]
fn try_push_ts_types<'ast>(
    kind: AstKind<'ast>,
    len: Offset,
    out: &mut ChildCollector<'_, 'ast>,
) -> Flag {
    if let AstKind::TSTypeAnnotation(it) = kind {
        ts_type_children::push_ts_type(out, &it.type_annotation, Field::TypeAnnotation, len);
        return Flag::Raised;
    }
    if let AstKind::TSLiteralType(it) = kind {
        ts_type_children::push_ts_literal(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::TSConditionalType(it) = kind {
        ts_type_children::push_ts_type(out, &it.check_type, Field::CheckType, len);
        ts_type_children::push_ts_type(out, &it.extends_type, Field::ExtendsType, len);
        ts_type_children::push_ts_type(out, &it.true_type, Field::TrueType, len);
        ts_type_children::push_ts_type(out, &it.false_type, Field::FalseType, len);
        return Flag::Raised;
    }
    if let AstKind::TSUnionType(it) = kind {
        ts_type_children::push_ts_types(out, &it.types, Field::Types, len);
        return Flag::Raised;
    }
    if let AstKind::TSIntersectionType(it) = kind {
        ts_type_children::push_ts_types(out, &it.types, Field::Types, len);
        return Flag::Raised;
    }
    if let AstKind::TSTypeOperator(it) = kind {
        ts_type_children::push_ts_type(out, &it.type_annotation, Field::TypeAnnotation, len);
        return Flag::Raised;
    }
    if let AstKind::TSArrayType(it) = kind {
        ts_type_children::push_ts_type(out, &it.element_type, Field::ElementType, len);
        return Flag::Raised;
    }
    if let AstKind::TSIndexedAccessType(it) = kind {
        ts_type_children::push_ts_type(out, &it.object_type, Field::ObjectType, len);
        ts_type_children::push_ts_type(out, &it.index_type, Field::IndexType, len);
        return Flag::Raised;
    }
    if let AstKind::TSTupleType(it) = kind {
        ts_type_children::push_ts_tuple(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::TSNamedTupleMember(it) = kind {
        child_emit::push_native(out, AstKind::IdentifierName(&it.label), Field::Label, len);
        ts_type_children::push_tuple_el(out, &it.element_type, Field::ElementType, len);
        return Flag::Raised;
    }
    if let AstKind::TSOptionalType(it) = kind {
        ts_type_children::push_ts_type(out, &it.type_annotation, Field::TypeAnnotation, len);
        return Flag::Raised;
    }
    if let AstKind::TSRestType(it) = kind {
        ts_type_children::push_ts_type(out, &it.type_annotation, Field::TypeAnnotation, len);
        return Flag::Raised;
    }
    if let AstKind::TSTypeReference(it) = kind {
        ts_type_children::push_ts_name(out, &it.type_name, Field::TypeName, len);
        if let Some(args) = it.type_arguments.as_deref() {
            child_emit::push_native(out, AstKind::TSTypeParameterInstantiation(args), Field::TypeArguments, len);
        }
        return Flag::Raised;
    }
    if let AstKind::TSQualifiedName(it) = kind {
        ts_type_children::push_ts_name(out, &it.left, Field::Left, len);
        child_emit::push_native(out, AstKind::IdentifierName(&it.right), Field::Right, len);
        return Flag::Raised;
    }
    if let AstKind::TSTypeParameterInstantiation(it) = kind {
        ts_type_children::push_ts_types(out, &it.params, Field::Params, len);
        return Flag::Raised;
    }
    if let AstKind::TSTypeParameter(it) = kind {
        child_emit::push_native(out, AstKind::BindingIdentifier(&it.name), Field::Name, len);
        if let Some(constraint) = it.constraint.as_ref() {
            ts_type_children::push_ts_type(out, constraint, Field::Constraint, len);
        }
        if let Some(default) = it.default.as_ref() {
            ts_type_children::push_ts_type(out, default, Field::Default, len);
        }
        return Flag::Raised;
    }
    if let AstKind::TSTypeParameterDeclaration(it) = kind {
        ts_type_children::push_ts_type_params(out, it, len);
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Push children of TypeScript signature and callable type productions.
#[inline]
fn try_push_ts_signatures<'ast>(
    kind: AstKind<'ast>,
    len: Offset,
    out: &mut ChildCollector<'_, 'ast>,
) -> Flag {
    if let AstKind::TSThisParameter(it) = kind {
        if let Some(ty) = it.type_annotation.as_deref() {
            child_emit::push_native(out, AstKind::TSTypeAnnotation(ty), Field::TypeAnnotation, len);
        }
        return Flag::Raised;
    }
    if let AstKind::TSIndexSignatureName(it) = kind {
        child_emit::push_native(out, AstKind::TSTypeAnnotation(&it.type_annotation), Field::TypeAnnotation, len);
        return Flag::Raised;
    }
    if let AstKind::TSPropertySignature(it) = kind {
        child_emit::push_prop_key(out, &it.key, Field::Key, len);
        if let Some(ty) = it.type_annotation.as_deref() {
            child_emit::push_native(out, AstKind::TSTypeAnnotation(ty), Field::TypeAnnotation, len);
        }
        return Flag::Raised;
    }
    if let AstKind::TSIndexSignature(it) = kind {
        ts_type_children::push_ts_index_sig(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::TSCallSignatureDeclaration(it) = kind {
        if let Some(params) = it.type_parameters.as_deref() {
            child_emit::push_native(out, AstKind::TSTypeParameterDeclaration(params), Field::TypeParameters, len);
        }
        if let Some(this_param) = it.this_param.as_deref() {
            child_emit::push_native(out, AstKind::TSThisParameter(this_param), Field::Params, len);
        }
        child_stmt::push_params(out, &it.params, Field::Params);
        if let Some(ret) = it.return_type.as_deref() {
            child_emit::push_native(out, AstKind::TSTypeAnnotation(ret), Field::ReturnType, len);
        }
        return Flag::Raised;
    }
    if let AstKind::TSMethodSignature(it) = kind {
        child_emit::push_prop_key(out, &it.key, Field::Key, len);
        if let Some(params) = it.type_parameters.as_deref() {
            child_emit::push_native(out, AstKind::TSTypeParameterDeclaration(params), Field::TypeParameters, len);
        }
        if let Some(this_param) = it.this_param.as_deref() {
            child_emit::push_native(out, AstKind::TSThisParameter(this_param), Field::Params, len);
        }
        child_stmt::push_params(out, &it.params, Field::Params);
        if let Some(ret) = it.return_type.as_deref() {
            child_emit::push_native(out, AstKind::TSTypeAnnotation(ret), Field::ReturnType, len);
        }
        return Flag::Raised;
    }
    if let AstKind::TSConstructSignatureDeclaration(it) = kind {
        if let Some(params) = it.type_parameters.as_deref() {
            child_emit::push_native(out, AstKind::TSTypeParameterDeclaration(params), Field::TypeParameters, len);
        }
        child_stmt::push_params(out, &it.params, Field::Params);
        if let Some(ret) = it.return_type.as_deref() {
            child_emit::push_native(out, AstKind::TSTypeAnnotation(ret), Field::ReturnType, len);
        }
        return Flag::Raised;
    }
    if let AstKind::TSFunctionType(it) = kind {
        if let Some(params) = it.type_parameters.as_deref() {
            child_emit::push_native(out, AstKind::TSTypeParameterDeclaration(params), Field::TypeParameters, len);
        }
        if let Some(this_param) = it.this_param.as_deref() {
            child_emit::push_native(out, AstKind::TSThisParameter(this_param), Field::Params, len);
        }
        child_stmt::push_params(out, &it.params, Field::Params);
        child_emit::push_native(out, AstKind::TSTypeAnnotation(&it.return_type), Field::ReturnType, len);
        return Flag::Raised;
    }
    if let AstKind::TSConstructorType(it) = kind {
        if let Some(params) = it.type_parameters.as_deref() {
            child_emit::push_native(out, AstKind::TSTypeParameterDeclaration(params), Field::TypeParameters, len);
        }
        child_stmt::push_params(out, &it.params, Field::Params);
        child_emit::push_native(out, AstKind::TSTypeAnnotation(&it.return_type), Field::ReturnType, len);
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Push children of TypeScript declarations, interfaces, enums, and modules.
#[inline]
fn try_push_ts_decls<'ast>(
    kind: AstKind<'ast>,
    len: Offset,
    out: &mut ChildCollector<'_, 'ast>,
) -> Flag {
    if let AstKind::TSEnumDeclaration(it) = kind {
        child_emit::push_native(out, AstKind::BindingIdentifier(&it.id), Field::Id, len);
        child_emit::push_native(out, AstKind::TSEnumBody(&it.body), Field::Body, len);
        return Flag::Raised;
    }
    if let AstKind::TSEnumBody(it) = kind {
        ts_type_children::push_ts_enum_body(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::TSEnumMember(it) = kind {
        ts_type_children::push_ts_enum_member(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::TSTypeAliasDeclaration(it) = kind {
        child_emit::push_native(out, AstKind::BindingIdentifier(&it.id), Field::Id, len);
        if let Some(params) = it.type_parameters.as_deref() {
            child_emit::push_native(out, AstKind::TSTypeParameterDeclaration(params), Field::TypeParameters, len);
        }
        ts_type_children::push_ts_type(out, &it.type_annotation, Field::TypeAnnotation, len);
        return Flag::Raised;
    }
    if let AstKind::TSClassImplements(it) = kind {
        ts_type_children::push_ts_name(out, &it.expression, Field::Expression, len);
        if let Some(args) = it.type_arguments.as_deref() {
            child_emit::push_native(out, AstKind::TSTypeParameterInstantiation(args), Field::TypeArguments, len);
        }
        return Flag::Raised;
    }
    if let AstKind::TSInterfaceDeclaration(it) = kind {
        ts_type_children::push_ts_interface(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::TSInterfaceBody(it) = kind {
        ts_type_children::push_ts_sigs(out, &it.body, Field::Body, len);
        return Flag::Raised;
    }
    if let AstKind::TSInterfaceHeritage(it) = kind {
        child_emit::push_expr(out, &it.expression, Field::Expression, len);
        if let Some(args) = it.type_arguments.as_deref() {
            child_emit::push_native(out, AstKind::TSTypeParameterInstantiation(args), Field::TypeArguments, len);
        }
        return Flag::Raised;
    }
    if let AstKind::TSTypePredicate(it) = kind {
        ts_type_children::push_ts_predicate(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::TSModuleDeclaration(it) = kind {
        ts_type_children::push_ts_module(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::TSGlobalDeclaration(it) = kind {
        child_emit::push_synth(out, it.global_span, Field::Id);
        child_emit::push_native(out, AstKind::TSModuleBlock(&it.body), Field::Body, len);
        return Flag::Raised;
    }
    if let AstKind::TSModuleBlock(it) = kind {
        child_stmt::push_body_stmts(out, &it.directives, &it.body, len);
        return Flag::Raised;
    }
    if let AstKind::TSTypeLiteral(it) = kind {
        ts_type_children::push_ts_sigs(out, &it.members, Field::Members, len);
        return Flag::Raised;
    }
    if let AstKind::TSInferType(it) = kind {
        child_emit::push_native(out, AstKind::TSTypeParameter(&it.type_parameter), Field::TypeParameter, len);
        return Flag::Raised;
    }
    if let AstKind::TSTypeQuery(it) = kind {
        ts_type_children::push_ts_type_query(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::TSImportType(it) = kind {
        ts_type_children::push_ts_import_type(out, it, len);
        return Flag::Raised;
    }
    if let AstKind::TSImportTypeQualifiedName(it) = kind {
        ts_type_children::push_import_qual(out, &it.left, Field::Left, len);
        child_emit::push_native(out, AstKind::IdentifierName(&it.right), Field::Right, len);
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Push children of TypeScript expressions, mapped/template types, and namespace exports.
#[inline]
fn try_push_ts_exprs<'ast>(
    kind: AstKind<'ast>,
    len: Offset,
    out: &mut ChildCollector<'_, 'ast>,
) {
    if let AstKind::TSMappedType(it) = kind {
        child_emit::push_native(out, AstKind::BindingIdentifier(&it.key), Field::Key, len);
        ts_type_children::push_ts_type(out, &it.constraint, Field::Constraint, len);
        if let Some(name_type) = it.name_type.as_ref() {
            ts_type_children::push_ts_type(out, name_type, Field::NameType, len);
        }
        if let Some(ty) = it.type_annotation.as_ref() {
            ts_type_children::push_ts_type(out, ty, Field::TypeAnnotation, len);
        }
        return;
    }
    if let AstKind::TSTemplateLiteralType(it) = kind {
        ts_type_children::push_ts_template_type(out, it, len);
        return;
    }
    if let AstKind::TSAsExpression(it) = kind {
        child_emit::push_expr(out, &it.expression, Field::Expression, len);
        ts_type_children::push_ts_type(out, &it.type_annotation, Field::TypeAnnotation, len);
        return;
    }
    if let AstKind::TSSatisfiesExpression(it) = kind {
        child_emit::push_expr(out, &it.expression, Field::Expression, len);
        ts_type_children::push_ts_type(out, &it.type_annotation, Field::TypeAnnotation, len);
        return;
    }
    if let AstKind::TSTypeAssertion(it) = kind {
        ts_type_children::push_ts_type(out, &it.type_annotation, Field::TypeAnnotation, len);
        child_emit::push_expr(out, &it.expression, Field::Expression, len);
        return;
    }
    if let AstKind::TSImportEqualsDeclaration(it) = kind {
        ts_type_children::push_ts_import_equals(out, it, len);
        return;
    }
    if let AstKind::TSExternalModuleReference(it) = kind {
        child_emit::push_native(out, AstKind::StringLiteral(&it.expression), Field::Expression, len);
        return;
    }
    if let AstKind::TSNonNullExpression(it) = kind {
        child_emit::push_expr(out, &it.expression, Field::Expression, len);
        return;
    }
    if let AstKind::Decorator(it) = kind {
        child_emit::push_expr(out, &it.expression, Field::Expression, len);
        return;
    }
    if let AstKind::TSExportAssignment(it) = kind {
        child_emit::push_expr(out, &it.expression, Field::Expression, len);
        return;
    }
    if let AstKind::TSNamespaceExportDeclaration(it) = kind {
        child_emit::push_native(out, AstKind::IdentifierName(&it.id), Field::Id, len);
        return;
    }
    if let AstKind::TSInstantiationExpression(it) = kind {
        child_emit::push_expr(out, &it.expression, Field::Expression, len);
        child_emit::push_native(out, AstKind::TSTypeParameterInstantiation(&it.type_arguments), Field::TypeArguments, len);
    }
}

/// Push children of any TypeScript AST node.
pub(super) fn push_ts_decl_children<'ast>(
    kind: AstKind<'ast>,
    len: Offset,
    out: &mut ChildCollector<'_, 'ast>,
) {
    if try_push_ts_types(kind, len, out) == Flag::Raised {
        return;
    }
    if try_push_ts_signatures(kind, len, out) == Flag::Raised {
        return;
    }
    if try_push_ts_decls(kind, len, out) == Flag::Raised {
        return;
    }
    try_push_ts_exprs(kind, len, out);
}
