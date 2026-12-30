//! Direct O(k) `ESTree` child enumeration entrypoints over plain `ChildCollector` buffers.

use super::super::types::{
    ChildCollector, ChildSink, DecoratorPlacement, FieldFilter, InterestFilter, InterestTable,
    MetaKind, OptionalKind, OxcKind, OxcNode, ParentContext, WalkFrame,
};
use super::{child_emit, child_stmt, js_children, jsx_children, ts_decl_children};
use crate::domain::fields::types::Field;
use oxc_ast::AstKind;
use oxc_ast::ast::{BindingPattern, TSTypeAnnotation};
use oxc_span::GetSpan as _;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{FieldCode, Flag, Offset};

/// Convert a `BindingPattern` to its direct `AstKind`.
pub(in super::super) fn binding_kind<'ast>(pattern: &'ast BindingPattern<'ast>) -> AstKind<'ast> {
    child_stmt::binding_kind(pattern)
}

/// Push direct `ESTree` children of any `OxcNode` in O(k) source order with zero shadow tree.
pub(in super::super) fn push_children<'ast>(
    node: OxcNode<'ast>,
    len: Offset,
    out: &mut Vec<OxcNode<'ast>>,
) {
    let mut collector = ChildCollector {
        out: ChildSink::Nodes(out),
        interest: InterestFilter::All,
        wanted: FieldFilter::All,
        parent_ctx: child_emit::parent_context_of(node),
        sib_edges: SiblingEdges::Both,
    };
    visit_children_collector(&mut collector, node, len);
}

/// Push direct `ESTree` children of `node` matching `wanted`.
pub(in super::super) fn push_field_children<'ast>(
    node: OxcNode<'ast>,
    wanted: FieldCode,
    len: Offset,
    out: &mut Vec<OxcNode<'ast>>,
) {
    let mut collector = ChildCollector {
        out: ChildSink::Nodes(out),
        interest: InterestFilter::All,
        wanted: FieldFilter::Only(wanted),
        parent_ctx: child_emit::parent_context_of(node),
        sib_edges: SiblingEdges::Both,
    };
    visit_children_collector(&mut collector, node, len);
}

/// Push filtered direct children of `node` onto `frames` in reverse LIFO order.
#[inline]
pub(in super::super) fn push_walk_frames<'ast>(
    node: OxcNode<'ast>,
    len: Offset,
    table: &InterestTable,
    frames: &mut Vec<WalkFrame<'ast>>,
) {
    let base = frames.len();
    let mut collector = ChildCollector {
        out: ChildSink::Frames(frames),
        interest: InterestFilter::Table(table),
        wanted: FieldFilter::All,
        parent_ctx: child_emit::parent_context_of(node),
        sib_edges: SiblingEdges::Both,
    };
    visit_children_collector(&mut collector, node, len);
    if let Some(pushed) = frames.get_mut(base..) {
        pushed.reverse();
    }
}

