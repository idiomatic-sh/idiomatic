//! Live-AST expression purity, canonical `ExpressionKey`, `StaticName`, and numeric literal facts.

use super::super::constants::{
    KEY_ASYNC, KEY_ASYNC_STAR, KEY_BIGINT, KEY_BLOCK, KEY_CONSTRUCTOR, KEY_DOT, KEY_EXPRESSION,
    KEY_GET, KEY_IMPORT_META, KEY_INDEX, KEY_INIT, KEY_METHOD, KEY_NEW_TARGET, KEY_NUMBER,
    KEY_OPT_CHAIN, KEY_OPT_INDEX, KEY_OPT_PRIVATE, KEY_SET, KEY_STAR, KEY_STRING, KEY_WRAPPER,
};
use super::super::schemas::{self, NodeFormSchema};
use super::super::types::{ExprShapeState, OxcExpressionEffect, PurityState};
use crate::domain::packages::constants::EMPTY;
use crate::domain::syntax::types::WrittenDigits;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    ArrowFunctionExpression, Class, ClassElement, Expression, Function, ImportDeclarationSpecifier,
    MethodDefinitionKind, ParenthesizedExpression, Program, PropertyKind, Statement, UnaryOperator,
};
use oxc_ast_visit::{Visit, walk};
use oxc_semantic::{Scoping, SymbolId};
use oxc_span::GetSpan as _;
use oxc_syntax::number::{BigintBase, NumberBase};
use oxc_syntax::scope::ScopeFlags;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort;
use ryo_language::author::concepts::decoded::types::FloatBits;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::{Flag, NameText, SyntaxProperty};
use std::collections::HashMap;

impl<'ast> Visit<'ast> for PurityState {
    fn enter_node(&mut self, kind: AstKind<'ast>) {
        if matches!(
            kind,
            AstKind::CallExpression(_)
                | AstKind::NewExpression(_)
                | AstKind::UpdateExpression(_)
                | AstKind::AssignmentExpression(_)
                | AstKind::AwaitExpression(_)
                | AstKind::YieldExpression(_)
                | AstKind::TaggedTemplateExpression(_)
                | AstKind::ImportExpression(_)
        ) || matches!(kind, AstKind::UnaryExpression(expr) if expr.operator == UnaryOperator::Delete)
        {
            self.effect = OxcExpressionEffect::Observable;
        }
    }

    fn visit_arrow_function_expression(&mut self, _it: &ArrowFunctionExpression<'ast>) {
        // Creating a closure defers body evaluation.
    }

    fn visit_function(&mut self, _it: &Function<'ast>, _flags: ScopeFlags) {
        // Creating a function defers body evaluation.
    }

    fn visit_class(&mut self, it: &Class<'ast>) {
        // Evaluating a class executes decorators, superClass, computed keys, static field initializers,
        // and static blocks, while deferring instance field initializers and method bodies.
        for dec in &it.decorators {
            self.visit_decorator(dec);
        }
        if let Some(super_class) = &it.super_class {
            self.visit_expression(super_class);
        }
        for elem in &it.body.body {
            match elem {
                ClassElement::StaticBlock(block) => self.visit_static_block(block),
                ClassElement::MethodDefinition(method) => {
                    for dec in &method.decorators {
                        self.visit_decorator(dec);
                    }
                    if method.computed {
                        self.visit_property_key(&method.key);
                    }
                }
                ClassElement::PropertyDefinition(prop) => {
                    for dec in &prop.decorators {
                        self.visit_decorator(dec);
                    }
                    if prop.computed {
                        self.visit_property_key(&prop.key);
                    }
                    if prop.r#static
                        && let Some(val) = &prop.value
                    {
                        self.visit_expression(val);
                    }
                }
                ClassElement::AccessorProperty(prop) => {
                    for dec in &prop.decorators {
                        self.visit_decorator(dec);
                    }
                    if prop.computed {
                        self.visit_property_key(&prop.key);
                    }
                    if prop.r#static
                        && let Some(val) = &prop.value
                    {
                        self.visit_expression(val);
                    }
                }
                ClassElement::TSIndexSignature(_) => {}
            }
        }
    }
}

