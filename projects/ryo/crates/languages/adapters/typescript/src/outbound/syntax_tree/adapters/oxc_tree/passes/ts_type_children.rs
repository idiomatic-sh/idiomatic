//! TypeScript type, signature, and declaration child-emission helpers.

use super::super::types::ChildCollector;
use super::child_emit::{self, NodeSink};
use crate::domain::fields::types::Field;
use oxc_ast::ast::{
    TSEnumBody, TSEnumMember, TSEnumMemberName, TSImportEqualsDeclaration, TSImportType,
    TSImportTypeQualifier, TSIndexSignature, TSInterfaceDeclaration, TSLiteral, TSLiteralType,
    TSModuleDeclaration, TSModuleDeclarationBody, TSModuleDeclarationName, TSModuleReference,
    TSSignature, TSTemplateLiteralType, TSTupleElement, TSTupleType, TSType, TSTypeName,
    TSTypeParameterDeclaration, TSTypePredicate, TSTypePredicateName, TSTypeQuery,
    TSTypeQueryExprName,
};
use oxc_ast::{AstKind, match_ts_type};
use ryo_language::Offset;

/// Push a `TSType` child (unwrapping transparent parenthesized / `JSDoc` wrappers).
pub(super) fn push_ts_type<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    mut ty: &'ast TSType<'ast>,
    field: Field,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    loop {
        match ty {
            TSType::TSParenthesizedType(inner) => ty = &inner.type_annotation,
            TSType::JSDocNullableType(inner) => ty = &inner.type_annotation,
            TSType::JSDocNonNullableType(inner) => ty = &inner.type_annotation,
            TSType::JSDocUnknownType(_) => return,
            TSType::TSAnyKeyword(_)
            | TSType::TSBigIntKeyword(_)
            | TSType::TSBooleanKeyword(_)
            | TSType::TSIntrinsicKeyword(_)
            | TSType::TSNeverKeyword(_)
            | TSType::TSNullKeyword(_)
            | TSType::TSNumberKeyword(_)
            | TSType::TSObjectKeyword(_)
            | TSType::TSStringKeyword(_)
            | TSType::TSSymbolKeyword(_)
            | TSType::TSUndefinedKeyword(_)
            | TSType::TSUnknownKeyword(_)
            | TSType::TSVoidKeyword(_)
            | TSType::TSArrayType(_)
            | TSType::TSConditionalType(_)
            | TSType::TSConstructorType(_)
            | TSType::TSFunctionType(_)
            | TSType::TSImportType(_)
            | TSType::TSIndexedAccessType(_)
            | TSType::TSInferType(_)
            | TSType::TSIntersectionType(_)
            | TSType::TSLiteralType(_)
            | TSType::TSMappedType(_)
            | TSType::TSNamedTupleMember(_)
            | TSType::TSTemplateLiteralType(_)
            | TSType::TSThisType(_)
            | TSType::TSTupleType(_)
            | TSType::TSTypeLiteral(_)
            | TSType::TSTypeOperatorType(_)
            | TSType::TSTypePredicate(_)
            | TSType::TSTypeQuery(_)
            | TSType::TSTypeReference(_)
            | TSType::TSUnionType(_) => {
                child_emit::push_native(out, ts_type_kind(ty), field, len);
                return;
            }
        }
    }
}

