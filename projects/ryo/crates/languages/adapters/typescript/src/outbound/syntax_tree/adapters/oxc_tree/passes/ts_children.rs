//! Direct O(k) `ESTree` child enumeration for TypeScript type and declaration nodes.

use super::children::{
    ChildOut, ChildSink, push_body_stmts, push_expr, push_native, push_opt_expr, push_opt_native,
    push_params, push_prop_key, push_synth,
};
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

/// Push an optional TypeScript type child if present.
#[inline]
fn push_opt_ts_type<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    ty: Option<&'ast TSType<'ast>>,
    field: Field,
    len: Offset,
) {
    if let Some(item) = ty {
        push_ts_type(out, item, field, len);
    }
}

/// Push a `TSType` child (unwrapping transparent parenthesized / `JSDoc` wrappers).
pub(super) fn push_ts_type<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    ty: &'ast TSType<'ast>,
    field: Field,
    len: Offset,
) {
    match ty {
        TSType::TSParenthesizedType(inner) => push_ts_type(out, &inner.type_annotation, field, len),
        TSType::JSDocNullableType(inner) => push_ts_type(out, &inner.type_annotation, field, len),
        TSType::JSDocNonNullableType(inner) => {
            push_ts_type(out, &inner.type_annotation, field, len);
        }
        TSType::JSDocUnknownType(_) => {}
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
        | TSType::TSUnionType(_) => push_native(out, ts_type_kind(ty), field, len),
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
pub(super) fn push_ts_name<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    name: &'ast TSTypeName<'ast>,
    field: Field,
    len: Offset,
) {
    let kind = match name {
        TSTypeName::IdentifierReference(item) => AstKind::IdentifierReference(item),
        TSTypeName::QualifiedName(item) => AstKind::TSQualifiedName(item),
        TSTypeName::ThisExpression(item) => AstKind::ThisExpression(item),
    };
    push_native(out, kind, field, len);
}

/// Push a `TSSignature` child.
pub(super) fn push_ts_sig<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    sig: &'ast TSSignature<'ast>,
    field: Field,
    len: Offset,
) {
    let kind = match sig {
        TSSignature::TSIndexSignature(item) => AstKind::TSIndexSignature(item),
        TSSignature::TSPropertySignature(item) => AstKind::TSPropertySignature(item),
        TSSignature::TSCallSignatureDeclaration(item) => AstKind::TSCallSignatureDeclaration(item),
        TSSignature::TSConstructSignatureDeclaration(item) => {
            AstKind::TSConstructSignatureDeclaration(item)
        }
        TSSignature::TSMethodSignature(item) => AstKind::TSMethodSignature(item),
    };
    push_native(out, kind, field, len);
}

/// Push a `TSTupleElement` child.
fn push_tuple_el<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    elem: &'ast TSTupleElement<'ast>,
    field: Field,
    len: Offset,
) {
    match elem {
        TSTupleElement::TSOptionalType(item) => {
            push_native(out, AstKind::TSOptionalType(item), field, len);
        }
        TSTupleElement::TSRestType(item) => {
            push_native(out, AstKind::TSRestType(item), field, len);
        }
        match_ts_type!(TSTupleElement) => push_ts_type(out, elem.to_ts_type(), field, len),
    }
}

/// Push a `TSImportTypeQualifier` child.
fn push_import_qual<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    qual: &'ast TSImportTypeQualifier<'ast>,
    field: Field,
    len: Offset,
) {
    match qual {
        TSImportTypeQualifier::Identifier(ident) => {
            push_native(out, AstKind::IdentifierName(ident), field, len);
        }
        TSImportTypeQualifier::QualifiedName(qname) => {
            push_native(out, AstKind::TSImportTypeQualifiedName(qname), field, len);
        }
    }
}