impl<'ast> Visit<'ast> for ExprShapeState<'_> {
    fn enter_node(&mut self, kind: AstKind<'ast>) {
        let name = match schemas::map_node_kind(kind) {
            NodeFormSchema::Emit(node) => <&'static str>::from(node),
            NodeFormSchema::Transparent => KEY_WRAPPER,
        };
        self.push_byte(b'(');
        self.push_bytes(name.as_bytes());
        if let AstKind::NumericLiteral(lit) = kind {
            self.push_bytes(KEY_NUMBER.as_bytes());
            self.push_u64(lit.value.to_bits());
            return;
        }
        let detail = expr_key_detail(kind, self.source, self);
        self.push_byte(b':');
        self.push_u64(u64::try_from(detail.len()).unwrap_or(u64::MAX));
        self.push_byte(b':');
        self.push_bytes(detail.as_bytes());
    }

    fn leave_node(&mut self, _: AstKind<'ast>) {
        self.push_byte(b')');
    }

    fn visit_parenthesized_expression(&mut self, it: &ParenthesizedExpression<'ast>) {
        walk::walk_expression(self, &it.expression);
    }
}

/// Compute a zero-heap-alloc 128-bit Merkle `ExpressionKey` digest directly on a live Oxc AST node.
pub(in super::super) fn expression_key(kind: AstKind<'_>, source: &str) -> SyntaxValue {
    let mut state = ExprShapeState::from(source);
    visit_ast_kind(&mut state, kind);
    let buf = state.finish_inline();
    let text = std::str::from_utf8(&buf).unwrap_or("");
    SyntaxValue::Text(text.into())
}

/// Compute `OxcExpressionEffect` directly on a live Oxc AST node (zero reparsing).
pub(in super::super) fn expression_effect(kind: AstKind<'_>) -> OxcExpressionEffect {
    let mut state = PurityState::default();
    visit_ast_kind(&mut state, kind);
    state.effect
}

/// Answer `StaticName` and `Numeric*` directly from a live AST node.
pub(in super::super) fn literal_or_name_fact<D>(
    decoder: &D,
    source: &str,
    kind: AstKind<'_>,
    property: SyntaxProperty,
) -> SyntaxValue
where
    D: DecodedServicePort,
{
    let raw = kind.span().source_text(source);
    if property == SyntaxProperty::StaticName {
        return static_name_fact(kind, source, raw);
    }
    if let AstKind::NumericLiteral(lit) = kind {
        return if property == SyntaxProperty::NumericExact {
            if raw.len() <= 15 && raw.bytes().all(|b| b.is_ascii_digit()) {
                return SyntaxValue::Number(1_i64.into());
            }
            let digits = WrittenDigits::from(NameText::from(raw));
            let exact = Option::<NameText<'_>>::from(&digits).is_some_and(|text| {
                decoder.exact_digits(text, FloatBits::from(lit.value.to_bits())) == Flag::Raised
            });
            SyntaxValue::Number(i64::from(exact).into())
        } else if property == SyntaxProperty::NumericRadix {
            SyntaxValue::Number(
                match lit.base {
                    NumberBase::Decimal | NumberBase::Float => 10_i64,
                    NumberBase::Binary => 2_i64,
                    NumberBase::Octal => 8_i64,
                    NumberBase::Hex => 16_i64,
                }
                .into(),
            )
        } else if property == SyntaxProperty::NumericValue {
            lit.value
                .to_string()
                .parse::<i64>()
                .map_or(SyntaxValue::Absent, |val| SyntaxValue::Number(val.into()))
        } else if property == SyntaxProperty::NumericWidth {
            SyntaxValue::Number(64_i64.into())
        } else {
            SyntaxValue::Absent
        };
    }
    if let AstKind::BigIntLiteral(lit) = kind {
        return if property == SyntaxProperty::NumericRadix {
            SyntaxValue::Number(
                match lit.base {
                    BigintBase::Decimal => 10_i64,
                    BigintBase::Binary => 2_i64,
                    BigintBase::Octal => 8_i64,
                    BigintBase::Hex => 16_i64,
                }
                .into(),
            )
        } else if property == SyntaxProperty::NumericValue {
            lit.value
                .parse::<i64>()
                .map_or(SyntaxValue::Absent, |val| SyntaxValue::Number(val.into()))
        } else {
            SyntaxValue::Absent
        };
    }
    SyntaxValue::Absent
}