/// Exhaustive `oxc_ast::AstKind` dispatch table so any upstream variant addition fails compilation.
macro_rules! dispatch_ast_children {
    ($self:expr, $kind:expr, $len:expr) => {
        match $kind {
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
            | AstKind::ForOfStatement(_) => {
                let handled = push_stmt_ast_children($self, $kind, $len);
                debug_assert_eq!(handled, Flag::Raised, "statement variant must be handled");
            }
            AstKind::ContinueStatement(_)
            | AstKind::BreakStatement(_)
            | AstKind::ReturnStatement(_)
            | AstKind::WithStatement(_)
            | AstKind::SwitchStatement(_)
            | AstKind::SwitchCase(_)
            | AstKind::LabeledStatement(_)
            | AstKind::ThrowStatement(_)
            | AstKind::TryStatement(_)
            | AstKind::CatchClause(_) => {
                let handled = push_jump_stmt_ast_children($self, $kind, $len);
                debug_assert_eq!(
                    handled,
                    Flag::Raised,
                    "jump statement variant must be handled"
                );
            }
            AstKind::ArrayExpression(_)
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
            | AstKind::NewTarget(_) => {
                let handled = push_expr_ast_children($self, $kind, $len);
                debug_assert_eq!(handled, Flag::Raised, "expression variant must be handled");
            }
            AstKind::SpreadElement(_)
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
            | AstKind::ArrowFunctionExpression(_) => {
                let handled = push_op_expr_ast_children($self, $kind, $len);
                debug_assert_eq!(
                    handled,
                    Flag::Raised,
                    "operator expression variant must be handled"
                );
            }
            AstKind::VariableDeclaration(_)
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
            | AstKind::JSXSpreadChild(_) => {
                let handled = push_decl_and_jsx_ast_children($self, $kind, $len);
                debug_assert_eq!(handled, Flag::Raised, "decl/jsx variant must be handled");
            }
            AstKind::TSTypeAnnotation(_)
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
            | AstKind::TSThisParameter(_)
            | AstKind::TSIndexSignatureName(_)
            | AstKind::TSPropertySignature(_)
            | AstKind::TSIndexSignature(_)
            | AstKind::TSCallSignatureDeclaration(_)
            | AstKind::TSMethodSignature(_)
            | AstKind::TSConstructSignatureDeclaration(_)
            | AstKind::TSFunctionType(_)
            | AstKind::TSConstructorType(_)
            | AstKind::TSEnumDeclaration(_)
            | AstKind::TSEnumBody(_)
            | AstKind::TSEnumMember(_)
            | AstKind::TSTypeAliasDeclaration(_)
            | AstKind::TSClassImplements(_)
            | AstKind::TSInterfaceDeclaration(_)
            | AstKind::TSInterfaceBody(_)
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
            | AstKind::TSInstantiationExpression(_) => {
                let handled = ts_decl_children::push_ts_decl_children($kind, $len, $self);
                debug_assert_eq!(handled, Flag::Raised, "ts variant must be handled");
            }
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
            | AstKind::CatchParameter(_)
            | AstKind::DebuggerStatement(_)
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

/// Dispatch statement and control-flow `AstKind` children; returns `Flag::Raised` if handled.
pub(super) fn push_stmt_ast_children<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    kind: AstKind<'ast>,
    len: Offset,
) -> Flag {
    if let AstKind::Program(it) = kind {
        child_stmt::push_body_stmts(out, &it.directives, &it.body, len);
    } else if let AstKind::Directive(it) = kind {
        child_emit::push_native(
            out,
            AstKind::StringLiteral(&it.expression),
            Field::Expression,
            len,
        );
    } else if let AstKind::BlockStatement(it) = kind {
        child_stmt::push_body_stmts(out, &[], &it.body, len);
    } else if let AstKind::FunctionBody(it) = kind {
        child_stmt::push_body_stmts(out, &it.directives, &it.statements, len);
    } else if let AstKind::StaticBlock(it) = kind {
        child_stmt::push_body_stmts(out, &[], &it.body, len);
    } else if let AstKind::ExpressionStatement(it) = kind {
        child_emit::push_expr(out, &it.expression, Field::Expression, len);
    } else if let AstKind::IfStatement(it) = kind {
        child_emit::push_expr(out, &it.test, Field::Test, len);
        child_stmt::push_stmt(out, &it.consequent, Field::Consequent, len);
        if let Some(alt) = it.alternate.as_ref() {
            child_stmt::push_stmt(out, alt, Field::Alternate, len);
        }
    } else if let AstKind::DoWhileStatement(it) = kind {
        child_stmt::push_stmt(out, &it.body, Field::Body, len);
        child_emit::push_expr(out, &it.test, Field::Test, len);
    } else if let AstKind::WhileStatement(it) = kind {
        child_emit::push_expr(out, &it.test, Field::Test, len);
        child_stmt::push_stmt(out, &it.body, Field::Body, len);
    } else if let AstKind::ForStatement(it) = kind {
        js_children::push_for_stmt(out, it, len);
    } else if let AstKind::ForInStatement(it) = kind {
        js_children::push_for_left(out, &it.left, len);
        child_emit::push_expr(out, &it.right, Field::Right, len);
        child_stmt::push_stmt(out, &it.body, Field::Body, len);
    } else if let AstKind::ForOfStatement(it) = kind {
        js_children::push_for_left(out, &it.left, len);
        child_emit::push_expr(out, &it.right, Field::Right, len);
        child_stmt::push_stmt(out, &it.body, Field::Body, len);
    } else {
        return Flag::Lowered;
    }
    Flag::Raised
}

/// Dispatch jump, switch, label, and try/catch statement `AstKind` children.
pub(super) fn push_jump_stmt_ast_children<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    kind: AstKind<'ast>,
    len: Offset,
) -> Flag {
    if let AstKind::ContinueStatement(it) = kind {
        if let Some(label) = it.label.as_ref() {
            child_emit::push_native(out, AstKind::LabelIdentifier(label), Field::Label, len);
        }
    } else if let AstKind::BreakStatement(it) = kind {
        if let Some(label) = it.label.as_ref() {
            child_emit::push_native(out, AstKind::LabelIdentifier(label), Field::Label, len);
        }
    } else if let AstKind::ReturnStatement(it) = kind {
        if let Some(arg) = it.argument.as_ref() {
            child_emit::push_expr(out, arg, Field::Argument, len);
        }
    } else if let AstKind::WithStatement(it) = kind {
        child_emit::push_expr(out, &it.object, Field::Object, len);
        child_stmt::push_stmt(out, &it.body, Field::Body, len);
    } else if let AstKind::SwitchStatement(it) = kind {
        child_emit::push_expr(out, &it.discriminant, Field::Discriminant, len);
        jsx_children::push_switch_cases(out, &it.cases, len);
    } else if let AstKind::SwitchCase(it) = kind {
        jsx_children::push_switch_case(out, it, len);
    } else if let AstKind::LabeledStatement(it) = kind {
        child_emit::push_native(out, AstKind::LabelIdentifier(&it.label), Field::Label, len);
        child_stmt::push_stmt(out, &it.body, Field::Body, len);
    } else if let AstKind::ThrowStatement(it) = kind {
        child_emit::push_expr(out, &it.argument, Field::Argument, len);
    } else if let AstKind::TryStatement(it) = kind {
        child_emit::push_native(out, AstKind::BlockStatement(&it.block), Field::Block, len);
        if let Some(handler) = it.handler.as_deref() {
            child_emit::push_native(out, AstKind::CatchClause(handler), Field::Handler, len);
        }
        if let Some(finalizer) = it.finalizer.as_deref() {
            child_emit::push_native(
                out,
                AstKind::BlockStatement(finalizer),
                Field::Finalizer,
                len,
            );
        }
    } else if let AstKind::CatchClause(it) = kind {
        js_children::push_catch_clause(out, it, len);
    } else {
        return Flag::Lowered;
    }
    Flag::Raised
}

/// Dispatch expression `AstKind` children; returns `Flag::Raised` if handled.
pub(super) fn push_expr_ast_children<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    kind: AstKind<'ast>,
    len: Offset,
) -> Flag {
    if let AstKind::ArrayExpression(it) = kind {
        js_children::push_array_expr(out, it, len);
    } else if let AstKind::ObjectExpression(it) = kind {
        js_children::push_object_expr(out, it, len);
    } else if let AstKind::ObjectProperty(it) = kind {
        js_children::push_object_prop(out, it, len);
    } else if let AstKind::TemplateLiteral(it) = kind {
        js_children::push_template_lit(out, it, len);
    } else if let AstKind::TaggedTemplateExpression(it) = kind {
        child_emit::push_expr(out, &it.tag, Field::Tag, len);
        if let Some(type_args) = it.type_arguments.as_deref() {
            child_emit::push_native(
                out,
                AstKind::TSTypeParameterInstantiation(type_args),
                Field::TypeArguments,
                len,
            );
        }
        child_emit::push_native(out, AstKind::TemplateLiteral(&it.quasi), Field::Quasi, len);
    } else if let AstKind::ComputedMemberExpression(it) = kind {
        child_emit::push_expr(out, &it.object, Field::Object, len);
        child_emit::push_expr(out, &it.expression, Field::Property, len);
    } else if let AstKind::StaticMemberExpression(it) = kind {
        child_emit::push_expr(out, &it.object, Field::Object, len);
        child_emit::push_native(
            out,
            AstKind::IdentifierName(&it.property),
            Field::Property,
            len,
        );
    } else if let AstKind::PrivateFieldExpression(it) = kind {
        child_emit::push_expr(out, &it.object, Field::Object, len);
        child_emit::push_native(
            out,
            AstKind::PrivateIdentifier(&it.field),
            Field::Property,
            len,
        );
    } else if let AstKind::CallExpression(it) = kind {
        child_emit::push_expr(out, &it.callee, Field::Callee, len);
        if let Some(type_args) = it.type_arguments.as_deref() {
            child_emit::push_native(
                out,
                AstKind::TSTypeParameterInstantiation(type_args),
                Field::TypeArguments,
                len,
            );
        }
        js_children::push_args(out, &it.arguments, len);
    } else if let AstKind::NewExpression(it) = kind {
        child_emit::push_expr(out, &it.callee, Field::Callee, len);
        if let Some(type_args) = it.type_arguments.as_deref() {
            child_emit::push_native(
                out,
                AstKind::TSTypeParameterInstantiation(type_args),
                Field::TypeArguments,
                len,
            );
        }
        js_children::push_args(out, &it.arguments, len);
    } else if let AstKind::ImportMeta(it) = kind {
        child_emit::push_meta(out, it.span, MetaKind::ImportMeta);
    } else if let AstKind::NewTarget(it) = kind {
        child_emit::push_meta(out, it.span, MetaKind::NewTarget);
    } else {
        return Flag::Lowered;
    }
    Flag::Raised
}

