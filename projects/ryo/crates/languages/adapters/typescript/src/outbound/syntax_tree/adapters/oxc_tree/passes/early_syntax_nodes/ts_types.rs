//! Iterative TypeScript type, signature, and parameter node-presence marking for `PresentNodes`.

use super::{PresentNodes, TsMarkTask};
use crate::domain::nodes::types::Node;
use oxc_ast::ast::{
    BindingPattern, ObjectPropertyKind, TSImportType, TSImportTypeQualifier, TSLiteral,
    TSSignature, TSTupleElement, TSType, TSTypeParameterDeclaration, TSTypePredicateName,
    TSTypeQueryExprName,
};
use oxc_ast::match_ts_type;

/// Wrapper around `PresentNodes` for iterative TypeScript type and signature traversal.
pub(super) struct TsTypeMarker<'p>(pub(super) &'p mut PresentNodes);

impl TsTypeMarker<'_> {
    /// Push all parameter constraints/defaults of a `TSTypeParameterDeclaration` onto `stack`.
    pub(super) fn push_type_params_into<'a>(
        &mut self,
        decl: &'a TSTypeParameterDeclaration<'a>,
        stack: &mut Vec<TsMarkTask<'a>>,
    ) {
        self.0.mark(Node::TSTypeParameterDeclaration);
        for param in &decl.params {
            self.0.mark(Node::TSTypeParameter);
            self.0.mark(Node::Identifier);
            if let Some(constraint) = &param.constraint {
                stack.push(TsMarkTask::Type(constraint));
            }
            if let Some(default) = &param.default {
                stack.push(TsMarkTask::Type(default));
            }
        }
    }

    /// Mark one `TSImportType` node and push its nested types onto `stack`.
    fn mark_ts_import_type<'a>(
        &mut self,
        imp: &'a TSImportType<'a>,
        stack: &mut Vec<TsMarkTask<'a>>,
    ) {
        self.0.mark(Node::TSImportType);
        self.0.mark(Node::Literal);
        if let Some(opts) = imp.options.as_deref() {
            self.0.mark(Node::ObjectExpression);
            for prop in &opts.properties {
                match prop {
                    ObjectPropertyKind::ObjectProperty(entry) => {
                        self.0.mark(Node::Property);
                        if entry.computed {
                            if let Some(expr) = entry.key.as_expression() {
                                self.0.mark_simple_expr_or_all(expr);
                            }
                        } else {
                            self.0.mark_non_computed_prop_key(&entry.key);
                        }
                        self.0.mark_simple_expr_or_all(&entry.value);
                    }
                    ObjectPropertyKind::SpreadProperty(_) => self.0.mark_all_nodes(),
                }
            }
        }
        if let Some(qual) = &imp.qualifier {
            let mut cur = qual;
            loop {
                match cur {
                    TSImportTypeQualifier::Identifier(_) => {
                        self.0.mark(Node::Identifier);
                        break;
                    }
                    TSImportTypeQualifier::QualifiedName(qname) => {
                        self.0.mark(Node::TSQualifiedName);
                        self.0.mark(Node::Identifier);
                        cur = &qname.left;
                    }
                }
            }
        }
        if let Some(args) = imp.type_arguments.as_deref() {
            self.0.mark(Node::TSTypeParameterInstantiation);
            stack.extend(args.params.iter().map(TsMarkTask::Type));
        }
    }

    /// Drain the iterative TypeScript type/signature marking worklist.
    pub(super) fn drain_ts_stack(&mut self, stack: &mut Vec<TsMarkTask<'_>>) {
        while let Some(task) = stack.pop() {
            match task {
                TsMarkTask::Type(ty) => self.step_ts_type(ty, stack),
                TsMarkTask::Sig(sig) => self.step_ts_sig(sig, stack),
                TsMarkTask::Params(params) => {
                    for param in &params.items {
                        if param.accessibility.is_some() || param.readonly || param.r#override {
                            self.0.mark(Node::TSParameterProperty);
                        }
                        if let Some(init) = param.initializer.as_deref() {
                            self.0.mark(Node::AssignmentPattern);
                            self.0.mark_simple_expr_or_all(init);
                        }
                        if !param.decorators.is_empty() {
                            self.0.mark(Node::Decorator);
                            self.0.mark_all_nodes();
                        }
                        if let Some(ann) = param.type_annotation.as_deref() {
                            self.0.mark(Node::TSTypeAnnotation);
                            stack.push(TsMarkTask::Type(&ann.type_annotation));
                        }
                        stack.push(TsMarkTask::Binding(&param.pattern));
                    }
                    if let Some(rest) = &params.rest {
                        self.0.mark(Node::RestElement);
                        if !rest.decorators.is_empty() {
                            self.0.mark(Node::Decorator);
                            self.0.mark_all_nodes();
                        }
                        if let Some(ann) = rest.type_annotation.as_deref() {
                            self.0.mark(Node::TSTypeAnnotation);
                            stack.push(TsMarkTask::Type(&ann.type_annotation));
                        }
                        stack.push(TsMarkTask::Binding(&rest.rest.argument));
                    }
                }
                TsMarkTask::Binding(pat) => self.step_binding(pat, stack),
            }
        }
    }

    /// Process one `BindingPattern` inside a TS signature or ambient function.
    fn step_binding<'a>(&mut self, pat: &'a BindingPattern<'a>, stack: &mut Vec<TsMarkTask<'a>>) {
        match pat {
            BindingPattern::BindingIdentifier(_) => self.0.mark(Node::Identifier),
            BindingPattern::AssignmentPattern(assign) => {
                self.0.mark(Node::AssignmentPattern);
                self.0.mark_simple_expr_or_all(&assign.right);
                stack.push(TsMarkTask::Binding(&assign.left));
            }
            BindingPattern::ObjectPattern(obj) => {
                self.0.mark(Node::ObjectPattern);
                for prop in &obj.properties {
                    self.0.mark(Node::Property);
                    if prop.computed {
                        if let Some(expr) = prop.key.as_expression() {
                            self.0.mark_simple_expr_or_all(expr);
                        }
                    } else {
                        self.0.mark_non_computed_prop_key(&prop.key);
                    }
                    stack.push(TsMarkTask::Binding(&prop.value));
                }
                if let Some(rest) = &obj.rest {
                    self.0.mark(Node::RestElement);
                    stack.push(TsMarkTask::Binding(&rest.argument));
                }
            }
            BindingPattern::ArrayPattern(arr) => {
                self.0.mark(Node::ArrayPattern);
                stack.extend(arr.elements.iter().flatten().map(TsMarkTask::Binding));
                if let Some(rest) = &arr.rest {
                    self.0.mark(Node::RestElement);
                    stack.push(TsMarkTask::Binding(&rest.argument));
                }
            }
        }
    }

    /// Process one `TSSignature` item onto `stack`.
    fn step_ts_sig<'a>(&mut self, sig: &'a TSSignature<'a>, stack: &mut Vec<TsMarkTask<'a>>) {
        match sig {
            TSSignature::TSIndexSignature(item) => {
                self.0.mark(Node::TSIndexSignature);
                for param in &item.parameters {
                    self.0.mark(Node::Identifier);
                    self.0.mark(Node::TSTypeAnnotation);
                    stack.push(TsMarkTask::Type(&param.type_annotation.type_annotation));
                }
                self.0.mark(Node::TSTypeAnnotation);
                stack.push(TsMarkTask::Type(&item.type_annotation.type_annotation));
            }
            TSSignature::TSPropertySignature(item) => {
                self.0.mark(Node::TSPropertySignature);
                if item.computed {
                    if let Some(expr) = item.key.as_expression() {
                        self.0.mark_simple_expr_or_all(expr);
                    }
                } else {
                    self.0.mark_non_computed_prop_key(&item.key);
                }
                if let Some(ann) = item.type_annotation.as_deref() {
                    self.0.mark(Node::TSTypeAnnotation);
                    stack.push(TsMarkTask::Type(&ann.type_annotation));
                }
            }
            TSSignature::TSMethodSignature(item) => {
                self.0.mark(Node::TSMethodSignature);
                if item.computed {
                    if let Some(expr) = item.key.as_expression() {
                        self.0.mark_simple_expr_or_all(expr);
                    }
                } else {
                    self.0.mark_non_computed_prop_key(&item.key);
                }
                if let Some(params) = item.type_parameters.as_deref() {
                    self.push_type_params_into(params, stack);
                }
                if let Some(this_p) = item.this_param.as_deref() {
                    self.0.mark(Node::Identifier);
                    if let Some(ann) = this_p.type_annotation.as_deref() {
                        self.0.mark(Node::TSTypeAnnotation);
                        stack.push(TsMarkTask::Type(&ann.type_annotation));
                    }
                }
                stack.push(TsMarkTask::Params(&item.params));
                if let Some(ret) = item.return_type.as_deref() {
                    self.0.mark(Node::TSTypeAnnotation);
                    stack.push(TsMarkTask::Type(&ret.type_annotation));
                }
            }
            TSSignature::TSCallSignatureDeclaration(item) => {
                self.0.mark(Node::TSCallSignatureDeclaration);
                if let Some(params) = item.type_parameters.as_deref() {
                    self.push_type_params_into(params, stack);
                }
                if let Some(this_p) = item.this_param.as_deref() {
                    self.0.mark(Node::Identifier);
                    if let Some(ann) = this_p.type_annotation.as_deref() {
                        self.0.mark(Node::TSTypeAnnotation);
                        stack.push(TsMarkTask::Type(&ann.type_annotation));
                    }
                }
                stack.push(TsMarkTask::Params(&item.params));
                if let Some(ret) = item.return_type.as_deref() {
                    self.0.mark(Node::TSTypeAnnotation);
                    stack.push(TsMarkTask::Type(&ret.type_annotation));
                }
            }
            TSSignature::TSConstructSignatureDeclaration(item) => {
                self.0.mark(Node::TSConstructSignatureDeclaration);
                if let Some(params) = item.type_parameters.as_deref() {
                    self.push_type_params_into(params, stack);
                }
                stack.push(TsMarkTask::Params(&item.params));
                if let Some(ret) = item.return_type.as_deref() {
                    self.0.mark(Node::TSTypeAnnotation);
                    stack.push(TsMarkTask::Type(&ret.type_annotation));
                }
            }
        }
    }

    /// Process one `TSTupleElement` onto `stack`.
    fn push_tuple_elem<'a>(
        &mut self,
        elem: &'a TSTupleElement<'a>,
        stack: &mut Vec<TsMarkTask<'a>>,
    ) {
        match elem {
            TSTupleElement::TSOptionalType(opt) => {
                self.0.mark(Node::TSOptionalType);
                stack.push(TsMarkTask::Type(&opt.type_annotation));
            }
            TSTupleElement::TSRestType(rest) => {
                self.0.mark(Node::TSRestType);
                stack.push(TsMarkTask::Type(&rest.type_annotation));
            }
            match_ts_type!(TSTupleElement) => stack.push(TsMarkTask::Type(elem.to_ts_type())),
        }
    }

    /// Process keyword, wrapper, and basic structural `TSType` variants.
    fn step_ts_type<'a>(&mut self, ty: &'a TSType<'a>, stack: &mut Vec<TsMarkTask<'a>>) {
        match ty {
            TSType::TSAnyKeyword(_) => self.0.mark(Node::TSAnyKeyword),
            TSType::TSBigIntKeyword(_) => self.0.mark(Node::TSBigIntKeyword),
            TSType::TSBooleanKeyword(_) => self.0.mark(Node::TSBooleanKeyword),
            TSType::TSIntrinsicKeyword(_) => self.0.mark(Node::TSIntrinsicKeyword),
            TSType::TSNeverKeyword(_) => self.0.mark(Node::TSNeverKeyword),
            TSType::TSNullKeyword(_) => self.0.mark(Node::TSNullKeyword),
            TSType::TSNumberKeyword(_) => self.0.mark(Node::TSNumberKeyword),
            TSType::TSObjectKeyword(_) => self.0.mark(Node::TSObjectKeyword),
            TSType::TSStringKeyword(_) => self.0.mark(Node::TSStringKeyword),
            TSType::TSSymbolKeyword(_) => self.0.mark(Node::TSSymbolKeyword),
            TSType::TSUndefinedKeyword(_) => self.0.mark(Node::TSUndefinedKeyword),
            TSType::TSUnknownKeyword(_) => self.0.mark(Node::TSUnknownKeyword),
            TSType::TSVoidKeyword(_) => self.0.mark(Node::TSVoidKeyword),
            TSType::TSThisType(_) => self.0.mark(Node::TSThisType),
            TSType::TSParenthesizedType(inner) => {
                stack.push(TsMarkTask::Type(&inner.type_annotation));
            }
            TSType::JSDocNullableType(inner) => {
                stack.push(TsMarkTask::Type(&inner.type_annotation));
            }
            TSType::JSDocNonNullableType(inner) => {
                stack.push(TsMarkTask::Type(&inner.type_annotation));
            }
            TSType::JSDocUnknownType(_) => {}
            TSType::TSArrayType(arr) => {
                self.0.mark(Node::TSArrayType);
                stack.push(TsMarkTask::Type(&arr.element_type));
            }
            TSType::TSConditionalType(cond) => {
                self.0.mark(Node::TSConditionalType);
                stack.push(TsMarkTask::Type(&cond.check_type));
                stack.push(TsMarkTask::Type(&cond.extends_type));
                stack.push(TsMarkTask::Type(&cond.true_type));
                stack.push(TsMarkTask::Type(&cond.false_type));
            }
            TSType::TSUnionType(union) => {
                self.0.mark(Node::TSUnionType);
                stack.extend(union.types.iter().map(TsMarkTask::Type));
            }
            TSType::TSIntersectionType(inter) => {
                self.0.mark(Node::TSIntersectionType);
                stack.extend(inter.types.iter().map(TsMarkTask::Type));
            }
            TSType::TSTypeOperatorType(op) => {
                self.0.mark(Node::TSTypeOperator);
                stack.push(TsMarkTask::Type(&op.type_annotation));
            }
            TSType::TSIndexedAccessType(idx) => {
                self.0.mark(Node::TSIndexedAccessType);
                stack.push(TsMarkTask::Type(&idx.object_type));
                stack.push(TsMarkTask::Type(&idx.index_type));
            }
            TSType::TSTupleType(_)
            | TSType::TSNamedTupleMember(_)
            | TSType::TSTypeReference(_)
            | TSType::TSLiteralType(_)
            | TSType::TSTypeLiteral(_)
            | TSType::TSInferType(_)
            | TSType::TSTypeQuery(_)
            | TSType::TSImportType(_)
            | TSType::TSFunctionType(_)
            | TSType::TSConstructorType(_)
            | TSType::TSMappedType(_)
            | TSType::TSTemplateLiteralType(_)
            | TSType::TSTypePredicate(_) => self.step_ts_compound_type(ty, stack),
        }
    }

    /// Process tuple, reference, literal, callable, mapped, and predicate `TSType` variants.
    fn step_ts_compound_type<'a>(&mut self, ty: &'a TSType<'a>, stack: &mut Vec<TsMarkTask<'a>>) {
        if let TSType::TSTupleType(tup) = ty {
            self.0.mark(Node::TSTupleType);
            for elem in &tup.element_types {
                self.push_tuple_elem(elem, stack);
            }
        } else if let TSType::TSNamedTupleMember(mem) = ty {
            self.0.mark(Node::TSNamedTupleMember);
            self.0.mark(Node::Identifier);
            self.push_tuple_elem(&mem.element_type, stack);
        } else if let TSType::TSTypeReference(tr) = ty {
            self.0.mark(Node::TSTypeReference);
            self.0.mark_ts_name(&tr.type_name);
            if let Some(args) = tr.type_arguments.as_deref() {
                self.0.mark(Node::TSTypeParameterInstantiation);
                stack.extend(args.params.iter().map(TsMarkTask::Type));
            }
        } else if let TSType::TSLiteralType(lit) = ty {
            self.0.mark(Node::TSLiteralType);
            match &lit.literal {
                TSLiteral::BooleanLiteral(_)
                | TSLiteral::NumericLiteral(_)
                | TSLiteral::BigIntLiteral(_)
                | TSLiteral::StringLiteral(_) => self.0.mark(Node::Literal),
                TSLiteral::TemplateLiteral(tpl) => {
                    self.0.mark(Node::TemplateLiteral);
                    if !tpl.quasis.is_empty() {
                        self.0.mark(Node::TemplateElement);
                    }
                    if !tpl.expressions.is_empty() {
                        self.0.mark_all_nodes();
                    }
                }
                TSLiteral::UnaryExpression(un) => {
                    self.0.mark(Node::UnaryExpression);
                    self.0.mark_simple_expr_or_all(&un.argument);
                }
            }
        } else if let TSType::TSTypeLiteral(lit) = ty {
            self.0.mark(Node::TSTypeLiteral);
            stack.extend(lit.members.iter().map(TsMarkTask::Sig));
        } else if let TSType::TSInferType(inf) = ty {
            self.0.mark(Node::TSInferType);
            self.0.mark(Node::TSTypeParameter);
            self.0.mark(Node::Identifier);
            if let Some(constraint) = &inf.type_parameter.constraint {
                stack.push(TsMarkTask::Type(constraint));
            }
            if let Some(default) = &inf.type_parameter.default {
                stack.push(TsMarkTask::Type(default));
            }
        } else {
            self.step_ts_callable_or_mapped_type(ty, stack);
        }
    }

    /// Process query, import, function, constructor, mapped, template, and predicate `TSType` variants.
    fn step_ts_callable_or_mapped_type<'a>(
        &mut self,
        ty: &'a TSType<'a>,
        stack: &mut Vec<TsMarkTask<'a>>,
    ) {
        if let TSType::TSTypeQuery(query) = ty {
            self.0.mark(Node::TSTypeQuery);
            match &query.expr_name {
                TSTypeQueryExprName::TSImportType(imp) => self.mark_ts_import_type(imp, stack),
                TSTypeQueryExprName::IdentifierReference(_)
                | TSTypeQueryExprName::QualifiedName(_)
                | TSTypeQueryExprName::ThisExpression(_) => {
                    if let Some(name) = query.expr_name.as_ts_type_name() {
                        self.0.mark_ts_name(name);
                    }
                }
            }
            if let Some(args) = query.type_arguments.as_deref() {
                self.0.mark(Node::TSTypeParameterInstantiation);
                stack.extend(args.params.iter().map(TsMarkTask::Type));
            }
        } else if let TSType::TSImportType(imp) = ty {
            self.mark_ts_import_type(imp, stack);
        } else if let TSType::TSFunctionType(ft) = ty {
            self.0.mark(Node::TSFunctionType);
            if let Some(params) = ft.type_parameters.as_deref() {
                self.push_type_params_into(params, stack);
            }
            if let Some(this_p) = ft.this_param.as_deref() {
                self.0.mark(Node::Identifier);
                if let Some(ann) = this_p.type_annotation.as_deref() {
                    self.0.mark(Node::TSTypeAnnotation);
                    stack.push(TsMarkTask::Type(&ann.type_annotation));
                }
            }
            stack.push(TsMarkTask::Params(&ft.params));
            self.0.mark(Node::TSTypeAnnotation);
            stack.push(TsMarkTask::Type(&ft.return_type.type_annotation));
        } else if let TSType::TSConstructorType(ct) = ty {
            self.0.mark(Node::TSConstructorType);
            if let Some(params) = ct.type_parameters.as_deref() {
                self.push_type_params_into(params, stack);
            }
            stack.push(TsMarkTask::Params(&ct.params));
            self.0.mark(Node::TSTypeAnnotation);
            stack.push(TsMarkTask::Type(&ct.return_type.type_annotation));
        } else if let TSType::TSMappedType(mt) = ty {
            self.0.mark(Node::TSMappedType);
            self.0.mark(Node::Identifier);
            stack.push(TsMarkTask::Type(&mt.constraint));
            if let Some(name_ty) = &mt.name_type {
                stack.push(TsMarkTask::Type(name_ty));
            }
            if let Some(val_ty) = &mt.type_annotation {
                stack.push(TsMarkTask::Type(val_ty));
            }
        } else if let TSType::TSTemplateLiteralType(tpl) = ty {
            self.0.mark(Node::TSTemplateLiteralType);
            if !tpl.quasis.is_empty() {
                self.0.mark(Node::TemplateElement);
            }
            stack.extend(tpl.types.iter().map(TsMarkTask::Type));
        } else if let TSType::TSTypePredicate(pred) = ty {
            self.0.mark(Node::TSTypePredicate);
            match &pred.parameter_name {
                TSTypePredicateName::Identifier(_) => self.0.mark(Node::Identifier),
                TSTypePredicateName::This(_) => self.0.mark(Node::TSThisType),
            }
            if let Some(ann) = pred.type_annotation.as_deref() {
                self.0.mark(Node::TSTypeAnnotation);
                stack.push(TsMarkTask::Type(&ann.type_annotation));
            }
        } else {
            // Exhausted compound `TSType` variants.
        }
    }
}
