//! Live-AST expression purity, canonical `ExpressionKey`, `StaticName`, and numeric literal facts.

use super::super::constants::{
    BASE64URL_ALPHABET, EMPTY, KEY_ASYNC, KEY_ASYNC_STAR, KEY_BIGINT, KEY_BLOCK, KEY_CONSTRUCTOR,
    KEY_DOT, KEY_EXPRESSION, KEY_GET, KEY_IMPORT_META, KEY_INDEX, KEY_INIT, KEY_METHOD,
    KEY_NEW_TARGET, KEY_NUMBER, KEY_OPT_CHAIN, KEY_OPT_INDEX, KEY_OPT_PRIVATE, KEY_SET, KEY_STAR,
    KEY_STRING, KEY_WRAPPER, LITERAL_FALSE, LITERAL_NULL, LITERAL_TRUE,
};
use super::super::schemas;
use super::super::types::{
    ExprShapeState, HashByte, HashWord, ImportTarget, InlineDigest, LexicalContext, NodeForm,
    OxcExpressionEffect, OxcKind, OxcNode, SourceText, TagBits,
};
use super::children;
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    Class, ClassElement, Expression, ImportDeclarationSpecifier, MethodDefinitionKind, Program,
    PropertyKey, PropertyKind, Statement, UnaryOperator,
};
use oxc_semantic::{Scoping, SymbolId};
use oxc_span::GetSpan as _;
use oxc_syntax::number::{BigintBase, NumberBase};
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{FieldCode, Flag, Offset, SyntaxProperty};
use std::collections::HashMap;

/// Mix a single byte into both 64-bit Merkle hash lanes.
#[inline]
fn push_byte(state: &mut ExprShapeState<'_>, byte: HashByte) {
    state.h0.0 ^= u64::from(byte.0);
    state.h0.0 = state.h0.0.wrapping_mul(0x0000_0100_0000_01b3);
    state.h1.0 = state
        .h1
        .0
        .rotate_left(13)
        .wrapping_add(u64::from(byte.0))
        .wrapping_mul(0xff51_afd7_ed55_8ccd);
}

/// Mix a byte slice into both 64-bit Merkle hash lanes.
#[inline]
fn push_bytes(state: &mut ExprShapeState<'_>, bytes: ByteSlice<'_>) {
    for &byte in <&[u8]>::from(bytes) {
        push_byte(state, HashByte(byte));
    }
}

/// Mix a 64-bit word into both 64-bit Merkle hash lanes.
#[inline]
fn push_u64(state: &mut ExprShapeState<'_>, word: HashWord) {
    push_bytes(state, ByteSlice::from(word.0.to_le_bytes().as_slice()));
}

/// Finalize both 64-bit lanes into a 22-byte inline UTF-8 base64url digest.
fn finish_inline(state: &ExprShapeState<'_>) -> InlineDigest {
    let mut x0 = state.h0.0 ^ (state.h0.0 >> 33_u32);
    x0 = x0.wrapping_mul(0xff51_afd7_ed55_8ccd_u64);
    x0 ^= x0 >> 33_u32;
    let mut x1 = state.h1.0 ^ (state.h1.0 >> 30_u32);
    x1 = x1.wrapping_mul(0xbf58_476d_1ce4_e5b9_u64);
    x1 ^= x1 >> 27_u32;
    let bits: u128 = (u128::from(x0) << 64_u32) | u128::from(x1);
    let mut out = [b'A'; 22];
    for (idx_pos, slot) in out.iter_mut().enumerate() {
        let shift = idx_pos * 6;
        let idx = usize::try_from((bits >> shift) & 63_u128).unwrap_or(0);
        *slot = BASE64URL_ALPHABET.get(idx).copied().unwrap_or(b'A');
    }
    InlineDigest(out)
}