/// Collect ES import declarations keyed by Oxc `SymbolId` for scope-accurate `QualifiedName`.
pub(in super::super) fn collect_imports(program: &Program<'_>) -> HashMap<SymbolId, Box<str>> {
    let mut map = HashMap::new();
    for stmt in &program.body {
        let Statement::ImportDeclaration(decl) = stmt else {
            continue;
        };
        let module = decl.source.value.as_str();
        let Some(specifiers) = &decl.specifiers else {
            continue;
        };
        for spec in specifiers {
            match spec {
                ImportDeclarationSpecifier::ImportSpecifier(item) => {
                    if let Some(sym) = item.local.symbol_id.get() {
                        let full = format!("{module}.{}", item.imported.name());
                        let _prev = map.insert(sym, full.into_boxed_str());
                    }
                }
                ImportDeclarationSpecifier::ImportDefaultSpecifier(item) => {
                    if let Some(sym) = item.local.symbol_id.get() {
                        let full = format!("{module}.default");
                        let _prev = map.insert(sym, full.into_boxed_str());
                    }
                }
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(item) => {
                    if let Some(sym) = item.local.symbol_id.get() {
                        let _prev = map.insert(sym, module.into());
                    }
                }
            }
        }
    }
    map
}

/// Answer scope-aware `QualifiedName` for identifier references and dotted static member chains.
pub(in super::super) fn qualified_name_fact(
    kind: AstKind<'_>,
    scoping: &Scoping,
    imports: &HashMap<SymbolId, Box<str>>,
) -> SyntaxValue {
    let mut parts = Vec::new();
    let root = if let AstKind::IdentifierReference(ident) = kind {
        ident
    } else if let AstKind::StaticMemberExpression(member) = kind {
        parts.push(member.property.name.as_str());
        let mut cur = member.object.without_parentheses();
        loop {
            if let Expression::Identifier(ident) = cur {
                break ident.as_ref();
            }
            if let Expression::StaticMemberExpression(inner) = cur {
                parts.push(inner.property.name.as_str());
                cur = inner.object.without_parentheses();
                continue;
            }
            return SyntaxValue::Absent;
        }
    } else {
        return SyntaxValue::Absent;
    };
    let head = root
        .reference_id
        .get()
        .and_then(|ref_id| scoping.get_reference(ref_id).symbol_id())
        .and_then(|sym| imports.get(&sym))
        .map_or(root.name.as_str(), Box::as_ref);
    if parts.is_empty() {
        return SyntaxValue::Text(head.into());
    }
    parts.reverse();
    let mut out =
        String::with_capacity(head.len() + parts.iter().map(|part| part.len() + 1).sum::<usize>());
    out.push_str(head);
    for part in parts {
        out.push('.');
        out.push_str(part);
    }
    SyntaxValue::Text(out.into())
}