/// Push children of a `TSLiteralType`.
fn push_ts_literal<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    lit: &'ast TSLiteralType<'ast>,
    len: Offset,
) {
    let child = match &lit.literal {
        TSLiteral::BooleanLiteral(item) => AstKind::BooleanLiteral(item),
        TSLiteral::NumericLiteral(item) => AstKind::NumericLiteral(item),
        TSLiteral::BigIntLiteral(item) => AstKind::BigIntLiteral(item),
        TSLiteral::StringLiteral(item) => AstKind::StringLiteral(item),
        TSLiteral::TemplateLiteral(item) => AstKind::TemplateLiteral(item),
        TSLiteral::UnaryExpression(item) => AstKind::UnaryExpression(item),
    };
    push_native(out, child, Field::Literal, len);
}

/// Push children of a `TSModuleDeclaration`.
fn push_ts_module<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    decl: &'ast TSModuleDeclaration<'ast>,
    len: Offset,
) {
    match &decl.id {
        TSModuleDeclarationName::Identifier(ident) => {
            push_native(out, AstKind::BindingIdentifier(ident), Field::Id, len);
        }
        TSModuleDeclarationName::StringLiteral(lit) => {
            push_native(out, AstKind::StringLiteral(lit), Field::Id, len);
        }
    }
    if let Some(body) = &decl.body {
        match body {
            TSModuleDeclarationBody::TSModuleDeclaration(inner) => {
                push_native(out, AstKind::TSModuleDeclaration(inner), Field::Body, len);
            }
            TSModuleDeclarationBody::TSModuleBlock(block) => {
                push_native(out, AstKind::TSModuleBlock(block), Field::Body, len);
            }
        }
    }
}

/// Push children of a `TSImportEqualsDeclaration`.
fn push_ts_import_equals<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    decl: &'ast TSImportEqualsDeclaration<'ast>,
    len: Offset,
) {
    push_native(out, AstKind::BindingIdentifier(&decl.id), Field::Id, len);
    let target = match &decl.module_reference {
        TSModuleReference::ExternalModuleReference(ext) => AstKind::TSExternalModuleReference(ext),
        TSModuleReference::IdentifierReference(ident) => AstKind::IdentifierReference(ident),
        TSModuleReference::QualifiedName(qname) => AstKind::TSQualifiedName(qname),
    };
    push_native(out, target, Field::ModuleReference, len);
}

/// Push children of a `TSEnumMember`.
fn push_ts_enum_member<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    member: &'ast TSEnumMember<'ast>,
    len: Offset,
) {
    let key = match &member.id {
        TSEnumMemberName::Identifier(ident) => AstKind::IdentifierName(ident),
        TSEnumMemberName::String(lit) | TSEnumMemberName::ComputedString(lit) => {
            AstKind::StringLiteral(lit)
        }
        TSEnumMemberName::ComputedTemplateString(tpl) => AstKind::TemplateLiteral(tpl),
    };
    push_native(out, key, Field::Id, len);
    push_opt_expr(out, member.initializer.as_ref(), Field::Initializer, len);
}

/// Push children of a `TSTypeQuery`.
fn push_ts_type_query<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    query: &'ast TSTypeQuery<'ast>,
    len: Offset,
) {
    if let TSTypeQueryExprName::TSImportType(imp) = &query.expr_name {
        push_native(out, AstKind::TSImportType(imp), Field::ExprName, len);
    } else if let Some(name) = query.expr_name.as_ts_type_name() {
        push_ts_name(out, name, Field::ExprName, len);
    } else {
        // Exhausted `TSTypeQueryExprName`.
    }
    push_opt_native(
        out,
        query
            .type_arguments
            .as_deref()
            .map(AstKind::TSTypeParameterInstantiation),
        Field::TypeArguments,
        len,
    );
}

/// Push children of a `TSTemplateLiteralType`.
fn push_ts_template_type<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    tpl: &'ast TSTemplateLiteralType<'ast>,
    len: Offset,
) {
    let mut types = tpl.types.iter();
    for quasi in &tpl.quasis {
        push_native(out, AstKind::TemplateElement(quasi), Field::Quasis, len);
        push_opt_ts_type(out, types.next(), Field::Types, len);
    }
}