/// Map a non-transparent `TSType` to its `AstKind`.
fn ts_type_kind<'ast>(ty: &'ast TSType<'ast>) -> AstKind<'ast> {
    match ty {
        TSType::TSAnyKeyword(item) => AstKind::TSAnyKeyword(item),
        TSType::TSBigIntKeyword(item) => AstKind::TSBigIntKeyword(item),
        TSType::TSBooleanKeyword(item) => AstKind::TSBooleanKeyword(item),
        TSType::TSIntrinsicKeyword(item) => AstKind::TSIntrinsicKeyword(item),
        TSType::TSNeverKeyword(item) => AstKind::TSNeverKeyword(item),
        TSType::TSNullKeyword(item) => AstKind::TSNullKeyword(item),
        TSType::TSNumberKeyword(item) => AstKind::TSNumberKeyword(item),
        TSType::TSObjectKeyword(item) => AstKind::TSObjectKeyword(item),
        TSType::TSStringKeyword(item) => AstKind::TSStringKeyword(item),
        TSType::TSSymbolKeyword(item) => AstKind::TSSymbolKeyword(item),
        TSType::TSUndefinedKeyword(item) => AstKind::TSUndefinedKeyword(item),
        TSType::TSUnknownKeyword(item) => AstKind::TSUnknownKeyword(item),
        TSType::TSVoidKeyword(item) => AstKind::TSVoidKeyword(item),
        TSType::TSArrayType(item) => AstKind::TSArrayType(item),
        TSType::TSConditionalType(item) => AstKind::TSConditionalType(item),
        TSType::TSConstructorType(item) => AstKind::TSConstructorType(item),
        TSType::TSFunctionType(item) => AstKind::TSFunctionType(item),
        TSType::TSImportType(item) => AstKind::TSImportType(item),
        TSType::TSIndexedAccessType(item) => AstKind::TSIndexedAccessType(item),
        TSType::TSInferType(item) => AstKind::TSInferType(item),
        TSType::TSIntersectionType(item) => AstKind::TSIntersectionType(item),
        TSType::TSLiteralType(item) => AstKind::TSLiteralType(item),
        TSType::TSMappedType(item) => AstKind::TSMappedType(item),
        TSType::TSNamedTupleMember(item) => AstKind::TSNamedTupleMember(item),
        TSType::TSTemplateLiteralType(item) => AstKind::TSTemplateLiteralType(item),
        TSType::TSThisType(item) => AstKind::TSThisType(item),
        TSType::TSTupleType(item) => AstKind::TSTupleType(item),
        TSType::TSTypeLiteral(item) => AstKind::TSTypeLiteral(item),
        TSType::TSTypeOperatorType(item) => AstKind::TSTypeOperator(item),
        TSType::TSTypePredicate(item) => AstKind::TSTypePredicate(item),
        TSType::TSTypeQuery(item) => AstKind::TSTypeQuery(item),
        TSType::TSTypeReference(item) => AstKind::TSTypeReference(item),
        TSType::TSUnionType(item) => AstKind::TSUnionType(item),
        TSType::TSParenthesizedType(item) => AstKind::TSParenthesizedType(item),
        TSType::JSDocNullableType(item) => AstKind::JSDocNullableType(item),
        TSType::JSDocNonNullableType(item) => AstKind::JSDocNonNullableType(item),
        TSType::JSDocUnknownType(item) => AstKind::JSDocUnknownType(item),
    }
}

/// Push a `TSTypeName` child.
pub(super) fn push_ts_name<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    name: &'ast TSTypeName<'ast>,
    field: Field,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    let kind = match name {
        TSTypeName::IdentifierReference(item) => AstKind::IdentifierReference(item),
        TSTypeName::QualifiedName(item) => AstKind::TSQualifiedName(item),
        TSTypeName::ThisExpression(item) => AstKind::ThisExpression(item),
    };
    child_emit::push_native(out, kind, field, len);
}

/// Push a `TSSignature` child.
fn push_ts_sig<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    sig: &'ast TSSignature<'ast>,
    field: Field,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    let kind = match sig {
        TSSignature::TSIndexSignature(item) => AstKind::TSIndexSignature(item),
        TSSignature::TSPropertySignature(item) => AstKind::TSPropertySignature(item),
        TSSignature::TSCallSignatureDeclaration(item) => AstKind::TSCallSignatureDeclaration(item),
        TSSignature::TSConstructSignatureDeclaration(item) => {
            AstKind::TSConstructSignatureDeclaration(item)
        }
        TSSignature::TSMethodSignature(item) => AstKind::TSMethodSignature(item),
    };
    child_emit::push_native(out, kind, field, len);
}

/// Push a `TSTupleElement` child.
pub(super) fn push_tuple_el<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    elem: &'ast TSTupleElement<'ast>,
    field: Field,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    match elem {
        TSTupleElement::TSOptionalType(item) => {
            child_emit::push_native(out, AstKind::TSOptionalType(item), field, len);
        }
        TSTupleElement::TSRestType(item) => {
            child_emit::push_native(out, AstKind::TSRestType(item), field, len);
        }
        match_ts_type!(TSTupleElement) => push_ts_type(out, elem.to_ts_type(), field, len),
    }
}