/// Answer `StaticName` directly from a live `AstKind`.
fn static_name_fact(kind: AstKind<'_>, source: &str, raw: &str) -> SyntaxValue {
    if let AstKind::ObjectProperty(prop) = kind {
        if prop.computed && matches!(prop.key, oxc_ast::ast::PropertyKey::Identifier(_)) {
            return SyntaxValue::Absent;
        }
        return match &prop.key {
            oxc_ast::ast::PropertyKey::StaticIdentifier(id) => {
                SyntaxValue::Text(id.name.as_str().into())
            }
            oxc_ast::ast::PropertyKey::StringLiteral(lit) => {
                SyntaxValue::Text(lit.value.as_str().into())
            }
            oxc_ast::ast::PropertyKey::NumericLiteral(lit) => {
                SyntaxValue::Text(lit.value.to_string().into())
            }
            oxc_ast::ast::PropertyKey::BigIntLiteral(lit) => {
                SyntaxValue::Text(lit.value.as_str().into())
            }
            oxc_ast::ast::PropertyKey::BooleanLiteral(lit) => {
                SyntaxValue::Text(if lit.value { "true" } else { "false" }.into())
            }
            oxc_ast::ast::PropertyKey::NullLiteral(_) => SyntaxValue::Text("null".into()),
            oxc_ast::ast::PropertyKey::RegExpLiteral(re) => {
                SyntaxValue::Text(re.span.source_text(source).into())
            }
            oxc_ast::ast::PropertyKey::TemplateLiteral(tpl) if tpl.is_no_substitution_template() => {
                tpl.quasis
                    .first()
                    .and_then(|q| q.value.cooked)
                    .map_or(SyntaxValue::Absent, |v| SyntaxValue::Text(v.as_str().into()))
            }
            _ => SyntaxValue::Absent,
        };
    }
    if let AstKind::IdentifierName(ident) = kind {
        return SyntaxValue::Text(ident.name.as_str().into());
    }
    if let AstKind::IdentifierReference(ident) = kind {
        return SyntaxValue::Text(ident.name.as_str().into());
    }
    if let AstKind::BindingIdentifier(ident) = kind {
        return SyntaxValue::Text(ident.name.as_str().into());
    }
    if let AstKind::LabelIdentifier(ident) = kind {
        return SyntaxValue::Text(ident.name.as_str().into());
    }
    if let AstKind::NumericLiteral(lit) = kind {
        return SyntaxValue::Text(lit.value.to_string().into());
    }
    if let AstKind::BigIntLiteral(lit) = kind {
        return SyntaxValue::Text(lit.value.as_str().into());
    }
    if matches!(
        kind,
        AstKind::BooleanLiteral(_) | AstKind::NullLiteral(_) | AstKind::RegExpLiteral(_)
    ) {
        return SyntaxValue::Text(raw.into());
    }
    if let AstKind::StringLiteral(lit) = kind {
        return SyntaxValue::Text(lit.value.as_str().into());
    }
    if let AstKind::TemplateLiteral(tpl) = kind
        && tpl.is_no_substitution_template()
    {
        return tpl
            .quasis
            .first()
            .and_then(|quasi| quasi.value.cooked)
            .map_or(SyntaxValue::Absent, |val| {
                SyntaxValue::Text(val.as_str().into())
            });
    }
    SyntaxValue::Absent
}

/// Dispatch an `oxc_ast_visit::Visit` call on a single `AstKind` without reparsing.
fn visit_ast_kind<'ast, V>(visitor: &mut V, kind: AstKind<'ast>)
where
    V: Visit<'ast>,
{
    if visit_ast_expr_a(visitor, kind) || visit_ast_expr_b(visitor, kind) {
        return;
    }
    visitor.enter_node(kind);
    visitor.leave_node(kind);
}

/// First half of live expression visit dispatch.
fn visit_ast_expr_a<'ast, V>(visitor: &mut V, kind: AstKind<'ast>) -> bool
where
    V: Visit<'ast>,
{
    if let AstKind::BooleanLiteral(it) = kind {
        visitor.visit_boolean_literal(it);
    } else if let AstKind::NullLiteral(it) = kind {
        visitor.visit_null_literal(it);
    } else if let AstKind::NumericLiteral(it) = kind {
        visitor.visit_numeric_literal(it);
    } else if let AstKind::BigIntLiteral(it) = kind {
        visitor.visit_big_int_literal(it);
    } else if let AstKind::RegExpLiteral(it) = kind {
        visitor.visit_reg_exp_literal(it);
    } else if let AstKind::StringLiteral(it) = kind {
        visitor.visit_string_literal(it);
    } else if let AstKind::TemplateLiteral(it) = kind {
        visitor.visit_template_literal(it);
    } else if let AstKind::IdentifierReference(it) = kind {
        visitor.visit_identifier_reference(it);
    } else if let AstKind::ThisExpression(it) = kind {
        visitor.visit_this_expression(it);
    } else if let AstKind::ArrayExpression(it) = kind {
        visitor.visit_array_expression(it);
    } else if let AstKind::ObjectExpression(it) = kind {
        visitor.visit_object_expression(it);
    } else if let AstKind::CallExpression(it) = kind {
        visitor.visit_call_expression(it);
    } else if let AstKind::NewExpression(it) = kind {
        visitor.visit_new_expression(it);
    } else if let AstKind::ComputedMemberExpression(it) = kind {
        visitor.visit_computed_member_expression(it);
    } else if let AstKind::StaticMemberExpression(it) = kind {
        visitor.visit_static_member_expression(it);
    } else if let AstKind::PrivateFieldExpression(it) = kind {
        visitor.visit_private_field_expression(it);
    } else if let AstKind::UnaryExpression(it) = kind {
        visitor.visit_unary_expression(it);
    } else if let AstKind::UpdateExpression(it) = kind {
        visitor.visit_update_expression(it);
    } else if let AstKind::BinaryExpression(it) = kind {
        visitor.visit_binary_expression(it);
    } else if let AstKind::PrivateInExpression(it) = kind {
        visitor.visit_private_in_expression(it);
    } else if let AstKind::LogicalExpression(it) = kind {
        visitor.visit_logical_expression(it);
    } else {
        return false;
    }
    true
}