/// Push children of a `TSInterfaceDeclaration`.
fn push_ts_interface<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    decl: &'ast TSInterfaceDeclaration<'ast>,
    len: Offset,
) {
    push_native(out, AstKind::BindingIdentifier(&decl.id), Field::Id, len);
    push_opt_native(
        out,
        decl.type_parameters
            .as_deref()
            .map(AstKind::TSTypeParameterDeclaration),
        Field::TypeParameters,
        len,
    );
    for ext in &decl.extends {
        push_native(out, AstKind::TSInterfaceHeritage(ext), Field::Extends, len);
    }
    push_native(out, AstKind::TSInterfaceBody(&decl.body), Field::Body, len);
}

/// Push children of a `TSImportType`.
fn push_ts_import_type<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    imp: &'ast TSImportType<'ast>,
    len: Offset,
) {
    push_native(out, AstKind::StringLiteral(&imp.source), Field::Source, len);
    push_opt_native(
        out,
        imp.options.as_deref().map(AstKind::ObjectExpression),
        Field::Options,
        len,
    );
    if let Some(qual) = &imp.qualifier {
        push_import_qual(out, qual, Field::Qualifier, len);
    }
    push_opt_native(
        out,
        imp.type_arguments
            .as_deref()
            .map(AstKind::TSTypeParameterInstantiation),
        Field::TypeArguments,
        len,
    );
}

/// Push children of a `TSTypePredicate`.
fn push_ts_predicate<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    pred: &'ast TSTypePredicate<'ast>,
    len: Offset,
) {
    let param = match &pred.parameter_name {
        TSTypePredicateName::Identifier(ident) => AstKind::IdentifierName(ident),
        TSTypePredicateName::This(this_ty) => AstKind::TSThisType(this_ty),
    };
    push_native(out, param, Field::ParameterName, len);
    push_opt_native(
        out,
        pred.type_annotation
            .as_deref()
            .map(AstKind::TSTypeAnnotation),
        Field::TypeAnnotation,
        len,
    );
}

/// Push children of a `TSIndexSignature`.
pub(super) fn push_ts_index_sig<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    sig: &'ast TSIndexSignature<'ast>,
    len: Offset,
) {
    for param in &sig.parameters {
        push_native(
            out,
            AstKind::TSIndexSignatureName(param),
            Field::Parameters,
            len,
        );
    }
    push_native(
        out,
        AstKind::TSTypeAnnotation(&sig.type_annotation),
        Field::TypeAnnotation,
        len,
    );
}

/// Push a slice of `TSType`s in one field.
fn push_ts_types<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    types: &'ast [TSType<'ast>],
    field: Field,
    len: Offset,
) {
    for ty in types {
        push_ts_type(out, ty, field, len);
    }
}

/// Push a slice of `TSSignature`s in one field.
fn push_ts_sigs<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    sigs: &'ast [TSSignature<'ast>],
    field: Field,
    len: Offset,
) {
    for sig in sigs {
        push_ts_sig(out, sig, field, len);
    }
}

/// Push children of a `TSEnumBody`.
fn push_ts_enum_body<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    body: &'ast TSEnumBody<'ast>,
    len: Offset,
) {
    for member in &body.members {
        push_native(out, AstKind::TSEnumMember(member), Field::Members, len);
    }
}

/// Push children of a `TSTupleType`.
fn push_ts_tuple<'ast, S: ChildSink<'ast>, const FILTERED: bool>(out: &mut ChildOut<'_, 'ast, S, FILTERED>, tuple: &'ast TSTupleType<'ast>, len: Offset) {
    for elem in &tuple.element_types {
        push_tuple_el(out, elem, Field::ElementTypes, len);
    }
}

/// Push children of a `TSTypeParameterDeclaration`.
fn push_ts_type_params<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    decl: &'ast TSTypeParameterDeclaration<'ast>,
    len: Offset,
) {
    for param in &decl.params {
        push_native(out, AstKind::TSTypeParameter(param), Field::Params, len);
    }
}