/// Push a `TSImportTypeQualifier` child.
pub(super) fn push_import_qual<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    qual: &'ast TSImportTypeQualifier<'ast>,
    field: Field,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    match qual {
        TSImportTypeQualifier::Identifier(ident) => {
            child_emit::push_native(out, AstKind::IdentifierName(ident), field, len);
        }
        TSImportTypeQualifier::QualifiedName(qname) => {
            child_emit::push_native(out, AstKind::TSImportTypeQualifiedName(qname), field, len);
        }
    }
}

/// Push children of a `TSLiteralType`.
pub(super) fn push_ts_literal<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    lit: &'ast TSLiteralType<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    let child = match &lit.literal {
        TSLiteral::BooleanLiteral(item) => AstKind::BooleanLiteral(item),
        TSLiteral::NumericLiteral(item) => AstKind::NumericLiteral(item),
        TSLiteral::BigIntLiteral(item) => AstKind::BigIntLiteral(item),
        TSLiteral::StringLiteral(item) => AstKind::StringLiteral(item),
        TSLiteral::TemplateLiteral(item) => AstKind::TemplateLiteral(item),
        TSLiteral::UnaryExpression(item) => AstKind::UnaryExpression(item),
    };
    child_emit::push_native(out, child, Field::Literal, len);
}

/// Push children of a `TSModuleDeclaration`.
pub(super) fn push_ts_module<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    decl: &'ast TSModuleDeclaration<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    match &decl.id {
        TSModuleDeclarationName::Identifier(ident) => {
            child_emit::push_native(out, AstKind::BindingIdentifier(ident), Field::Id, len);
        }
        TSModuleDeclarationName::StringLiteral(lit) => {
            child_emit::push_native(out, AstKind::StringLiteral(lit), Field::Id, len);
        }
    }
    if let Some(body) = &decl.body {
        match body {
            TSModuleDeclarationBody::TSModuleDeclaration(inner) => {
                child_emit::push_native(out, AstKind::TSModuleDeclaration(inner), Field::Body, len);
            }
            TSModuleDeclarationBody::TSModuleBlock(block) => {
                child_emit::push_native(out, AstKind::TSModuleBlock(block), Field::Body, len);
            }
        }
    }
}

/// Push children of a `TSImportEqualsDeclaration`.
pub(super) fn push_ts_import_equals<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    decl: &'ast TSImportEqualsDeclaration<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    child_emit::push_native(out, AstKind::BindingIdentifier(&decl.id), Field::Id, len);
    let target = match &decl.module_reference {
        TSModuleReference::ExternalModuleReference(ext) => AstKind::TSExternalModuleReference(ext),
        TSModuleReference::IdentifierReference(ident) => AstKind::IdentifierReference(ident),
        TSModuleReference::QualifiedName(qname) => AstKind::TSQualifiedName(qname),
    };
    child_emit::push_native(out, target, Field::ModuleReference, len);
}

/// Push children of a `TSEnumMember`.
pub(super) fn push_ts_enum_member<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    member: &'ast TSEnumMember<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    let key = match &member.id {
        TSEnumMemberName::Identifier(ident) => AstKind::IdentifierName(ident),
        TSEnumMemberName::String(lit) | TSEnumMemberName::ComputedString(lit) => {
            AstKind::StringLiteral(lit)
        }
        TSEnumMemberName::ComputedTemplateString(tpl) => AstKind::TemplateLiteral(tpl),
    };
    child_emit::push_native(out, key, Field::Id, len);
    if let Some(expr) = member.initializer.as_ref() {
        child_emit::push_expr(out, expr, Field::Initializer, len);
    }
}

/// Push children of a `TSTypeQuery`.
pub(super) fn push_ts_type_query<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    query: &'ast TSTypeQuery<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    if let TSTypeQueryExprName::TSImportType(imp) = &query.expr_name {
        child_emit::push_native(out, AstKind::TSImportType(imp), Field::ExprName, len);
    } else if let Some(name) = query.expr_name.as_ts_type_name() {
        push_ts_name(out, name, Field::ExprName, len);
    } else {
        // Exhausted `TSTypeQueryExprName`.
    }
    if let Some(args) = query.type_arguments.as_deref() {
        child_emit::push_native(
            out,
            AstKind::TSTypeParameterInstantiation(args),
            Field::TypeArguments,
            len,
        );
    }
}