/// Second half of live expression visit dispatch.
fn visit_ast_expr_b<'ast, V>(visitor: &mut V, kind: AstKind<'ast>) -> bool
where
    V: Visit<'ast>,
{
    if let AstKind::ConditionalExpression(it) = kind {
        visitor.visit_conditional_expression(it);
    } else if let AstKind::AssignmentExpression(it) = kind {
        visitor.visit_assignment_expression(it);
    } else if let AstKind::SequenceExpression(it) = kind {
        visitor.visit_sequence_expression(it);
    } else if let AstKind::AwaitExpression(it) = kind {
        visitor.visit_await_expression(it);
    } else if let AstKind::YieldExpression(it) = kind {
        visitor.visit_yield_expression(it);
    } else if let AstKind::ChainExpression(it) = kind {
        visitor.visit_chain_expression(it);
    } else if let AstKind::TaggedTemplateExpression(it) = kind {
        visitor.visit_tagged_template_expression(it);
    } else if let AstKind::ImportExpression(it) = kind {
        visitor.visit_import_expression(it);
    } else if let AstKind::ArrowFunctionExpression(it) = kind {
        visitor.visit_arrow_function_expression(it);
    } else if let AstKind::Function(it) = kind {
        visitor.visit_function(it, ScopeFlags::empty());
    } else if let AstKind::Class(it) = kind {
        visitor.visit_class(it);
    } else if let AstKind::ImportMeta(it) = kind {
        visitor.visit_import_meta(it);
    } else if let AstKind::NewTarget(it) = kind {
        visitor.visit_new_target(it);
    } else if let AstKind::Super(it) = kind {
        visitor.visit_super(it);
    } else if let AstKind::TSAsExpression(it) = kind {
        visitor.visit_ts_as_expression(it);
    } else if let AstKind::TSSatisfiesExpression(it) = kind {
        visitor.visit_ts_satisfies_expression(it);
    } else if let AstKind::TSTypeAssertion(it) = kind {
        visitor.visit_ts_type_assertion(it);
    } else if let AstKind::TSNonNullExpression(it) = kind {
        visitor.visit_ts_non_null_expression(it);
    } else if let AstKind::TSInstantiationExpression(it) = kind {
        visitor.visit_ts_instantiation_expression(it);
    } else if let AstKind::JSXElement(it) = kind {
        visitor.visit_jsx_element(it);
    } else if let AstKind::JSXFragment(it) = kind {
        visitor.visit_jsx_fragment(it);
    } else {
        return false;
    }
    true
}