/// Dispatch operator, sequence, async/yield, chain, and arrow expression `AstKind` children.
pub(super) fn push_op_expr_ast_children<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    kind: AstKind<'ast>,
    len: Offset,
) -> Flag {
    if let AstKind::SpreadElement(it) = kind {
        child_emit::push_expr(out, &it.argument, Field::Argument, len);
    } else if let AstKind::UpdateExpression(it) = kind {
        child_stmt::push_simple_target(out, &it.argument, Field::Argument, len);
    } else if let AstKind::UnaryExpression(it) = kind {
        child_emit::push_expr(out, &it.argument, Field::Argument, len);
    } else if let AstKind::BinaryExpression(it) = kind {
        child_emit::push_expr(out, &it.left, Field::Left, len);
        child_emit::push_expr(out, &it.right, Field::Right, len);
    } else if let AstKind::PrivateInExpression(it) = kind {
        child_emit::push_native(out, AstKind::PrivateIdentifier(&it.left), Field::Left, len);
        child_emit::push_expr(out, &it.right, Field::Right, len);
    } else if let AstKind::LogicalExpression(it) = kind {
        child_emit::push_expr(out, &it.left, Field::Left, len);
        child_emit::push_expr(out, &it.right, Field::Right, len);
    } else if let AstKind::ConditionalExpression(it) = kind {
        child_emit::push_expr(out, &it.test, Field::Test, len);
        child_emit::push_expr(out, &it.consequent, Field::Consequent, len);
        child_emit::push_expr(out, &it.alternate, Field::Alternate, len);
    } else if let AstKind::AssignmentExpression(it) = kind {
        child_stmt::push_target(out, &it.left, Field::Left, len);
        child_emit::push_expr(out, &it.right, Field::Right, len);
    } else if let AstKind::SequenceExpression(it) = kind {
        js_children::push_expr_slice(out, &it.expressions, Field::Expressions, len);
    } else if let AstKind::AwaitExpression(it) = kind {
        child_emit::push_expr(out, &it.argument, Field::Argument, len);
    } else if let AstKind::YieldExpression(it) = kind {
        if let Some(arg) = it.argument.as_ref() {
            child_emit::push_expr(out, arg, Field::Argument, len);
        }
    } else if let AstKind::ChainExpression(it) = kind {
        js_children::push_chain_expr(out, it, len);
    } else if let AstKind::ImportExpression(it) = kind {
        child_emit::push_expr(out, &it.source, Field::Source, len);
        if let Some(options) = it.options.as_ref() {
            child_emit::push_expr(out, options, Field::Options, len);
        }
    } else if let AstKind::ArrowFunctionExpression(it) = kind {
        js_children::push_arrow_fn(out, it, len);
    } else {
        return Flag::Lowered;
    }
    Flag::Raised
}

