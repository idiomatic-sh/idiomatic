//! Direct `ESTree` child dispatch for TypeScript AST productions.

use super::super::types::ChildCollector;
use super::child_emit::NodeSink;
use super::{child_emit, child_stmt, ts_type_children};
use crate::domain::fields::types::Field;
use oxc_ast::AstKind;
use ryo_language::{Flag, Offset};

/// TypeScript child-collector wrapper around `ChildCollector` avoiding split inherent impls.
struct TsDeclCollector<'c, 'o, S>(&'c mut ChildCollector<'o, S>);

impl<'ast, S> TsDeclCollector<'_, '_, S>
where
    S: NodeSink<'ast>,
{
    /// Push children of TypeScript type-expression productions; returns `Flag::Raised` if handled.
    fn push_ts_type_node_children(&mut self, kind: AstKind<'ast>, len: Offset) -> Flag {
        if let AstKind::TSTypeAnnotation(it) = kind {
            ts_type_children::push_ts_type(self.0, &it.type_annotation, Field::TypeAnnotation, len);
        } else if let AstKind::TSLiteralType(it) = kind {
            ts_type_children::push_ts_literal(self.0, it, len);
        } else if let AstKind::TSConditionalType(it) = kind {
            ts_type_children::push_ts_type(self.0, &it.check_type, Field::CheckType, len);
            ts_type_children::push_ts_type(self.0, &it.extends_type, Field::ExtendsType, len);
            ts_type_children::push_ts_type(self.0, &it.true_type, Field::TrueType, len);
            ts_type_children::push_ts_type(self.0, &it.false_type, Field::FalseType, len);
        } else if let AstKind::TSUnionType(it) = kind {
            ts_type_children::push_ts_types(self.0, &it.types, Field::Types, len);
        } else if let AstKind::TSIntersectionType(it) = kind {
            ts_type_children::push_ts_types(self.0, &it.types, Field::Types, len);
        } else if let AstKind::TSTypeOperator(it) = kind {
            ts_type_children::push_ts_type(self.0, &it.type_annotation, Field::TypeAnnotation, len);
        } else if let AstKind::TSArrayType(it) = kind {
            ts_type_children::push_ts_type(self.0, &it.element_type, Field::ElementType, len);
        } else if let AstKind::TSIndexedAccessType(it) = kind {
            ts_type_children::push_ts_type(self.0, &it.object_type, Field::ObjectType, len);
            ts_type_children::push_ts_type(self.0, &it.index_type, Field::IndexType, len);
        } else if let AstKind::TSTupleType(it) = kind {
            ts_type_children::push_ts_tuple(self.0, it, len);
        } else if let AstKind::TSNamedTupleMember(it) = kind {
            child_emit::push_native(
                self.0,
                AstKind::IdentifierName(&it.label),
                Field::Label,
                len,
            );
            ts_type_children::push_tuple_el(self.0, &it.element_type, Field::ElementType, len);
        } else if let AstKind::TSOptionalType(it) = kind {
            ts_type_children::push_ts_type(self.0, &it.type_annotation, Field::TypeAnnotation, len);
        } else if let AstKind::TSRestType(it) = kind {
            ts_type_children::push_ts_type(self.0, &it.type_annotation, Field::TypeAnnotation, len);
        } else if let AstKind::TSTypeReference(it) = kind {
            ts_type_children::push_ts_name(self.0, &it.type_name, Field::TypeName, len);
            if let Some(args) = it.type_arguments.as_deref() {
                child_emit::push_native(
                    self.0,
                    AstKind::TSTypeParameterInstantiation(args),
                    Field::TypeArguments,
                    len,
                );
            }
        } else if let AstKind::TSQualifiedName(it) = kind {
            ts_type_children::push_ts_name(self.0, &it.left, Field::Left, len);
            child_emit::push_native(
                self.0,
                AstKind::IdentifierName(&it.right),
                Field::Right,
                len,
            );
        } else if let AstKind::TSTypeParameterInstantiation(it) = kind {
            ts_type_children::push_ts_types(self.0, &it.params, Field::Params, len);
        } else if let AstKind::TSTypeParameter(it) = kind {
            child_emit::push_native(
                self.0,
                AstKind::BindingIdentifier(&it.name),
                Field::Name,
                len,
            );
            if let Some(constraint) = it.constraint.as_ref() {
                ts_type_children::push_ts_type(self.0, constraint, Field::Constraint, len);
            }
            if let Some(default) = it.default.as_ref() {
                ts_type_children::push_ts_type(self.0, default, Field::Default, len);
            }
        } else if let AstKind::TSTypeParameterDeclaration(it) = kind {
            ts_type_children::push_ts_type_params(self.0, it, len);
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Push children of TypeScript signature and member productions; returns `Flag::Raised` if handled.
    fn push_ts_signature_children(&mut self, kind: AstKind<'ast>, len: Offset) -> Flag {
        if let AstKind::TSThisParameter(it) = kind {
            if let Some(ty) = it.type_annotation.as_deref() {
                child_emit::push_native(
                    self.0,
                    AstKind::TSTypeAnnotation(ty),
                    Field::TypeAnnotation,
                    len,
                );
            }
        } else if let AstKind::TSIndexSignatureName(it) = kind {
            child_emit::push_native(
                self.0,
                AstKind::TSTypeAnnotation(&it.type_annotation),
                Field::TypeAnnotation,
                len,
            );
        } else if let AstKind::TSPropertySignature(it) = kind {
            child_emit::push_prop_key(self.0, &it.key, Field::Key, len);
            if let Some(ty) = it.type_annotation.as_deref() {
                child_emit::push_native(
                    self.0,
                    AstKind::TSTypeAnnotation(ty),
                    Field::TypeAnnotation,
                    len,
                );
            }
        } else if let AstKind::TSIndexSignature(it) = kind {
            ts_type_children::push_ts_index_sig(self.0, it, len);
        } else if let AstKind::TSCallSignatureDeclaration(it) = kind {
            if let Some(params) = it.type_parameters.as_deref() {
                child_emit::push_native(
                    self.0,
                    AstKind::TSTypeParameterDeclaration(params),
                    Field::TypeParameters,
                    len,
                );
            }
            if let Some(this_param) = it.this_param.as_deref() {
                child_emit::push_native(
                    self.0,
                    AstKind::TSThisParameter(this_param),
                    Field::Params,
                    len,
                );
            }
            child_stmt::push_params(self.0, &it.params, Field::Params);
            if let Some(ret) = it.return_type.as_deref() {
                child_emit::push_native(
                    self.0,
                    AstKind::TSTypeAnnotation(ret),
                    Field::ReturnType,
                    len,
                );
            }
        } else if let AstKind::TSMethodSignature(it) = kind {
            child_emit::push_prop_key(self.0, &it.key, Field::Key, len);
            if let Some(params) = it.type_parameters.as_deref() {
                child_emit::push_native(
                    self.0,
                    AstKind::TSTypeParameterDeclaration(params),
                    Field::TypeParameters,
                    len,
                );
            }
            if let Some(this_param) = it.this_param.as_deref() {
                child_emit::push_native(
                    self.0,
                    AstKind::TSThisParameter(this_param),
                    Field::Params,
                    len,
                );
            }
            child_stmt::push_params(self.0, &it.params, Field::Params);
            if let Some(ret) = it.return_type.as_deref() {
                child_emit::push_native(
                    self.0,
                    AstKind::TSTypeAnnotation(ret),
                    Field::ReturnType,
                    len,
                );
            }
        } else {
            return self.push_ts_callable_type_children(kind, len);
        }
        Flag::Raised
    }

    /// Push children of construct-signature, function-type, and constructor-type productions.
    fn push_ts_callable_type_children(&mut self, kind: AstKind<'ast>, len: Offset) -> Flag {
        if let AstKind::TSConstructSignatureDeclaration(it) = kind {
            if let Some(params) = it.type_parameters.as_deref() {
                child_emit::push_native(
                    self.0,
                    AstKind::TSTypeParameterDeclaration(params),
                    Field::TypeParameters,
                    len,
                );
            }
            child_stmt::push_params(self.0, &it.params, Field::Params);
            if let Some(ret) = it.return_type.as_deref() {
                child_emit::push_native(
                    self.0,
                    AstKind::TSTypeAnnotation(ret),
                    Field::ReturnType,
                    len,
                );
            }
        } else if let AstKind::TSFunctionType(it) = kind {
            if let Some(params) = it.type_parameters.as_deref() {
                child_emit::push_native(
                    self.0,
                    AstKind::TSTypeParameterDeclaration(params),
                    Field::TypeParameters,
                    len,
                );
            }
            if let Some(this_param) = it.this_param.as_deref() {
                child_emit::push_native(
                    self.0,
                    AstKind::TSThisParameter(this_param),
                    Field::Params,
                    len,
                );
            }
            child_stmt::push_params(self.0, &it.params, Field::Params);
            child_emit::push_native(
                self.0,
                AstKind::TSTypeAnnotation(&it.return_type),
                Field::ReturnType,
                len,
            );
        } else if let AstKind::TSConstructorType(it) = kind {
            if let Some(params) = it.type_parameters.as_deref() {
                child_emit::push_native(
                    self.0,
                    AstKind::TSTypeParameterDeclaration(params),
                    Field::TypeParameters,
                    len,
                );
            }
            child_stmt::push_params(self.0, &it.params, Field::Params);
            child_emit::push_native(
                self.0,
                AstKind::TSTypeAnnotation(&it.return_type),
                Field::ReturnType,
                len,
            );
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Push children of TypeScript declaration, module, and assertion productions.
    fn push_ts_misc_decl_children(&mut self, kind: AstKind<'ast>, len: Offset) -> Flag {
        if let AstKind::TSEnumDeclaration(it) = kind {
            child_emit::push_native(self.0, AstKind::BindingIdentifier(&it.id), Field::Id, len);
            child_emit::push_native(self.0, AstKind::TSEnumBody(&it.body), Field::Body, len);
        } else if let AstKind::TSEnumBody(it) = kind {
            ts_type_children::push_ts_enum_body(self.0, it, len);
        } else if let AstKind::TSEnumMember(it) = kind {
            ts_type_children::push_ts_enum_member(self.0, it, len);
        } else if let AstKind::TSTypeAliasDeclaration(it) = kind {
            child_emit::push_native(self.0, AstKind::BindingIdentifier(&it.id), Field::Id, len);
            if let Some(params) = it.type_parameters.as_deref() {
                child_emit::push_native(
                    self.0,
                    AstKind::TSTypeParameterDeclaration(params),
                    Field::TypeParameters,
                    len,
                );
            }
            ts_type_children::push_ts_type(self.0, &it.type_annotation, Field::TypeAnnotation, len);
        } else if let AstKind::TSClassImplements(it) = kind {
            ts_type_children::push_ts_name(self.0, &it.expression, Field::Expression, len);
            if let Some(args) = it.type_arguments.as_deref() {
                child_emit::push_native(
                    self.0,
                    AstKind::TSTypeParameterInstantiation(args),
                    Field::TypeArguments,
                    len,
                );
            }
        } else if let AstKind::TSInterfaceDeclaration(it) = kind {
            ts_type_children::push_ts_interface(self.0, it, len);
        } else if let AstKind::TSInterfaceBody(it) = kind {
            ts_type_children::push_ts_sigs(self.0, &it.body, Field::Body, len);
        } else if let AstKind::TSInterfaceHeritage(it) = kind {
            child_emit::push_expr(self.0, &it.expression, Field::Expression, len);
            if let Some(args) = it.type_arguments.as_deref() {
                child_emit::push_native(
                    self.0,
                    AstKind::TSTypeParameterInstantiation(args),
                    Field::TypeArguments,
                    len,
                );
            }
        } else if let AstKind::TSTypePredicate(it) = kind {
            ts_type_children::push_ts_predicate(self.0, it, len);
        } else if let AstKind::TSModuleDeclaration(it) = kind {
            ts_type_children::push_ts_module(self.0, it, len);
        } else if let AstKind::TSGlobalDeclaration(it) = kind {
            child_emit::push_synth(self.0, it.global_span, Field::Id);
            child_emit::push_native(self.0, AstKind::TSModuleBlock(&it.body), Field::Body, len);
        } else if let AstKind::TSModuleBlock(it) = kind {
            child_stmt::push_body_stmts(self.0, &it.directives, &it.body, len);
        } else if let AstKind::TSTypeLiteral(it) = kind {
            ts_type_children::push_ts_sigs(self.0, &it.members, Field::Members, len);
        } else if let AstKind::TSInferType(it) = kind {
            child_emit::push_native(
                self.0,
                AstKind::TSTypeParameter(&it.type_parameter),
                Field::TypeParameter,
                len,
            );
        } else if let AstKind::TSTypeQuery(it) = kind {
            ts_type_children::push_ts_type_query(self.0, it, len);
        } else if let AstKind::TSImportType(it) = kind {
            ts_type_children::push_ts_import_type(self.0, it, len);
        } else if let AstKind::TSImportTypeQualifiedName(it) = kind {
            ts_type_children::push_import_qual(self.0, &it.left, Field::Left, len);
            child_emit::push_native(
                self.0,
                AstKind::IdentifierName(&it.right),
                Field::Right,
                len,
            );
        } else if let AstKind::TSMappedType(it) = kind {
            child_emit::push_native(self.0, AstKind::BindingIdentifier(&it.key), Field::Key, len);
            ts_type_children::push_ts_type(self.0, &it.constraint, Field::Constraint, len);
            if let Some(name_type) = it.name_type.as_ref() {
                ts_type_children::push_ts_type(self.0, name_type, Field::NameType, len);
            }
            if let Some(ty) = it.type_annotation.as_ref() {
                ts_type_children::push_ts_type(self.0, ty, Field::TypeAnnotation, len);
            }
        } else if let AstKind::TSTemplateLiteralType(it) = kind {
            ts_type_children::push_ts_template_type(self.0, it, len);
        } else {
            return self.push_ts_expr_and_import_children(kind, len);
        }
        Flag::Raised
    }

    /// Push children of TypeScript expression wrappers, decorators, and import/export forms.
    fn push_ts_expr_and_import_children(&mut self, kind: AstKind<'ast>, len: Offset) -> Flag {
        if let AstKind::TSAsExpression(it) = kind {
            child_emit::push_expr(self.0, &it.expression, Field::Expression, len);
            ts_type_children::push_ts_type(self.0, &it.type_annotation, Field::TypeAnnotation, len);
        } else if let AstKind::TSSatisfiesExpression(it) = kind {
            child_emit::push_expr(self.0, &it.expression, Field::Expression, len);
            ts_type_children::push_ts_type(self.0, &it.type_annotation, Field::TypeAnnotation, len);
        } else if let AstKind::TSTypeAssertion(it) = kind {
            ts_type_children::push_ts_type(self.0, &it.type_annotation, Field::TypeAnnotation, len);
            child_emit::push_expr(self.0, &it.expression, Field::Expression, len);
        } else if let AstKind::TSImportEqualsDeclaration(it) = kind {
            ts_type_children::push_ts_import_equals(self.0, it, len);
        } else if let AstKind::TSExternalModuleReference(it) = kind {
            child_emit::push_native(
                self.0,
                AstKind::StringLiteral(&it.expression),
                Field::Expression,
                len,
            );
        } else if let AstKind::TSNonNullExpression(it) = kind {
            child_emit::push_expr(self.0, &it.expression, Field::Expression, len);
        } else if let AstKind::Decorator(it) = kind {
            child_emit::push_expr(self.0, &it.expression, Field::Expression, len);
        } else if let AstKind::TSExportAssignment(it) = kind {
            child_emit::push_expr(self.0, &it.expression, Field::Expression, len);
        } else if let AstKind::TSNamespaceExportDeclaration(it) = kind {
            child_emit::push_native(self.0, AstKind::IdentifierName(&it.id), Field::Id, len);
        } else if let AstKind::TSInstantiationExpression(it) = kind {
            child_emit::push_expr(self.0, &it.expression, Field::Expression, len);
            child_emit::push_native(
                self.0,
                AstKind::TSTypeParameterInstantiation(&it.type_arguments),
                Field::TypeArguments,
                len,
            );
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }
}

/// Push children of any TypeScript AST node; returns `Flag::Raised` when handled.
pub(super) fn push_ts_decl_children<'ast, S>(
    kind: AstKind<'ast>,
    len: Offset,
    out: &mut ChildCollector<'_, S>,
) -> Flag
where
    S: NodeSink<'ast>,
{
    let mut collector = TsDeclCollector(out);
    if collector.push_ts_type_node_children(kind, len) == Flag::Raised {
        return Flag::Raised;
    }
    if collector.push_ts_signature_children(kind, len) == Flag::Raised {
        return Flag::Raised;
    }
    collector.push_ts_misc_decl_children(kind, len)
}