/// Build a temporary `OxcNode` wrapper for traversing a live `AstKind`.
fn wrap_ast_node(kind: AstKind<'_>) -> OxcNode<'_> {
    let node = match schemas::map_node_kind(kind) {
        NodeForm::Emit(emitted) => emitted,
        NodeForm::Transparent => Node::Identifier,
    };
    OxcNode {
        kind: OxcKind::Native(kind),
        node,
        field: FieldCode::from(Field::None),
        span: schemas::byte_span(kind.span()),
        tag_raw: TagBits(u16::MAX),
        context: LexicalContext::Normal,
        leaf: Flag::Lowered,
        sib_edges: SiblingEdges::Both,
    }
}

/// Hash one `OxcNode` subtree in canonical preorder into `state` using a single scratch buffer.
fn hash_oxc_node<'ast>(
    state: &mut ExprShapeState<'_>,
    node: OxcNode<'ast>,
    len: Offset,
    scratch: &mut Vec<OxcNode<'ast>>,
) {
    match node.kind {
        OxcKind::Native(AstKind::ParenthesizedExpression(paren)) => {
            let inner = AstKind::from_expression(paren.expression.without_parentheses());
            hash_oxc_node(state, wrap_ast_node(inner), len, scratch);
            return;
        }
        OxcKind::Native(kind) => {
            let name = match schemas::map_node_kind(kind) {
                NodeForm::Emit(emitted) => <&'static str>::from(emitted),
                NodeForm::Transparent => KEY_WRAPPER,
            };
            push_byte(state, HashByte(b'('));
            push_bytes(state, ByteSlice::from(name.as_bytes()));
            if let AstKind::NumericLiteral(lit) = kind {
                push_bytes(state, ByteSlice::from(KEY_NUMBER.as_bytes()));
                push_u64(state, HashWord(lit.value.to_bits()));
                push_byte(state, HashByte(b')'));
                return;
            }
            let detail = expr_key_detail(kind, state.source, state);
            push_byte(state, HashByte(b':'));
            push_u64(state, HashWord(u64::try_from(detail.0.len()).unwrap_or(u64::MAX)));
            push_byte(state, HashByte(b':'));
            push_bytes(state, ByteSlice::from(detail.0.as_bytes()));
        }
        OxcKind::SyntheticIdentifier(span) => {
            let text = span.source_text(state.source.0);
            push_byte(state, HashByte(b'('));
            push_bytes(state, ByteSlice::from(<&'static str>::from(node.node).as_bytes()));
            push_byte(state, HashByte(b':'));
            push_u64(state, HashWord(u64::try_from(text.len()).unwrap_or(u64::MAX)));
            push_byte(state, HashByte(b':'));
            push_bytes(state, ByteSlice::from(text.as_bytes()));
            push_byte(state, HashByte(b')'));
            return;
        }
        OxcKind::ParameterProperty(_)
        | OxcKind::ParameterDefault(_)
        | OxcKind::AssignTargetDefault(_)
        | OxcKind::AnnotatedParam(_)
        | OxcKind::AnnotatedParamBare(_)
        | OxcKind::AnnotatedRest(_)
        | OxcKind::AnnotatedCatch(_)
        | OxcKind::AnnotatedVarDecl(_) => {
            push_byte(state, HashByte(b'('));
            push_bytes(state, ByteSlice::from(<&'static str>::from(node.node).as_bytes()));
            push_byte(state, HashByte(b':'));
            push_u64(state, HashWord(0));
            push_byte(state, HashByte(b':'));
        }
    }
    let start = scratch.len();
    children::push_children(node, len, scratch);
    let end = scratch.len();
    for idx in start..end {
        if let Some(&child) = scratch.get(idx) {
            hash_oxc_node(state, child, len, scratch);
        }
    }
    scratch.truncate(start);
    push_byte(state, HashByte(b')'));
}

/// Compute a zero-heap-alloc 128-bit Merkle `ExpressionKey` digest directly on a live Oxc AST node.
pub(in super::super) fn expression_key(
    kind: AstKind<'_>,
    source: SourceText<'_>,
    len: Offset,
) -> SyntaxValue {
    let mut state = ExprShapeState::from(source);
    let mut scratch = Vec::with_capacity(32);
    hash_oxc_node(&mut state, wrap_ast_node(kind), len, &mut scratch);
    let digest = finish_inline(&state);
    let text = std::str::from_utf8(&digest.0).unwrap_or(EMPTY);
    SyntaxValue::Text(text.into())
}

/// Evaluate whether a `PropertyKey` has observable evaluation side effects.
fn check_property_key_effect<'ast>(
    key: &'ast PropertyKey<'ast>,
    len: Offset,
    scratch: &mut Vec<OxcNode<'ast>>,
) -> OxcExpressionEffect {
    if matches!(
        key,
        PropertyKey::StaticIdentifier(_) | PropertyKey::PrivateIdentifier(_)
    ) {
        return OxcExpressionEffect::Pure;
    }
    match key.as_expression() {
        Some(expr) => check_node_effect(
            wrap_ast_node(AstKind::from_expression(expr.without_parentheses())),
            len,
            scratch,
        ),
        None => OxcExpressionEffect::Pure,
    }
}

/// Evaluate whether a `Class` definition triggers observable side effects during class evaluation.
fn check_class_effect<'ast>(
    class: &'ast Class<'ast>,
    len: Offset,
    scratch: &mut Vec<OxcNode<'ast>>,
) -> OxcExpressionEffect {
    for dec in &class.decorators {
        if check_node_effect(wrap_ast_node(AstKind::Decorator(dec)), len, scratch)
            == OxcExpressionEffect::Observable
        {
            return OxcExpressionEffect::Observable;
        }
    }
    if let Some(super_class) = &class.super_class {
        let expr = super_class.without_parentheses();
        if check_node_effect(wrap_ast_node(AstKind::from_expression(expr)), len, scratch)
            == OxcExpressionEffect::Observable
        {
            return OxcExpressionEffect::Observable;
        }
    }
    for elem in &class.body.body {
        let effect = match elem {
            ClassElement::StaticBlock(block) => {
                check_node_effect(wrap_ast_node(AstKind::StaticBlock(block)), len, scratch)
            }
            ClassElement::MethodDefinition(method) => {
                let mut res = OxcExpressionEffect::Pure;
                for dec in &method.decorators {
                    if check_node_effect(wrap_ast_node(AstKind::Decorator(dec)), len, scratch)
                        == OxcExpressionEffect::Observable
                    {
                        res = OxcExpressionEffect::Observable;
                        break;
                    }
                }
                if res == OxcExpressionEffect::Pure && method.computed {
                    res = check_property_key_effect(&method.key, len, scratch);
                }
                res
            }
            ClassElement::PropertyDefinition(prop) => {
                let mut res = OxcExpressionEffect::Pure;
                for dec in &prop.decorators {
                    if check_node_effect(wrap_ast_node(AstKind::Decorator(dec)), len, scratch)
                        == OxcExpressionEffect::Observable
                    {
                        res = OxcExpressionEffect::Observable;
                        break;
                    }
                }
                if res == OxcExpressionEffect::Pure && prop.computed {
                    res = check_property_key_effect(&prop.key, len, scratch);
                }
                if res == OxcExpressionEffect::Pure
                    && prop.r#static
                    && let Some(val) = &prop.value
                {
                    let expr = val.without_parentheses();
                    res = check_node_effect(
                        wrap_ast_node(AstKind::from_expression(expr)),
                        len,
                        scratch,
                    );
                }
                res
            }
            ClassElement::AccessorProperty(prop) => {
                let mut res = OxcExpressionEffect::Pure;
                for dec in &prop.decorators {
                    if check_node_effect(wrap_ast_node(AstKind::Decorator(dec)), len, scratch)
                        == OxcExpressionEffect::Observable
                    {
                        res = OxcExpressionEffect::Observable;
                        break;
                    }
                }
                if res == OxcExpressionEffect::Pure && prop.computed {
                    res = check_property_key_effect(&prop.key, len, scratch);
                }
                if res == OxcExpressionEffect::Pure
                    && prop.r#static
                    && let Some(val) = &prop.value
                {
                    let expr = val.without_parentheses();
                    res = check_node_effect(
                        wrap_ast_node(AstKind::from_expression(expr)),
                        len,
                        scratch,
                    );
                }
                res
            }
            ClassElement::TSIndexSignature(_) => OxcExpressionEffect::Pure,
        };
        if effect == OxcExpressionEffect::Observable {
            return OxcExpressionEffect::Observable;
        }
    }
    OxcExpressionEffect::Pure
}

/// Recursively check evaluation side effects directly over `OxcNode` children.
fn check_node_effect<'ast>(
    node: OxcNode<'ast>,
    len: Offset,
    scratch: &mut Vec<OxcNode<'ast>>,
) -> OxcExpressionEffect {
    if let OxcKind::Native(kind) = node.kind {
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
            return OxcExpressionEffect::Observable;
        }
        if matches!(
            kind,
            AstKind::ArrowFunctionExpression(_) | AstKind::Function(_)
        ) {
            return OxcExpressionEffect::Pure;
        }
        if let AstKind::Class(class) = kind {
            return check_class_effect(class, len, scratch);
        }
        if let AstKind::ParenthesizedExpression(paren) = kind {
            let expr = paren.expression.without_parentheses();
            return check_node_effect(wrap_ast_node(AstKind::from_expression(expr)), len, scratch);
        }
    }
    let start = scratch.len();
    children::push_children(node, len, scratch);
    let end = scratch.len();
    let mut effect = OxcExpressionEffect::Pure;
    for idx in start..end {
        if let Some(&child) = scratch.get(idx)
            && check_node_effect(child, len, scratch) == OxcExpressionEffect::Observable
        {
            effect = OxcExpressionEffect::Observable;
            break;
        }
    }
    scratch.truncate(start);
    effect
}