/// Push children of a `TSTemplateLiteralType`.
pub(super) fn push_ts_template_type<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    tpl: &'ast TSTemplateLiteralType<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    let mut types = tpl.types.iter();
    for quasi in &tpl.quasis {
        child_emit::push_native(out, AstKind::TemplateElement(quasi), Field::Quasis, len);
        if let Some(ty) = types.next() {
            push_ts_type(out, ty, Field::Types, len);
        }
    }
}

/// Push children of a `TSInterfaceDeclaration`.
pub(super) fn push_ts_interface<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    decl: &'ast TSInterfaceDeclaration<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    child_emit::push_native(out, AstKind::BindingIdentifier(&decl.id), Field::Id, len);
    if let Some(params) = decl.type_parameters.as_deref() {
        child_emit::push_native(
            out,
            AstKind::TSTypeParameterDeclaration(params),
            Field::TypeParameters,
            len,
        );
    }
    for ext in &decl.extends {
        child_emit::push_native(out, AstKind::TSInterfaceHeritage(ext), Field::Extends, len);
    }
    child_emit::push_native(out, AstKind::TSInterfaceBody(&decl.body), Field::Body, len);
}

/// Push children of a `TSImportType`.
pub(super) fn push_ts_import_type<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    imp: &'ast TSImportType<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    child_emit::push_native(out, AstKind::StringLiteral(&imp.source), Field::Source, len);
    if let Some(opts) = imp.options.as_deref() {
        child_emit::push_native(out, AstKind::ObjectExpression(opts), Field::Options, len);
    }
    if let Some(qual) = &imp.qualifier {
        push_import_qual(out, qual, Field::Qualifier, len);
    }
    if let Some(args) = imp.type_arguments.as_deref() {
        child_emit::push_native(
            out,
            AstKind::TSTypeParameterInstantiation(args),
            Field::TypeArguments,
            len,
        );
    }
}

/// Push children of a `TSTypePredicate`.
pub(super) fn push_ts_predicate<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    pred: &'ast TSTypePredicate<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    let param = match &pred.parameter_name {
        TSTypePredicateName::Identifier(ident) => AstKind::IdentifierName(ident),
        TSTypePredicateName::This(this_ty) => AstKind::TSThisType(this_ty),
    };
    child_emit::push_native(out, param, Field::ParameterName, len);
    if let Some(ty) = pred.type_annotation.as_deref() {
        child_emit::push_native(
            out,
            AstKind::TSTypeAnnotation(ty),
            Field::TypeAnnotation,
            len,
        );
    }
}

/// Push children of a `TSIndexSignature`.
pub(super) fn push_ts_index_sig<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    sig: &'ast TSIndexSignature<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    for param in &sig.parameters {
        child_emit::push_native(
            out,
            AstKind::TSIndexSignatureName(param),
            Field::Parameters,
            len,
        );
    }
    child_emit::push_native(
        out,
        AstKind::TSTypeAnnotation(&sig.type_annotation),
        Field::TypeAnnotation,
        len,
    );
}

/// Push a slice of `TSType`s in one field.
pub(super) fn push_ts_types<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    types: &'ast [TSType<'ast>],
    field: Field,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    for ty in types {
        push_ts_type(out, ty, field, len);
    }
}

/// Push a slice of `TSSignature`s in one field.
pub(super) fn push_ts_sigs<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    sigs: &'ast [TSSignature<'ast>],
    field: Field,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    for sig in sigs {
        push_ts_sig(out, sig, field, len);
    }
}

/// Push children of a `TSEnumBody`.
pub(super) fn push_ts_enum_body<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    body: &'ast TSEnumBody<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    for member in &body.members {
        child_emit::push_native(out, AstKind::TSEnumMember(member), Field::Members, len);
    }
}

/// Push children of a `TSTupleType`.
pub(super) fn push_ts_tuple<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    tuple: &'ast TSTupleType<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    for elem in &tuple.element_types {
        push_tuple_el(out, elem, Field::ElementTypes, len);
    }
}

/// Push children of a `TSTypeParameterDeclaration`.
pub(super) fn push_ts_type_params<'ast, S>(
    out: &mut ChildCollector<'_, S>,
    decl: &'ast TSTypeParameterDeclaration<'ast>,
    len: Offset,
) where
    S: NodeSink<'ast>,
{
    for param in &decl.params {
        child_emit::push_native(out, AstKind::TSTypeParameter(param), Field::Params, len);
    }
}