/// Extract canonical detail suffix for `ExpressionKey`.
fn expr_key_detail<'a>(
    kind: AstKind<'a>,
    source: &'a str,
    state: &mut ExprShapeState<'_>,
) -> &'a str {
    if let AstKind::BinaryExpression(expr) = kind {
        return expr.operator.as_str();
    }
    if let AstKind::LogicalExpression(expr) = kind {
        return expr.operator.as_str();
    }
    if let AstKind::AssignmentExpression(expr) = kind {
        return expr.operator.as_str();
    }
    if let AstKind::UnaryExpression(expr) = kind {
        return expr.operator.as_str();
    }
    if let AstKind::UpdateExpression(expr) = kind {
        state.push_byte(if expr.prefix { b'p' } else { b's' });
        return expr.operator.as_str();
    }
    if let AstKind::BigIntLiteral(lit) = kind {
        state.push_bytes(KEY_BIGINT.as_bytes());
        return lit.value.as_str();
    }
    if let AstKind::StringLiteral(lit) = kind {
        state.push_bytes(KEY_STRING.as_bytes());
        return lit.value.as_str();
    }
    if let AstKind::StaticMemberExpression(member) = kind
        && member.optional
    {
        return KEY_OPT_CHAIN;
    }
    if let AstKind::ComputedMemberExpression(member) = kind {
        return if member.optional {
            KEY_OPT_INDEX
        } else {
            KEY_INDEX
        };
    }
    if let AstKind::PrivateFieldExpression(member) = kind
        && member.optional
    {
        return KEY_OPT_PRIVATE;
    }
    expr_key_member_detail(kind, source, state)
}

/// Extract canonical detail suffix for member, function, and literal `ExpressionKey` nodes.
fn expr_key_member_detail<'a>(
    kind: AstKind<'a>,
    source: &'a str,
    state: &mut ExprShapeState<'_>,
) -> &'a str {
    if let AstKind::ObjectProperty(prop) = kind {
        state.push_byte(if prop.computed { b'[' } else { b'.' });
        return match prop.kind {
            PropertyKind::Init if prop.method => KEY_METHOD,
            PropertyKind::Init => KEY_INIT,
            PropertyKind::Get => KEY_GET,
            PropertyKind::Set => KEY_SET,
        };
    }
    if let AstKind::MethodDefinition(method) = kind {
        state.push_byte(if method.r#static { b's' } else { b'i' });
        state.push_byte(if method.computed { b'[' } else { b'.' });
        return match method.kind {
            MethodDefinitionKind::Constructor => KEY_CONSTRUCTOR,
            MethodDefinitionKind::Method => KEY_METHOD,
            MethodDefinitionKind::Get => KEY_GET,
            MethodDefinitionKind::Set => KEY_SET,
        };
    }
    if let AstKind::PropertyDefinition(prop) = kind {
        state.push_byte(if prop.r#static { b's' } else { b'i' });
        return if prop.computed { KEY_INDEX } else { KEY_DOT };
    }
    if let AstKind::AccessorProperty(prop) = kind {
        state.push_byte(if prop.r#static { b's' } else { b'i' });
        return if prop.computed { KEY_INDEX } else { KEY_DOT };
    }
    if let AstKind::ArrowFunctionExpression(func) = kind {
        state.push_byte(if func.r#async { b'a' } else { b's' });
        return if func.expression {
            KEY_EXPRESSION
        } else {
            KEY_BLOCK
        };
    }
    if let AstKind::YieldExpression(expr) = kind
        && expr.delegate
    {
        return KEY_STAR;
    }
    if matches!(kind, AstKind::ImportMeta(_)) {
        return KEY_IMPORT_META;
    }
    if matches!(kind, AstKind::NewTarget(_)) {
        return KEY_NEW_TARGET;
    }
    if let AstKind::Function(func) = kind {
        return match (func.r#async, func.generator) {
            (true, true) => KEY_ASYNC_STAR,
            (true, false) => KEY_ASYNC,
            (false, true) => KEY_STAR,
            (false, false) => EMPTY,
        };
    }
    if let AstKind::CallExpression(call) = kind
        && call.optional
    {
        return KEY_OPT_CHAIN;
    }
    if matches!(
        kind,
        AstKind::BooleanLiteral(_)
            | AstKind::RegExpLiteral(_)
            | AstKind::TemplateElement(_)
            | AstKind::PrivateIdentifier(_)
            | AstKind::JSXText(_)
            | AstKind::JSXIdentifier(_)
    ) {
        return kind.span().source_text(source);
    }
    kind.identifier_name().map_or(EMPTY, |ident| ident.as_str())
}