/// Compute `OxcExpressionEffect` directly on a live Oxc AST node (zero reparsing).
pub(in super::super) fn expression_effect(kind: AstKind<'_>, len: Offset) -> OxcExpressionEffect {
    let mut scratch = Vec::with_capacity(32);
    check_node_effect(wrap_ast_node(kind), len, &mut scratch)
}

/// Answer `StaticName` and non-exact `Numeric*` facts directly from a live AST node.
pub(in super::super) fn literal_or_name_fact(
    source: SourceText<'_>,
    kind: AstKind<'_>,
    property: SyntaxProperty,
) -> SyntaxValue {
    let raw = SourceText(kind.span().source_text(source.0));
    if property == SyntaxProperty::StaticName {
        return static_name_fact(kind, source, raw);
    }
    if let AstKind::NumericLiteral(lit) = kind {
        return if property == SyntaxProperty::NumericRadix {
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
pub(in super::super) fn collect_imports(program: &Program<'_>) -> HashMap<SymbolId, ImportTarget> {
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
                        drop(map.insert(sym, ImportTarget(full.into_boxed_str())));
                    }
                }
                ImportDeclarationSpecifier::ImportDefaultSpecifier(item) => {
                    if let Some(sym) = item.local.symbol_id.get() {
                        let full = format!("{module}.default");
                        drop(map.insert(sym, ImportTarget(full.into_boxed_str())));
                    }
                }
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(item) => {
                    if let Some(sym) = item.local.symbol_id.get() {
                        drop(map.insert(sym, ImportTarget(module.into())));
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
    imports: &HashMap<SymbolId, ImportTarget>,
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
        .map_or(root.name.as_str(), |target| target.0.as_ref());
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
fn static_name_fact(
    kind: AstKind<'_>,
    source: SourceText<'_>,
    raw: SourceText<'_>,
) -> SyntaxValue {
    if let AstKind::ObjectProperty(prop) = kind {
        if prop.computed && matches!(prop.key, PropertyKey::Identifier(_)) {
            return SyntaxValue::Absent;
        }
        if let PropertyKey::StaticIdentifier(id) = &prop.key {
            return SyntaxValue::Text(id.name.as_str().into());
        }
        if let PropertyKey::StringLiteral(lit) = &prop.key {
            return SyntaxValue::Text(lit.value.as_str().into());
        }
        if let PropertyKey::NumericLiteral(lit) = &prop.key {
            return SyntaxValue::Text(lit.value.to_string().into());
        }
        if let PropertyKey::BigIntLiteral(lit) = &prop.key {
            return SyntaxValue::Text(lit.value.as_str().into());
        }
        if let PropertyKey::BooleanLiteral(lit) = &prop.key {
            return SyntaxValue::Text(
                if lit.value {
                    LITERAL_TRUE
                } else {
                    LITERAL_FALSE
                }
                .into(),
            );
        }
        if let PropertyKey::NullLiteral(_) = &prop.key {
            return SyntaxValue::Text(LITERAL_NULL.into());
        }
        if let PropertyKey::RegExpLiteral(re) = &prop.key {
            return SyntaxValue::Text(re.span.source_text(source.0).into());
        }
        if let PropertyKey::TemplateLiteral(tpl) = &prop.key
            && tpl.is_no_substitution_template()
        {
            return tpl
                .quasis
                .first()
                .and_then(|quasi| quasi.value.cooked)
                .map_or(SyntaxValue::Absent, |cooked| {
                    SyntaxValue::Text(cooked.as_str().into())
                });
        }
        return SyntaxValue::Absent;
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
        return SyntaxValue::Text(raw.0.into());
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

/// Extract canonical detail suffix for `ExpressionKey`.
fn expr_key_detail<'a>(
    kind: AstKind<'a>,
    source: SourceText<'a>,
    state: &mut ExprShapeState<'_>,
) -> SourceText<'a> {
    if let AstKind::BinaryExpression(expr) = kind {
        return SourceText(expr.operator.as_str());
    }
    if let AstKind::LogicalExpression(expr) = kind {
        return SourceText(expr.operator.as_str());
    }
    if let AstKind::AssignmentExpression(expr) = kind {
        return SourceText(expr.operator.as_str());
    }
    if let AstKind::UnaryExpression(expr) = kind {
        return SourceText(expr.operator.as_str());
    }
    if let AstKind::UpdateExpression(expr) = kind {
        push_byte(state, HashByte(if expr.prefix { b'p' } else { b's' }));
        return SourceText(expr.operator.as_str());
    }
    if let AstKind::BigIntLiteral(lit) = kind {
        push_bytes(state, ByteSlice::from(KEY_BIGINT.as_bytes()));
        return SourceText(lit.value.as_str());
    }
    if let AstKind::StringLiteral(lit) = kind {
        push_bytes(state, ByteSlice::from(KEY_STRING.as_bytes()));
        return SourceText(lit.value.as_str());
    }
    if let AstKind::StaticMemberExpression(member) = kind
        && member.optional
    {
        return SourceText(KEY_OPT_CHAIN);
    }
    if let AstKind::ComputedMemberExpression(member) = kind {
        return SourceText(if member.optional {
            KEY_OPT_INDEX
        } else {
            KEY_INDEX
        });
    }
    if let AstKind::PrivateFieldExpression(member) = kind
        && member.optional
    {
        return SourceText(KEY_OPT_PRIVATE);
    }
    expr_key_member_detail(kind, source, state)
}

/// Extract canonical detail suffix for member, function, and literal `ExpressionKey` nodes.
fn expr_key_member_detail<'a>(
    kind: AstKind<'a>,
    source: SourceText<'a>,
    state: &mut ExprShapeState<'_>,
) -> SourceText<'a> {
    if let AstKind::ObjectProperty(prop) = kind {
        push_byte(state, HashByte(if prop.computed { b'[' } else { b'.' }));
        return SourceText(match prop.kind {
            PropertyKind::Init if prop.method => KEY_METHOD,
            PropertyKind::Init => KEY_INIT,
            PropertyKind::Get => KEY_GET,
            PropertyKind::Set => KEY_SET,
        });
    }
    if let AstKind::MethodDefinition(method) = kind {
        push_byte(state, HashByte(if method.r#static { b's' } else { b'i' }));
        push_byte(state, HashByte(if method.computed { b'[' } else { b'.' }));
        return SourceText(match method.kind {
            MethodDefinitionKind::Constructor => KEY_CONSTRUCTOR,
            MethodDefinitionKind::Method => KEY_METHOD,
            MethodDefinitionKind::Get => KEY_GET,
            MethodDefinitionKind::Set => KEY_SET,
        });
    }
    if let AstKind::PropertyDefinition(prop) = kind {
        push_byte(state, HashByte(if prop.r#static { b's' } else { b'i' }));
        return SourceText(if prop.computed { KEY_INDEX } else { KEY_DOT });
    }
    if let AstKind::AccessorProperty(prop) = kind {
        push_byte(state, HashByte(if prop.r#static { b's' } else { b'i' }));
        return SourceText(if prop.computed { KEY_INDEX } else { KEY_DOT });
    }
    if let AstKind::ArrowFunctionExpression(func) = kind {
        push_byte(state, HashByte(if func.r#async { b'a' } else { b's' }));
        return SourceText(if func.expression {
            KEY_EXPRESSION
        } else {
            KEY_BLOCK
        });
    }
    if let AstKind::YieldExpression(expr) = kind
        && expr.delegate
    {
        return SourceText(KEY_STAR);
    }
    if matches!(kind, AstKind::ImportMeta(_)) {
        return SourceText(KEY_IMPORT_META);
    }
    if matches!(kind, AstKind::NewTarget(_)) {
        return SourceText(KEY_NEW_TARGET);
    }
    if let AstKind::Function(func) = kind {
        return SourceText(match (func.r#async, func.generator) {
            (true, true) => KEY_ASYNC_STAR,
            (true, false) => KEY_ASYNC,
            (false, true) => KEY_STAR,
            (false, false) => EMPTY,
        });
    }
    if let AstKind::CallExpression(call) = kind
        && call.optional
    {
        return SourceText(KEY_OPT_CHAIN);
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
        return SourceText(kind.span().source_text(source.0));
    }
    SourceText(kind.identifier_name().map_or(EMPTY, |ident| ident.as_str()))
}
