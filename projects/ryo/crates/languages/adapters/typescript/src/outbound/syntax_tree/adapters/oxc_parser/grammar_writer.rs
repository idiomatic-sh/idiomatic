//! Emit the direct productions and ordered grammar roles of a live node.
use super::schemas;
use super::types::{ExpressionBuffer, GrammarMapping, Invocation, ScriptChild, ScriptSlot};
use crate::domain::fields::types::{ClauseStart, Field, FieldStart, Ordinal, Sharing};
use crate::domain::nodes::types::Node;
use crate::outbound::syntax_tree::interface::Text;
use core::ops::Range;
use oxc_ast::{AstKind, ast, ast::Argument};
use oxc_ast_visit::{Visit, walk};
use oxc_span::{GetSpan as _, Span};
use oxc_syntax::scope::ScopeFlags;

use ryo_language::{FieldCode, walk::concepts::syntax_tree::schema::NodeLookup};
/// File-local child position.
type Id = usize;
/// Stop at each visible production and traverse only transparent wrappers.
#[derive(Default)]
struct ChildReader<'a>(Vec<ScriptChild<'a>>);
/// Enumerate the exact direct children without visiting their subtrees.
pub(super) fn children(kind: AstKind<'_>) -> Vec<ScriptChild<'_>> {
    let mut reader = ChildReader::default();
    if let AstKind::TemplateLiteral(template) = kind {
        let mut expressions = template.expressions.iter();
        for quasi in &template.quasis {
            reader.visit_template_element(quasi);
            if let Some(expr) = expressions.next() {
                reader.visit_expression(expr);
            }
        }
    } else if let AstKind::TSTemplateLiteralType(template) = kind {
        let mut types = template.types.iter();
        for quasi in &template.quasis {
            reader.visit_template_element(quasi);
            if let Some(ty) = types.next() {
                reader.visit_ts_type(ty);
            }
        }
    } else if let AstKind::ArrowFunctionExpression(it) = kind {
        if let Some(params) = &it.type_parameters {
            reader.visit_ts_type_parameter_declaration(params);
        }
        reader.visit_formal_parameters(&it.params);
        if let Some(ty) = &it.return_type {
            reader.visit_ts_type_annotation(ty);
        }
        if let Some(expr) = it.get_expression() {
            reader.visit_expression(expr);
        } else {
            reader.visit_function_body(&it.body);
        }
    } else {
        descend(&mut reader, kind);
    }
    reader.0
}
/// Pair each concrete callback with its native walker. Exhaustive dispatch
/// makes a new parser production a compile error until it has a mapping.
macro_rules! grammar {
    ($($node:ident $visit:ident $walk:ident $ty:ty;)*)=>{
        /// Walk the fields of exactly one production.
        pub(super) fn descend<'a>(visitor:&mut impl Visit<'a>,kind:AstKind<'a>){
            match kind{
                AstKind::Function(it)=>walk::walk_function(visitor,it,ScopeFlags::Function),
                $(AstKind::$node(it)=>walk::$walk(visitor,it),)*
            }
        }
        impl<'a> Visit<'a> for ChildReader<'a>{
            fn visit_function(&mut self,it:&ast::Function<'a>,_flags:ScopeFlags){
                let kind=AstKind::Function(self.alloc(it));
                if let GrammarMapping::Emit(node)=schemas::node_kind(kind){self.0.push(ScriptChild(kind,node));}
            }
            $(fn $visit(&mut self,it:&$ty){
                let kind=AstKind::$node(self.alloc(it));
                match schemas::node_kind(kind) {
                    GrammarMapping::Emit(node)=>self.0.push(ScriptChild(kind,node)),
                    GrammarMapping::Transparent=>walk::$walk(self,it),
                }
            })*
        }
    }
}
grammar! {
    Program visit_program walk_program ast::Program<'a>;
    IdentifierName visit_identifier_name walk_identifier_name ast::IdentifierName<'a>;
    IdentifierReference visit_identifier_reference walk_identifier_reference ast::IdentifierReference<'a>;
    BindingIdentifier visit_binding_identifier walk_binding_identifier ast::BindingIdentifier<'a>;
    LabelIdentifier visit_label_identifier walk_label_identifier ast::LabelIdentifier<'a>;
    ThisExpression visit_this_expression walk_this_expression ast::ThisExpression;
    ArrayExpression visit_array_expression walk_array_expression ast::ArrayExpression<'a>;
    Elision visit_elision walk_elision ast::Elision;
    ObjectExpression visit_object_expression walk_object_expression ast::ObjectExpression<'a>;
    ObjectProperty visit_object_property walk_object_property ast::ObjectProperty<'a>;
    TemplateLiteral visit_template_literal walk_template_literal ast::TemplateLiteral<'a>;
    TaggedTemplateExpression visit_tagged_template_expression walk_tagged_template_expression ast::TaggedTemplateExpression<'a>;
    TemplateElement visit_template_element walk_template_element ast::TemplateElement<'a>;
    ComputedMemberExpression visit_computed_member_expression walk_computed_member_expression ast::ComputedMemberExpression<'a>;
    StaticMemberExpression visit_static_member_expression walk_static_member_expression ast::StaticMemberExpression<'a>;
    PrivateFieldExpression visit_private_field_expression walk_private_field_expression ast::PrivateFieldExpression<'a>;
    CallExpression visit_call_expression walk_call_expression ast::CallExpression<'a>;
    NewExpression visit_new_expression walk_new_expression ast::NewExpression<'a>;
    ImportMeta visit_import_meta walk_import_meta ast::ImportMeta;
    NewTarget visit_new_target walk_new_target ast::NewTarget;
    SpreadElement visit_spread_element walk_spread_element ast::SpreadElement<'a>;
    UpdateExpression visit_update_expression walk_update_expression ast::UpdateExpression<'a>;
    UnaryExpression visit_unary_expression walk_unary_expression ast::UnaryExpression<'a>;
    BinaryExpression visit_binary_expression walk_binary_expression ast::BinaryExpression<'a>;
    PrivateInExpression visit_private_in_expression walk_private_in_expression ast::PrivateInExpression<'a>;
    LogicalExpression visit_logical_expression walk_logical_expression ast::LogicalExpression<'a>;
    ConditionalExpression visit_conditional_expression walk_conditional_expression ast::ConditionalExpression<'a>;
    AssignmentExpression visit_assignment_expression walk_assignment_expression ast::AssignmentExpression<'a>;
    ArrayAssignmentTarget visit_array_assignment_target walk_array_assignment_target ast::ArrayAssignmentTarget<'a>;
    ObjectAssignmentTarget visit_object_assignment_target walk_object_assignment_target ast::ObjectAssignmentTarget<'a>;
    AssignmentTargetRest visit_assignment_target_rest walk_assignment_target_rest ast::AssignmentTargetRest<'a>;
    AssignmentTargetWithDefault visit_assignment_target_with_default walk_assignment_target_with_default ast::AssignmentTargetWithDefault<'a>;
    AssignmentTargetPropertyIdentifier visit_assignment_target_property_identifier walk_assignment_target_property_identifier ast::AssignmentTargetPropertyIdentifier<'a>;
    AssignmentTargetPropertyProperty visit_assignment_target_property_property walk_assignment_target_property_property ast::AssignmentTargetPropertyProperty<'a>;
    SequenceExpression visit_sequence_expression walk_sequence_expression ast::SequenceExpression<'a>;
    Super visit_super walk_super ast::Super;
    AwaitExpression visit_await_expression walk_await_expression ast::AwaitExpression<'a>;
    ChainExpression visit_chain_expression walk_chain_expression ast::ChainExpression<'a>;
    ParenthesizedExpression visit_parenthesized_expression walk_parenthesized_expression ast::ParenthesizedExpression<'a>;
    Directive visit_directive walk_directive ast::Directive<'a>;
    Hashbang visit_hashbang walk_hashbang ast::Hashbang<'a>;
    BlockStatement visit_block_statement walk_block_statement ast::BlockStatement<'a>;
    VariableDeclaration visit_variable_declaration walk_variable_declaration ast::VariableDeclaration<'a>;
    VariableDeclarator visit_variable_declarator walk_variable_declarator ast::VariableDeclarator<'a>;
    EmptyStatement visit_empty_statement walk_empty_statement ast::EmptyStatement;
    ExpressionStatement visit_expression_statement walk_expression_statement ast::ExpressionStatement<'a>;
    IfStatement visit_if_statement walk_if_statement ast::IfStatement<'a>;
    DoWhileStatement visit_do_while_statement walk_do_while_statement ast::DoWhileStatement<'a>;
    WhileStatement visit_while_statement walk_while_statement ast::WhileStatement<'a>;
    ForStatement visit_for_statement walk_for_statement ast::ForStatement<'a>;
    ForInStatement visit_for_in_statement walk_for_in_statement ast::ForInStatement<'a>;
    ForOfStatement visit_for_of_statement walk_for_of_statement ast::ForOfStatement<'a>;
    ContinueStatement visit_continue_statement walk_continue_statement ast::ContinueStatement<'a>;
    BreakStatement visit_break_statement walk_break_statement ast::BreakStatement<'a>;
    ReturnStatement visit_return_statement walk_return_statement ast::ReturnStatement<'a>;
    WithStatement visit_with_statement walk_with_statement ast::WithStatement<'a>;
    SwitchStatement visit_switch_statement walk_switch_statement ast::SwitchStatement<'a>;
    SwitchCase visit_switch_case walk_switch_case ast::SwitchCase<'a>;
    LabeledStatement visit_labeled_statement walk_labeled_statement ast::LabeledStatement<'a>;
    ThrowStatement visit_throw_statement walk_throw_statement ast::ThrowStatement<'a>;
    TryStatement visit_try_statement walk_try_statement ast::TryStatement<'a>;
    CatchClause visit_catch_clause walk_catch_clause ast::CatchClause<'a>;
    CatchParameter visit_catch_parameter walk_catch_parameter ast::CatchParameter<'a>;
    DebuggerStatement visit_debugger_statement walk_debugger_statement ast::DebuggerStatement;
    AssignmentPattern visit_assignment_pattern walk_assignment_pattern ast::AssignmentPattern<'a>;
    ObjectPattern visit_object_pattern walk_object_pattern ast::ObjectPattern<'a>;
    BindingProperty visit_binding_property walk_binding_property ast::BindingProperty<'a>;
    ArrayPattern visit_array_pattern walk_array_pattern ast::ArrayPattern<'a>;
    BindingRestElement visit_binding_rest_element walk_binding_rest_element ast::BindingRestElement<'a>;
    FormalParameters visit_formal_parameters walk_formal_parameters ast::FormalParameters<'a>;
    FormalParameter visit_formal_parameter walk_formal_parameter ast::FormalParameter<'a>;
    FormalParameterRest visit_formal_parameter_rest walk_formal_parameter_rest ast::FormalParameterRest<'a>;
    FunctionBody visit_function_body walk_function_body ast::FunctionBody<'a>;
    ArrowFunctionExpression visit_arrow_function_expression walk_arrow_function_expression ast::ArrowFunctionExpression<'a>;
    YieldExpression visit_yield_expression walk_yield_expression ast::YieldExpression<'a>;
    Class visit_class walk_class ast::Class<'a>;
    ClassBody visit_class_body walk_class_body ast::ClassBody<'a>;
    MethodDefinition visit_method_definition walk_method_definition ast::MethodDefinition<'a>;
    PropertyDefinition visit_property_definition walk_property_definition ast::PropertyDefinition<'a>;
    PrivateIdentifier visit_private_identifier walk_private_identifier ast::PrivateIdentifier<'a>;
    StaticBlock visit_static_block walk_static_block ast::StaticBlock<'a>;
    AccessorProperty visit_accessor_property walk_accessor_property ast::AccessorProperty<'a>;
    ImportExpression visit_import_expression walk_import_expression ast::ImportExpression<'a>;
    ImportDeclaration visit_import_declaration walk_import_declaration ast::ImportDeclaration<'a>;
    ImportSpecifier visit_import_specifier walk_import_specifier ast::ImportSpecifier<'a>;
    ImportDefaultSpecifier visit_import_default_specifier walk_import_default_specifier ast::ImportDefaultSpecifier<'a>;
    ImportNamespaceSpecifier visit_import_namespace_specifier walk_import_namespace_specifier ast::ImportNamespaceSpecifier<'a>;
    WithClause visit_with_clause walk_with_clause ast::WithClause<'a>;
    ImportAttribute visit_import_attribute walk_import_attribute ast::ImportAttribute<'a>;
    ExportNamedDeclaration visit_export_named_declaration walk_export_named_declaration ast::ExportNamedDeclaration<'a>;
    ExportDefaultDeclaration visit_export_default_declaration walk_export_default_declaration ast::ExportDefaultDeclaration<'a>;
    ExportAllDeclaration visit_export_all_declaration walk_export_all_declaration ast::ExportAllDeclaration<'a>;
    ExportSpecifier visit_export_specifier walk_export_specifier ast::ExportSpecifier<'a>;
    V8IntrinsicExpression visit_v8_intrinsic_expression walk_v8_intrinsic_expression ast::V8IntrinsicExpression<'a>;
    BooleanLiteral visit_boolean_literal walk_boolean_literal ast::BooleanLiteral;
    NullLiteral visit_null_literal walk_null_literal ast::NullLiteral;
    NumericLiteral visit_numeric_literal walk_numeric_literal ast::NumericLiteral<'a>;
    StringLiteral visit_string_literal walk_string_literal ast::StringLiteral<'a>;
    BigIntLiteral visit_big_int_literal walk_big_int_literal ast::BigIntLiteral<'a>;
    RegExpLiteral visit_reg_exp_literal walk_reg_exp_literal ast::RegExpLiteral<'a>;
    JSXElement visit_jsx_element walk_jsx_element ast::JSXElement<'a>;
    JSXOpeningElement visit_jsx_opening_element walk_jsx_opening_element ast::JSXOpeningElement<'a>;
    JSXClosingElement visit_jsx_closing_element walk_jsx_closing_element ast::JSXClosingElement<'a>;
    JSXFragment visit_jsx_fragment walk_jsx_fragment ast::JSXFragment<'a>;
    JSXOpeningFragment visit_jsx_opening_fragment walk_jsx_opening_fragment ast::JSXOpeningFragment;
    JSXClosingFragment visit_jsx_closing_fragment walk_jsx_closing_fragment ast::JSXClosingFragment;
    JSXNamespacedName visit_jsx_namespaced_name walk_jsx_namespaced_name ast::JSXNamespacedName<'a>;
    JSXMemberExpression visit_jsx_member_expression walk_jsx_member_expression ast::JSXMemberExpression<'a>;
    JSXExpressionContainer visit_jsx_expression_container walk_jsx_expression_container ast::JSXExpressionContainer<'a>;
    JSXEmptyExpression visit_jsx_empty_expression walk_jsx_empty_expression ast::JSXEmptyExpression;
    JSXAttribute visit_jsx_attribute walk_jsx_attribute ast::JSXAttribute<'a>;
    JSXSpreadAttribute visit_jsx_spread_attribute walk_jsx_spread_attribute ast::JSXSpreadAttribute<'a>;
    JSXIdentifier visit_jsx_identifier walk_jsx_identifier ast::JSXIdentifier<'a>;
    JSXSpreadChild visit_jsx_spread_child walk_jsx_spread_child ast::JSXSpreadChild<'a>;
    JSXText visit_jsx_text walk_jsx_text ast::JSXText<'a>;
    TSThisParameter visit_ts_this_parameter walk_ts_this_parameter ast::TSThisParameter<'a>;
    TSEnumDeclaration visit_ts_enum_declaration walk_ts_enum_declaration ast::TSEnumDeclaration<'a>;
    TSEnumBody visit_ts_enum_body walk_ts_enum_body ast::TSEnumBody<'a>;
    TSEnumMember visit_ts_enum_member walk_ts_enum_member ast::TSEnumMember<'a>;
    TSTypeAnnotation visit_ts_type_annotation walk_ts_type_annotation ast::TSTypeAnnotation<'a>;
    TSLiteralType visit_ts_literal_type walk_ts_literal_type ast::TSLiteralType<'a>;
    TSConditionalType visit_ts_conditional_type walk_ts_conditional_type ast::TSConditionalType<'a>;
    TSUnionType visit_ts_union_type walk_ts_union_type ast::TSUnionType<'a>;
    TSIntersectionType visit_ts_intersection_type walk_ts_intersection_type ast::TSIntersectionType<'a>;
    TSParenthesizedType visit_ts_parenthesized_type walk_ts_parenthesized_type ast::TSParenthesizedType<'a>;
    TSTypeOperator visit_ts_type_operator walk_ts_type_operator ast::TSTypeOperator<'a>;
    TSArrayType visit_ts_array_type walk_ts_array_type ast::TSArrayType<'a>;
    TSIndexedAccessType visit_ts_indexed_access_type walk_ts_indexed_access_type ast::TSIndexedAccessType<'a>;
    TSTupleType visit_ts_tuple_type walk_ts_tuple_type ast::TSTupleType<'a>;
    TSNamedTupleMember visit_ts_named_tuple_member walk_ts_named_tuple_member ast::TSNamedTupleMember<'a>;
    TSOptionalType visit_ts_optional_type walk_ts_optional_type ast::TSOptionalType<'a>;
    TSRestType visit_ts_rest_type walk_ts_rest_type ast::TSRestType<'a>;
    TSAnyKeyword visit_ts_any_keyword walk_ts_any_keyword ast::TSAnyKeyword;
    TSStringKeyword visit_ts_string_keyword walk_ts_string_keyword ast::TSStringKeyword;
    TSBooleanKeyword visit_ts_boolean_keyword walk_ts_boolean_keyword ast::TSBooleanKeyword;
    TSNumberKeyword visit_ts_number_keyword walk_ts_number_keyword ast::TSNumberKeyword;
    TSNeverKeyword visit_ts_never_keyword walk_ts_never_keyword ast::TSNeverKeyword;
    TSIntrinsicKeyword visit_ts_intrinsic_keyword walk_ts_intrinsic_keyword ast::TSIntrinsicKeyword;
    TSUnknownKeyword visit_ts_unknown_keyword walk_ts_unknown_keyword ast::TSUnknownKeyword;
    TSNullKeyword visit_ts_null_keyword walk_ts_null_keyword ast::TSNullKeyword;
    TSUndefinedKeyword visit_ts_undefined_keyword walk_ts_undefined_keyword ast::TSUndefinedKeyword;
    TSVoidKeyword visit_ts_void_keyword walk_ts_void_keyword ast::TSVoidKeyword;
    TSSymbolKeyword visit_ts_symbol_keyword walk_ts_symbol_keyword ast::TSSymbolKeyword;
    TSThisType visit_ts_this_type walk_ts_this_type ast::TSThisType;
    TSObjectKeyword visit_ts_object_keyword walk_ts_object_keyword ast::TSObjectKeyword;
    TSBigIntKeyword visit_ts_big_int_keyword walk_ts_big_int_keyword ast::TSBigIntKeyword;
    TSTypeReference visit_ts_type_reference walk_ts_type_reference ast::TSTypeReference<'a>;
    TSQualifiedName visit_ts_qualified_name walk_ts_qualified_name ast::TSQualifiedName<'a>;
    TSTypeParameterInstantiation visit_ts_type_parameter_instantiation walk_ts_type_parameter_instantiation ast::TSTypeParameterInstantiation<'a>;
    TSTypeParameter visit_ts_type_parameter walk_ts_type_parameter ast::TSTypeParameter<'a>;
    TSTypeParameterDeclaration visit_ts_type_parameter_declaration walk_ts_type_parameter_declaration ast::TSTypeParameterDeclaration<'a>;
    TSTypeAliasDeclaration visit_ts_type_alias_declaration walk_ts_type_alias_declaration ast::TSTypeAliasDeclaration<'a>;
    TSClassImplements visit_ts_class_implements walk_ts_class_implements ast::TSClassImplements<'a>;
    TSInterfaceDeclaration visit_ts_interface_declaration walk_ts_interface_declaration ast::TSInterfaceDeclaration<'a>;
    TSInterfaceBody visit_ts_interface_body walk_ts_interface_body ast::TSInterfaceBody<'a>;
    TSPropertySignature visit_ts_property_signature walk_ts_property_signature ast::TSPropertySignature<'a>;
    TSIndexSignature visit_ts_index_signature walk_ts_index_signature ast::TSIndexSignature<'a>;
    TSCallSignatureDeclaration visit_ts_call_signature_declaration walk_ts_call_signature_declaration ast::TSCallSignatureDeclaration<'a>;
    TSMethodSignature visit_ts_method_signature walk_ts_method_signature ast::TSMethodSignature<'a>;
    TSConstructSignatureDeclaration visit_ts_construct_signature_declaration walk_ts_construct_signature_declaration ast::TSConstructSignatureDeclaration<'a>;
    TSIndexSignatureName visit_ts_index_signature_name walk_ts_index_signature_name ast::TSIndexSignatureName<'a>;
    TSInterfaceHeritage visit_ts_interface_heritage walk_ts_interface_heritage ast::TSInterfaceHeritage<'a>;
    TSTypePredicate visit_ts_type_predicate walk_ts_type_predicate ast::TSTypePredicate<'a>;
    TSModuleDeclaration visit_ts_module_declaration walk_ts_module_declaration ast::TSModuleDeclaration<'a>;
    TSGlobalDeclaration visit_ts_global_declaration walk_ts_global_declaration ast::TSGlobalDeclaration<'a>;
    TSModuleBlock visit_ts_module_block walk_ts_module_block ast::TSModuleBlock<'a>;
    TSTypeLiteral visit_ts_type_literal walk_ts_type_literal ast::TSTypeLiteral<'a>;
    TSInferType visit_ts_infer_type walk_ts_infer_type ast::TSInferType<'a>;
    TSTypeQuery visit_ts_type_query walk_ts_type_query ast::TSTypeQuery<'a>;
    TSImportType visit_ts_import_type walk_ts_import_type ast::TSImportType<'a>;
    TSImportTypeQualifiedName visit_ts_import_type_qualified_name walk_ts_import_type_qualified_name ast::TSImportTypeQualifiedName<'a>;
    TSFunctionType visit_ts_function_type walk_ts_function_type ast::TSFunctionType<'a>;
    TSConstructorType visit_ts_constructor_type walk_ts_constructor_type ast::TSConstructorType<'a>;
    TSMappedType visit_ts_mapped_type walk_ts_mapped_type ast::TSMappedType<'a>;
    TSTemplateLiteralType visit_ts_template_literal_type walk_ts_template_literal_type ast::TSTemplateLiteralType<'a>;
    TSAsExpression visit_ts_as_expression walk_ts_as_expression ast::TSAsExpression<'a>;
    TSSatisfiesExpression visit_ts_satisfies_expression walk_ts_satisfies_expression ast::TSSatisfiesExpression<'a>;
    TSTypeAssertion visit_ts_type_assertion walk_ts_type_assertion ast::TSTypeAssertion<'a>;
    TSImportEqualsDeclaration visit_ts_import_equals_declaration walk_ts_import_equals_declaration ast::TSImportEqualsDeclaration<'a>;
    TSExternalModuleReference visit_ts_external_module_reference walk_ts_external_module_reference ast::TSExternalModuleReference<'a>;
    TSNonNullExpression visit_ts_non_null_expression walk_ts_non_null_expression ast::TSNonNullExpression<'a>;
    Decorator visit_decorator walk_decorator ast::Decorator<'a>;
    TSExportAssignment visit_ts_export_assignment walk_ts_export_assignment ast::TSExportAssignment<'a>;
    TSNamespaceExportDeclaration visit_ts_namespace_export_declaration walk_ts_namespace_export_declaration ast::TSNamespaceExportDeclaration<'a>;
    TSInstantiationExpression visit_ts_instantiation_expression walk_ts_instantiation_expression ast::TSInstantiationExpression<'a>;
    JSDocNullableType visit_js_doc_nullable_type walk_js_doc_nullable_type ast::JSDocNullableType<'a>;
    JSDocNonNullableType visit_js_doc_non_nullable_type walk_js_doc_non_nullable_type ast::JSDocNonNullableType<'a>;
    JSDocUnknownType visit_js_doc_unknown_type walk_js_doc_unknown_type ast::JSDocUnknownType;
}
/// Property order.
#[derive(PartialEq, Eq)]
enum MemberPhase {
    /// First member.
    Initial,
    /// Assignment default visited.
    Defaulted,
}
/// Position in the parent.
pub(super) struct Frame {
    /// Holder.
    node: Node,
    /// Grammar clauses.
    clauses: [ClauseStart; 3],
    /// Shorthand name.
    shared: Sharing,
    /// Shorthand value.
    defaulted: MemberPhase,
    /// Positional child.
    placed: Placed,
}
/// Byte coordinate.
type Boundary = u32;
/// Positional index.
type Placed = usize;
impl Frame {
    /// Open an ordered child group.
    pub(super) fn new(node: Node, native: AstKind<'_>) -> Self {
        Self {
            node,
            clauses: field_starts(native),
            shared: if matches!(native,AstKind::ExportSpecifier(it) if it.local.span().start==it.exported.span().start)
            {
                Sharing::Shared
            } else {
                Sharing::Apart
            },
            defaulted: MemberPhase::Initial,
            placed: 0,
        }
    }
    /// Advance one field.
    pub(super) fn position(&self) -> Ordinal {
        Ordinal(self.placed)
    }
    /// Advance the positional grammar independently of subscriptions.
    pub(super) fn role(&mut self, child: Node, start: Boundary, positional: Field) -> Field {
        let holder = self.node;
        if child == Node::Decorator {
            return Field::Decorators;
        }
        if child == Node::TSTypeAnnotation {
            return if matches!(
                holder,
                Node::FunctionDeclaration
                    | Node::FunctionExpression
                    | Node::ArrowFunctionExpression
                    | Node::TSDeclareFunction
                    | Node::TSEmptyBodyFunctionExpression
                    | Node::TSCallSignatureDeclaration
                    | Node::TSConstructSignatureDeclaration
                    | Node::TSFunctionType
                    | Node::TSConstructorType
                    | Node::TSMethodSignature
            ) {
                Field::ReturnType
            } else {
                Field::TypeAnnotation
            };
        }
        if child == Node::TSTypeParameterDeclaration {
            return Field::TypeParameters;
        }
        if child == Node::TSTypeParameterInstantiation {
            return if matches!(holder, Node::ClassDeclaration | Node::ClassExpression) {
                Field::SuperTypeArguments
            } else {
                Field::TypeArguments
            };
        }
        let at = self.placed;
        self.placed += 1;
        if positional != Field::None {
            return positional;
        }
        self.compound(child, start, at)
    }
    /// Last clause starting no later than the current child.
    fn clause(&self, start: Boundary, initial: Field) -> Field {
        self.clauses
            .iter()
            .rev()
            .find_map(|clause| match clause {
                ClauseStart::At(it) if u32::from(it.start) <= start => Some(it.field),
                ClauseStart::Omitted | ClauseStart::At(_) => None,
            })
            .unwrap_or(initial)
    }
    /// Roles determined by both the holder and its child.
    fn compound(&mut self, child: Node, start: Boundary, at: Placed) -> Field {
        let holder = self.node;
        match (holder, child) {
            (Node::CallExpression | Node::NewExpression, _) => {
                if at == 0 {
                    Field::Callee
                } else {
                    Field::Arguments
                }
            }
            (Node::TemplateLiteral | Node::TSTemplateLiteralType, Node::TemplateElement) => {
                Field::Quasis
            }
            (Node::TemplateLiteral, _) => Field::Expressions,
            (Node::TSTemplateLiteralType, _) => Field::Types,
            (Node::SwitchStatement, Node::SwitchCase) => Field::Cases,
            (Node::SwitchStatement, _) => Field::Discriminant,
            (Node::SwitchCase, _) => self.clause(start, Field::Test),
            (
                Node::ImportDeclaration | Node::ExportNamedDeclaration | Node::ExportAllDeclaration,
                Node::ImportAttribute,
            ) => Field::Attributes,
            (Node::ImportDeclaration, Node::Literal) => Field::Source,
            (Node::ImportDeclaration, _)
            | (Node::ExportNamedDeclaration, Node::ExportSpecifier) => Field::Specifiers,
            (Node::ExportNamedDeclaration, _) => self.clause(start, Field::Declaration),
            (Node::ExportAllDeclaration, _) => self.clause(start, Field::Exported),
            (Node::ExportSpecifier, _) => {
                if (at == 0) == (self.shared == Sharing::Shared) {
                    Field::Exported
                } else {
                    Field::Local
                }
            }
            (Node::Property, Node::AssignmentPattern) => {
                self.defaulted = MemberPhase::Defaulted;
                Field::Value
            }
            (Node::Property, _) if self.defaulted == MemberPhase::Defaulted => Field::Key,
            (Node::Property | Node::MethodDefinition | Node::TSAbstractMethodDefinition, _) => {
                if at == 0 { Field::Key } else { Field::Value }
            }
            (
                Node::FunctionDeclaration
                | Node::FunctionExpression
                | Node::TSDeclareFunction
                | Node::TSEmptyBodyFunctionExpression
                | Node::CatchClause,
                Node::BlockStatement,
            )
            | (Node::ClassDeclaration | Node::ClassExpression, Node::ClassBody)
            | (Node::TSModuleDeclaration, Node::TSModuleBlock)
            | (Node::TSEnumDeclaration, Node::TSEnumBody)
            | (Node::TSInterfaceDeclaration, Node::TSInterfaceBody) => Field::Body,
            (Node::TSInterfaceDeclaration, Node::TSInterfaceHeritage) => Field::Extends,
            (
                Node::TSModuleDeclaration | Node::TSEnumDeclaration | Node::TSInterfaceDeclaration,
                _,
            ) => Field::Id,
            (Node::CatchClause, _) => Field::Param,
            (Node::TryStatement, Node::CatchClause) => Field::Handler,
            (Node::TryStatement, _) => {
                if at == 0 {
                    Field::Block
                } else {
                    Field::Finalizer
                }
            }
            (Node::ForStatement, _) => self.clause(start, Field::Init),
            (Node::ArrowFunctionExpression, _) => self.clause(start, Field::Params),
            (Node::ClassDeclaration | Node::ClassExpression, Node::TSClassImplements) => {
                Field::Implements
            }
            (
                Node::ClassDeclaration
                | Node::ClassExpression
                | Node::FunctionDeclaration
                | Node::FunctionExpression
                | Node::TSDeclareFunction
                | Node::TSEmptyBodyFunctionExpression,
                _,
            ) => self.clause(start, Field::Id),
            (Node::TSTypeParameter, _) => self.clause(start, Field::Name),
            (Node::TSMethodSignature | Node::TSMappedType, _) => self.clause(start, Field::Key),
            (Node::TSImportType, Node::ObjectExpression) => Field::Options,
            (Node::TSImportType, _) => self.clause(start, Field::Source),
            (Node::JSXElement, Node::JSXOpeningElement) => Field::OpeningElement,
            (Node::JSXElement, Node::JSXClosingElement) => Field::ClosingElement,
            (Node::JSXFragment, Node::JSXOpeningFragment) => Field::OpeningFragment,
            (Node::JSXFragment, Node::JSXClosingFragment) => Field::ClosingFragment,
            (Node::JSXElement | Node::JSXFragment, _) => Field::Children,
            _ => Field::None,
        }
    }
}
/// Boundaries of optional clauses.
pub(super) fn field_starts(kind: AstKind<'_>) -> [ClauseStart; 3] {
    let mut starts = [ClauseStart::Omitted; 3];
    let start = |field, span: Span| {
        ClauseStart::At(FieldStart {
            field,
            start: span.start.into(),
        })
    };
    if let AstKind::Function(it) = kind {
        starts[0] = start(Field::Params, it.params.span);
    } else if let AstKind::TSMethodSignature(it) = kind {
        starts[0] = start(Field::Params, it.params.span);
    } else if let AstKind::ArrowFunctionExpression(it) = kind {
        starts[0] = start(Field::Body, it.body.span);
    } else if let AstKind::Class(it) = kind {
        starts[0] = it
            .super_class
            .as_ref()
            .map_or(ClauseStart::Omitted, |expr| {
                start(Field::SuperClass, expr.span())
            });
    } else if let AstKind::SwitchCase(it) = kind {
        starts[0] = it.consequent.first().map_or(ClauseStart::Omitted, |stmt| {
            start(Field::Consequent, stmt.span())
        });
    } else if let AstKind::ForStatement(it) = kind {
        starts[0] = it
            .test
            .as_ref()
            .map_or(ClauseStart::Omitted, |expr| start(Field::Test, expr.span()));
        starts[1] = it.update.as_ref().map_or(ClauseStart::Omitted, |expr| {
            start(Field::Update, expr.span())
        });
        starts[2] = start(Field::Body, it.body.span());
    } else if let AstKind::ExportNamedDeclaration(it) = kind {
        starts[0] = it.source.as_ref().map_or(ClauseStart::Omitted, |source| {
            start(Field::Source, source.span)
        });
    } else if let AstKind::ExportAllDeclaration(it) = kind {
        starts[0] = start(Field::Source, it.source.span);
    } else if let AstKind::TSImportType(it) = kind {
        starts[0] = it.qualifier.as_ref().map_or(ClauseStart::Omitted, |name| {
            start(Field::Qualifier, name.span())
        });
    } else if let AstKind::TSTypeParameter(it) = kind {
        starts[0] = it.constraint.as_ref().map_or(ClauseStart::Omitted, |ty| {
            start(Field::Constraint, ty.span())
        });
        starts[1] = it
            .default
            .as_ref()
            .map_or(ClauseStart::Omitted, |ty| start(Field::Default, ty.span()));
    } else if let AstKind::TSMappedType(it) = kind {
        starts[0] = start(Field::Constraint, it.constraint.span());
        starts[1] = it
            .name_type
            .as_ref()
            .map_or(ClauseStart::Omitted, |ty| start(Field::NameType, ty.span()));
        starts[2] = it
            .type_annotation
            .as_ref()
            .map_or(ClauseStart::Omitted, |ty| {
                start(Field::TypeAnnotation, ty.span())
            });
    } else {
        return [ClauseStart::Omitted; 3];
    }
    starts
}
impl<'a> Invocation<'a> {
    /// Range of indices bearing this role.
    pub(super) fn range(&self, field: FieldCode) -> Range<Id> {
        let first = if matches!(self.types, NodeLookup::Found(_)) {
            2
        } else {
            1
        };
        if field == Field::Callee.into() {
            0..1
        } else if field == Field::TypeArguments.into() {
            1..first
        } else if field == Field::Arguments.into() {
            first..first + self.arguments.len()
        } else {
            0..0
        }
    }
    /// Obtain one live production by its slot.
    pub(super) fn slot(&self, index: Id) -> NodeLookup<ScriptSlot<'a>> {
        if index == 0 {
            return NodeLookup::Found(ScriptSlot {
                native: AstKind::from_expression(self.callee.without_parentheses()),
                field: Field::Callee.into(),
            });
        }
        if index == 1
            && let NodeLookup::Found(types) = self.types
        {
            return NodeLookup::Found(ScriptSlot {
                native: AstKind::TSTypeParameterInstantiation(types),
                field: Field::TypeArguments.into(),
            });
        }
        let start = self.range(Field::Arguments.into()).start;
        self.arguments
            .get(index - start)
            .map_or(NodeLookup::Missing, |arg| {
                let kind = if let Argument::SpreadElement(it) = arg {
                    AstKind::SpreadElement(it)
                } else {
                    AstKind::from_expression(arg.to_expression().without_parentheses())
                };
                NodeLookup::Found(ScriptSlot {
                    native: kind,
                    field: Field::Arguments.into(),
                })
            })
    }
}
/// Recognize grammar layouts with direct indexed access.
pub(super) fn invocation(kind: AstKind<'_>) -> NodeLookup<Invocation<'_>> {
    let (callee, types, arguments) = if let AstKind::CallExpression(it) = kind {
        (&it.callee, &it.type_arguments, &it.arguments)
    } else if let AstKind::NewExpression(it) = kind {
        (&it.callee, &it.type_arguments, &it.arguments)
    } else {
        return NodeLookup::Missing;
    };
    NodeLookup::Found(Invocation {
        callee,
        types: types
            .as_deref()
            .map_or(NodeLookup::Missing, NodeLookup::Found),
        arguments,
    })
}
/// Encode the open and close events of a live production.
pub(super) struct ExpressionWriter<'a>(&'a mut ExpressionBuffer, Text<'a>);
impl<'a> From<(&'a mut ExpressionBuffer, Text<'a>)> for ExpressionWriter<'a> {
    fn from((shape, source): (&'a mut ExpressionBuffer, Text<'a>)) -> Self {
        Self(shape, source)
    }
}
impl<'a> Visit<'a> for ExpressionWriter<'_> {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        schemas::encode(&mut self.0.0, self.1, kind);
    }
    fn leave_node(&mut self, _: AstKind<'a>) {
        self.0.0.push(')');
    }
}
/// Writer chosen for the lifetime of the shape buffer.
pub(super) trait ExpressionTraversal {
    /// Grammar events in parser order.
    type Writer<'a>: From<(&'a mut ExpressionBuffer, Text<'a>)> + for<'ast> Visit<'ast>;
}