/// Exhaustive TypeScript AST child dispatch macro.
macro_rules! push_ts_ast_children {
    ($kind:expr, $len:expr, $out:expr) => {
        let out = $out;
        let len = $len;
        match $kind {
            AstKind::TSThisParameter(it) => push_opt_native(
                out,
                it.type_annotation.as_deref().map(AstKind::TSTypeAnnotation),
                Field::TypeAnnotation,
                len,
            ),
            AstKind::TSIndexSignatureName(it) => push_native(
                out,
                AstKind::TSTypeAnnotation(&it.type_annotation),
                Field::TypeAnnotation,
                len,
            ),
            AstKind::TSEnumDeclaration(it) => {
                push_native(out, AstKind::BindingIdentifier(&it.id), Field::Id, len);
                push_native(out, AstKind::TSEnumBody(&it.body), Field::Body, len);
            }
            AstKind::TSEnumBody(it) => push_ts_enum_body(out, it, len),
            AstKind::TSEnumMember(it) => push_ts_enum_member(out, it, len),
            AstKind::TSTypeAnnotation(it) => {
                push_ts_type(out, &it.type_annotation, Field::TypeAnnotation, len);
            }
            AstKind::TSLiteralType(it) => push_ts_literal(out, it, len),
            AstKind::TSConditionalType(it) => {
                push_ts_type(out, &it.check_type, Field::CheckType, len);
                push_ts_type(out, &it.extends_type, Field::ExtendsType, len);
                push_ts_type(out, &it.true_type, Field::TrueType, len);
                push_ts_type(out, &it.false_type, Field::FalseType, len);
            }
            AstKind::TSUnionType(it) => push_ts_types(out, &it.types, Field::Types, len),
            AstKind::TSIntersectionType(it) => push_ts_types(out, &it.types, Field::Types, len),
            AstKind::TSTypeOperator(it) => {
                push_ts_type(out, &it.type_annotation, Field::TypeAnnotation, len);
            }
            AstKind::TSArrayType(it) => {
                push_ts_type(out, &it.element_type, Field::ElementType, len)
            }
            AstKind::TSIndexedAccessType(it) => {
                push_ts_type(out, &it.object_type, Field::ObjectType, len);
                push_ts_type(out, &it.index_type, Field::IndexType, len);
            }
            AstKind::TSTupleType(it) => push_ts_tuple(out, it, len),
            AstKind::TSNamedTupleMember(it) => {
                push_native(out, AstKind::IdentifierName(&it.label), Field::Label, len);
                push_tuple_el(out, &it.element_type, Field::ElementType, len);
            }
            AstKind::TSOptionalType(it) => {
                push_ts_type(out, &it.type_annotation, Field::TypeAnnotation, len);
            }
            AstKind::TSRestType(it) => {
                push_ts_type(out, &it.type_annotation, Field::TypeAnnotation, len);
            }
            AstKind::TSTypeReference(it) => {
                push_ts_name(out, &it.type_name, Field::TypeName, len);
                push_opt_native(
                    out,
                    it.type_arguments
                        .as_deref()
                        .map(AstKind::TSTypeParameterInstantiation),
                    Field::TypeArguments,
                    len,
                );
            }
            AstKind::TSQualifiedName(it) => {
                push_ts_name(out, &it.left, Field::Left, len);
                push_native(out, AstKind::IdentifierName(&it.right), Field::Right, len);
            }
            AstKind::TSTypeParameterInstantiation(it) => {
                push_ts_types(out, &it.params, Field::Params, len);
            }
            AstKind::TSTypeParameter(it) => {
                push_native(out, AstKind::BindingIdentifier(&it.name), Field::Name, len);
                push_opt_ts_type(out, it.constraint.as_ref(), Field::Constraint, len);
                push_opt_ts_type(out, it.default.as_ref(), Field::Default, len);
            }
            AstKind::TSTypeParameterDeclaration(it) => push_ts_type_params(out, it, len),
            AstKind::TSTypeAliasDeclaration(it) => {
                push_native(out, AstKind::BindingIdentifier(&it.id), Field::Id, len);
                push_opt_native(
                    out,
                    it.type_parameters
                        .as_deref()
                        .map(AstKind::TSTypeParameterDeclaration),
                    Field::TypeParameters,
                    len,
                );
                push_ts_type(out, &it.type_annotation, Field::TypeAnnotation, len);
            }
            AstKind::TSClassImplements(it) => {
                push_ts_name(out, &it.expression, Field::Expression, len);
                push_opt_native(
                    out,
                    it.type_arguments
                        .as_deref()
                        .map(AstKind::TSTypeParameterInstantiation),
                    Field::TypeArguments,
                    len,
                );
            }
            AstKind::TSInterfaceDeclaration(it) => push_ts_interface(out, it, len),
            AstKind::TSInterfaceBody(it) => push_ts_sigs(out, &it.body, Field::Body, len),
            AstKind::TSPropertySignature(it) => {
                push_prop_key(out, &it.key, Field::Key, len);
                push_opt_native(
                    out,
                    it.type_annotation.as_deref().map(AstKind::TSTypeAnnotation),
                    Field::TypeAnnotation,
                    len,
                );
            }
            AstKind::TSIndexSignature(it) => push_ts_index_sig(out, it, len),
            AstKind::TSCallSignatureDeclaration(it) => {
                push_opt_native(
                    out,
                    it.type_parameters
                        .as_deref()
                        .map(AstKind::TSTypeParameterDeclaration),
                    Field::TypeParameters,
                    len,
                );
                push_opt_native(
                    out,
                    it.this_param.as_deref().map(AstKind::TSThisParameter),
                    Field::Params,
                    len,
                );
                push_params(out, &it.params, Field::Params);
                push_opt_native(
                    out,
                    it.return_type.as_deref().map(AstKind::TSTypeAnnotation),
                    Field::ReturnType,
                    len,
                );
            }
            AstKind::TSMethodSignature(it) => {
                push_prop_key(out, &it.key, Field::Key, len);
                push_opt_native(
                    out,
                    it.type_parameters
                        .as_deref()
                        .map(AstKind::TSTypeParameterDeclaration),
                    Field::TypeParameters,
                    len,
                );
                push_opt_native(
                    out,
                    it.this_param.as_deref().map(AstKind::TSThisParameter),
                    Field::Params,
                    len,
                );
                push_params(out, &it.params, Field::Params);
                push_opt_native(
                    out,
                    it.return_type.as_deref().map(AstKind::TSTypeAnnotation),
                    Field::ReturnType,
                    len,
                );
            }
            AstKind::TSConstructSignatureDeclaration(it) => {
                push_opt_native(
                    out,
                    it.type_parameters
                        .as_deref()
                        .map(AstKind::TSTypeParameterDeclaration),
                    Field::TypeParameters,
                    len,
                );
                push_params(out, &it.params, Field::Params);
                push_opt_native(
                    out,
                    it.return_type.as_deref().map(AstKind::TSTypeAnnotation),
                    Field::ReturnType,
                    len,
                );
            }
            AstKind::TSInterfaceHeritage(it) => {
                push_expr(out, &it.expression, Field::Expression, len);
                push_opt_native(
                    out,
                    it.type_arguments
                        .as_deref()
                        .map(AstKind::TSTypeParameterInstantiation),
                    Field::TypeArguments,
                    len,
                );
            }
            AstKind::TSTypePredicate(it) => push_ts_predicate(out, it, len),
            AstKind::TSModuleDeclaration(it) => push_ts_module(out, it, len),
            AstKind::TSGlobalDeclaration(it) => {
                push_synth(out, it.global_span, Field::Id);
                push_native(out, AstKind::TSModuleBlock(&it.body), Field::Body, len);
            }
            AstKind::TSModuleBlock(it) => push_body_stmts(out, &it.directives, &it.body, len),
            AstKind::TSTypeLiteral(it) => push_ts_sigs(out, &it.members, Field::Members, len),
            AstKind::TSInferType(it) => push_native(
                out,
                AstKind::TSTypeParameter(&it.type_parameter),
                Field::TypeParameter,
                len,
            ),
            AstKind::TSTypeQuery(it) => push_ts_type_query(out, it, len),
            AstKind::TSImportType(it) => push_ts_import_type(out, it, len),
            AstKind::TSImportTypeQualifiedName(it) => {
                push_import_qual(out, &it.left, Field::Left, len);
                push_native(out, AstKind::IdentifierName(&it.right), Field::Right, len);
            }
            AstKind::TSFunctionType(it) => {
                push_opt_native(
                    out,
                    it.type_parameters
                        .as_deref()
                        .map(AstKind::TSTypeParameterDeclaration),
                    Field::TypeParameters,
                    len,
                );
                push_opt_native(
                    out,
                    it.this_param.as_deref().map(AstKind::TSThisParameter),
                    Field::Params,
                    len,
                );
                push_params(out, &it.params, Field::Params);
                push_native(
                    out,
                    AstKind::TSTypeAnnotation(&it.return_type),
                    Field::ReturnType,
                    len,
                );
            }
            AstKind::TSConstructorType(it) => {
                push_opt_native(
                    out,
                    it.type_parameters
                        .as_deref()
                        .map(AstKind::TSTypeParameterDeclaration),
                    Field::TypeParameters,
                    len,
                );
                push_params(out, &it.params, Field::Params);
                push_native(
                    out,
                    AstKind::TSTypeAnnotation(&it.return_type),
                    Field::ReturnType,
                    len,
                );
            }
            AstKind::TSMappedType(it) => {
                push_native(out, AstKind::BindingIdentifier(&it.key), Field::Key, len);
                push_ts_type(out, &it.constraint, Field::Constraint, len);
                push_opt_ts_type(out, it.name_type.as_ref(), Field::NameType, len);
                push_opt_ts_type(out, it.type_annotation.as_ref(), Field::TypeAnnotation, len);
            }
            AstKind::TSTemplateLiteralType(it) => push_ts_template_type(out, it, len),
            AstKind::TSAsExpression(it) => {
                push_expr(out, &it.expression, Field::Expression, len);
                push_ts_type(out, &it.type_annotation, Field::TypeAnnotation, len);
            }
            AstKind::TSSatisfiesExpression(it) => {
                push_expr(out, &it.expression, Field::Expression, len);
                push_ts_type(out, &it.type_annotation, Field::TypeAnnotation, len);
            }
            AstKind::TSTypeAssertion(it) => {
                push_ts_type(out, &it.type_annotation, Field::TypeAnnotation, len);
                push_expr(out, &it.expression, Field::Expression, len);
            }
            AstKind::TSImportEqualsDeclaration(it) => push_ts_import_equals(out, it, len),
            AstKind::TSExternalModuleReference(it) => push_native(
                out,
                AstKind::StringLiteral(&it.expression),
                Field::Expression,
                len,
            ),
            AstKind::TSNonNullExpression(it) => {
                push_expr(out, &it.expression, Field::Expression, len)
            }
            AstKind::Decorator(it) => push_expr(out, &it.expression, Field::Expression, len),
            AstKind::TSExportAssignment(it) => {
                push_expr(out, &it.expression, Field::Expression, len)
            }
            AstKind::TSNamespaceExportDeclaration(it) => {
                push_native(out, AstKind::IdentifierName(&it.id), Field::Id, len);
            }
            AstKind::TSInstantiationExpression(it) => {
                push_expr(out, &it.expression, Field::Expression, len);
                push_native(
                    out,
                    AstKind::TSTypeParameterInstantiation(&it.type_arguments),
                    Field::TypeArguments,
                    len,
                );
            }
            AstKind::Program(_)
            | AstKind::Directive(_)
            | AstKind::BlockStatement(_)
            | AstKind::FunctionBody(_)
            | AstKind::StaticBlock(_)
            | AstKind::ExpressionStatement(_)
            | AstKind::IfStatement(_)
            | AstKind::DoWhileStatement(_)
            | AstKind::WhileStatement(_)
            | AstKind::ForStatement(_)
            | AstKind::ForInStatement(_)
            | AstKind::ForOfStatement(_)
            | AstKind::ContinueStatement(_)
            | AstKind::BreakStatement(_)
            | AstKind::ReturnStatement(_)
            | AstKind::WithStatement(_)
            | AstKind::SwitchStatement(_)
            | AstKind::SwitchCase(_)
            | AstKind::LabeledStatement(_)
            | AstKind::ThrowStatement(_)
            | AstKind::TryStatement(_)
            | AstKind::CatchClause(_)
            | AstKind::ArrayExpression(_)
            | AstKind::ObjectExpression(_)
            | AstKind::ObjectProperty(_)
            | AstKind::TemplateLiteral(_)
            | AstKind::TaggedTemplateExpression(_)
            | AstKind::ComputedMemberExpression(_)
            | AstKind::StaticMemberExpression(_)
            | AstKind::PrivateFieldExpression(_)
            | AstKind::CallExpression(_)
            | AstKind::NewExpression(_)
            | AstKind::ImportMeta(_)
            | AstKind::NewTarget(_)
            | AstKind::SpreadElement(_)
            | AstKind::UpdateExpression(_)
            | AstKind::UnaryExpression(_)
            | AstKind::BinaryExpression(_)
            | AstKind::PrivateInExpression(_)
            | AstKind::LogicalExpression(_)
            | AstKind::ConditionalExpression(_)
            | AstKind::AssignmentExpression(_)
            | AstKind::SequenceExpression(_)
            | AstKind::AwaitExpression(_)
            | AstKind::YieldExpression(_)
            | AstKind::ChainExpression(_)
            | AstKind::ImportExpression(_)
            | AstKind::ArrowFunctionExpression(_)
            | AstKind::VariableDeclaration(_)
            | AstKind::VariableDeclarator(_)
            | AstKind::Function(_)
            | AstKind::Class(_)
            | AstKind::ClassBody(_)
            | AstKind::MethodDefinition(_)
            | AstKind::PropertyDefinition(_)
            | AstKind::AccessorProperty(_)
            | AstKind::ImportDeclaration(_)
            | AstKind::ImportSpecifier(_)
            | AstKind::ImportDefaultSpecifier(_)
            | AstKind::ImportNamespaceSpecifier(_)
            | AstKind::ImportAttribute(_)
            | AstKind::ExportNamedDeclaration(_)
            | AstKind::ExportDefaultDeclaration(_)
            | AstKind::ExportAllDeclaration(_)
            | AstKind::ExportSpecifier(_)
            | AstKind::ArrayAssignmentTarget(_)
            | AstKind::ObjectAssignmentTarget(_)
            | AstKind::AssignmentTargetRest(_)
            | AstKind::AssignmentTargetWithDefault(_)
            | AstKind::AssignmentTargetPropertyIdentifier(_)
            | AstKind::AssignmentTargetPropertyProperty(_)
            | AstKind::AssignmentPattern(_)
            | AstKind::ObjectPattern(_)
            | AstKind::BindingProperty(_)
            | AstKind::ArrayPattern(_)
            | AstKind::BindingRestElement(_)
            | AstKind::JSXElement(_)
            | AstKind::JSXOpeningElement(_)
            | AstKind::JSXClosingElement(_)
            | AstKind::JSXFragment(_)
            | AstKind::JSXNamespacedName(_)
            | AstKind::JSXMemberExpression(_)
            | AstKind::JSXExpressionContainer(_)
            | AstKind::JSXAttribute(_)
            | AstKind::JSXSpreadAttribute(_)
            | AstKind::JSXSpreadChild(_)
            | AstKind::IdentifierName(_)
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

/// Push children of any TypeScript AST node.
pub(super) fn push_ts_decl_children<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    kind: AstKind<'ast>,
    len: Offset,
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
) {
    push_ts_ast_children!(kind, len, out);
}