/// Dispatch declaration, module, pattern, and JSX `AstKind` children; returns `Flag::Raised` if handled.
pub(super) fn push_decl_and_jsx_ast_children<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    kind: AstKind<'ast>,
    len: Offset,
) -> Flag {
    if let AstKind::VariableDeclaration(it) = kind {
        jsx_children::push_var_decl(out, it, len);
    } else if let AstKind::VariableDeclarator(it) = kind {
        jsx_children::push_var_declarator(out, it, len);
    } else if let AstKind::Function(it) = kind {
        js_children::push_function(out, it, len);
    } else if let AstKind::Class(it) = kind {
        js_children::push_class(out, it, len);
    } else if let AstKind::ClassBody(it) = kind {
        js_children::push_class_body(out, it, len);
    } else if let AstKind::MethodDefinition(it) = kind {
        child_stmt::push_decorators(out, &it.decorators, len);
        child_emit::push_prop_key(out, &it.key, Field::Key, len);
        child_emit::push_native(out, AstKind::Function(&it.value), Field::Value, len);
    } else if let AstKind::PropertyDefinition(it) = kind {
        child_stmt::push_decorators(out, &it.decorators, len);
        child_emit::push_prop_key(out, &it.key, Field::Key, len);
        if let Some(ty) = it.type_annotation.as_deref() {
            child_emit::push_native(
                out,
                AstKind::TSTypeAnnotation(ty),
                Field::TypeAnnotation,
                len,
            );
        }
        if let Some(value) = it.value.as_ref() {
            child_emit::push_expr(out, value, Field::Value, len);
        }
    } else if let AstKind::AccessorProperty(it) = kind {
        child_stmt::push_decorators(out, &it.decorators, len);
        child_emit::push_prop_key(out, &it.key, Field::Key, len);
        if let Some(ty) = it.type_annotation.as_deref() {
            child_emit::push_native(
                out,
                AstKind::TSTypeAnnotation(ty),
                Field::TypeAnnotation,
                len,
            );
        }
        if let Some(value) = it.value.as_ref() {
            child_emit::push_expr(out, value, Field::Value, len);
        }
    } else if let AstKind::ImportDeclaration(it) = kind {
        js_children::push_import_decl(out, it, len);
    } else if let AstKind::ImportSpecifier(it) = kind {
        if it.imported.span() == it.local.span() {
            let prev = out.parent_ctx;
            out.parent_ctx = ParentContext::ForceAlias;
            child_stmt::push_export_name(out, &it.imported, Field::Imported, len);
            out.parent_ctx = prev;
        } else {
            child_stmt::push_export_name(out, &it.imported, Field::Imported, len);
        }
        child_emit::push_native(
            out,
            AstKind::BindingIdentifier(&it.local),
            Field::Local,
            len,
        );
    } else if let AstKind::ImportDefaultSpecifier(it) = kind {
        child_emit::push_native(
            out,
            AstKind::BindingIdentifier(&it.local),
            Field::Local,
            len,
        );
    } else if let AstKind::ImportNamespaceSpecifier(it) = kind {
        child_emit::push_native(
            out,
            AstKind::BindingIdentifier(&it.local),
            Field::Local,
            len,
        );
    } else if let AstKind::ImportAttribute(it) = kind {
        jsx_children::push_import_attr(out, it, len);
    } else if let AstKind::ExportNamedDeclaration(it) = kind {
        js_children::push_export_named(out, it, len);
    } else if let AstKind::ExportDefaultDeclaration(it) = kind {
        js_children::push_export_default(out, it, len);
    } else if let AstKind::ExportAllDeclaration(it) = kind {
        if let Some(exported) = &it.exported {
            child_stmt::push_export_name(out, exported, Field::Exported, len);
        }
        child_emit::push_native(out, AstKind::StringLiteral(&it.source), Field::Source, len);
        if let Some(clause) = it.with_clause.as_deref() {
            child_stmt::push_with_clause(out, clause, len);
        }
    } else if let AstKind::ExportSpecifier(it) = kind {
        js_children::push_export_spec(out, it, len);
    } else {
        return jsx_children::push_pattern_and_jsx_ast_children(kind, len, out);
    }
    Flag::Raised
}

/// Exhaustively dispatch direct child enumeration for every `oxc_ast::AstKind` variant.
pub(super) fn push_ast_children<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    kind: AstKind<'ast>,
    len: Offset,
) {
    dispatch_ast_children!(out, kind, len);
}

/// Push an optional `TSTypeAnnotation` node as `Field::TypeAnnotation`.
#[inline]
pub(super) fn push_type_ann<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    ty: &'ast TSTypeAnnotation<'ast>,
    len: Offset,
) {
    child_emit::push_native(
        out,
        AstKind::TSTypeAnnotation(ty),
        Field::TypeAnnotation,
        len,
    );
}

/// Enumerate direct children of `node` into `self`.
pub(super) fn visit_children<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    node: OxcNode<'ast>,
    len: Offset,
) {
    match node.kind {
        OxcKind::SyntheticIdentifier(_) => {}
        OxcKind::ParameterProperty(param) => {
            child_stmt::push_decorators(out, &param.decorators, len);
            child_stmt::push_param_inner(
                out,
                param,
                Field::Parameter,
                DecoratorPlacement::OnWrapper,
            );
        }
        OxcKind::ParameterDefault(param) => {
            if param.accessibility.is_none() && !param.readonly && !param.r#override {
                child_stmt::push_decorators(out, &param.decorators, len);
            }
            let annotated = if param.type_annotation.is_some() {
                OptionalKind::Present(OxcKind::AnnotatedParamBare(param))
            } else {
                OptionalKind::Absent
            };
            let end = param
                .type_annotation
                .as_ref()
                .map(|ty| ty.span.end)
                .or_else(|| param.optional.then_some(param.pattern.span().end + 1))
                .unwrap_or(0);
            child_stmt::push_binding(
                out,
                child_stmt::binding_kind(&param.pattern),
                annotated,
                end.into(),
                Field::Left,
            );
            if let Some(init) = param.initializer.as_deref() {
                child_emit::push_expr(out, init, Field::Right, len);
            }
        }
        OxcKind::AssignTargetDefault(prop) => {
            child_emit::push_native(
                out,
                AstKind::IdentifierReference(&prop.binding),
                Field::Left,
                len,
            );
            if let Some(init) = prop.init.as_ref() {
                child_emit::push_expr(out, init, Field::Right, len);
            }
        }
        OxcKind::AnnotatedParam(param) => {
            child_stmt::push_decorators(out, &param.decorators, len);
            push_ast_children(out, child_stmt::binding_kind(&param.pattern), len);
            if let Some(ty) = param.type_annotation.as_deref() {
                push_type_ann(out, ty, len);
            }
        }
        OxcKind::AnnotatedParamBare(param) => {
            push_ast_children(out, child_stmt::binding_kind(&param.pattern), len);
            if let Some(ty) = param.type_annotation.as_deref() {
                push_type_ann(out, ty, len);
            }
        }
        OxcKind::AnnotatedRest(rest) => {
            child_stmt::push_decorators(out, &rest.decorators, len);
            push_ast_children(out, AstKind::BindingRestElement(&rest.rest), len);
            if let Some(ty) = rest.type_annotation.as_deref() {
                push_type_ann(out, ty, len);
            }
        }
        OxcKind::AnnotatedCatch(param) => {
            push_ast_children(out, child_stmt::binding_kind(&param.pattern), len);
            if let Some(ty) = param.type_annotation.as_deref() {
                push_type_ann(out, ty, len);
            }
        }
        OxcKind::AnnotatedVarDecl(decl) => {
            push_ast_children(out, child_stmt::binding_kind(&decl.id), len);
            if let Some(ty) = decl.type_annotation.as_deref() {
                push_type_ann(out, ty, len);
            }
        }
        OxcKind::Native(kind) => {
            if node.leaf == Flag::Raised {
                return;
            }
            push_ast_children(out, kind, len);
        }
    }
}

/// Enumerate direct children of `node` into `collector`.
pub(super) fn visit_children_collector<'ast>(
    collector: &mut ChildCollector<'_, 'ast>,
    node: OxcNode<'ast>,
    len: Offset,
) {
    visit_children(collector, node, len);
}
