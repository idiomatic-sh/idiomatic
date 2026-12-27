//! Canonical 128-bit Merkle `ExpressionKey` hashing over live Oxc AST nodes.

use super::super::constants::{
    BASE64URL_ALPHABET, EMPTY, KEY_ASYNC, KEY_ASYNC_STAR, KEY_BIGINT, KEY_BLOCK, KEY_CONSTRUCTOR,
    KEY_DOT, KEY_EXPRESSION, KEY_GET, KEY_IMPORT_META, KEY_INDEX, KEY_INIT, KEY_METHOD,
    KEY_NEW_TARGET, KEY_NUMBER, KEY_OPT_CHAIN, KEY_OPT_INDEX, KEY_OPT_PRIVATE, KEY_SET, KEY_STAR,
    KEY_STRING, KEY_WRAPPER,
};
use super::super::schemas;
use super::super::types::{
    ExprShapeState, HashByte, HashWord, InlineDigest, NodeForm, OxcKind, OxcNode, SourceText,
};
use super::{child_emit, children, expressions};
use oxc_ast::ast::{
    ArrayAssignmentTarget, ArrayExpressionElement, ArrayPattern, MethodDefinitionKind, PropertyKind,
};
use oxc_ast::{AstKind, match_expression};
use oxc_span::GetSpan as _;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::{Flag, Offset};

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

/// Hash an identifier leaf into `state`.
#[inline]
fn hash_identifier(state: &mut ExprShapeState<'_>, text: &str) {
    push_bytes(state, ByteSlice::from(b"(identifier:".as_slice()));
    push_u64(
        state,
        HashWord(u64::try_from(text.len()).unwrap_or(u64::MAX)),
    );
    push_byte(state, HashByte(b':'));
    push_bytes(state, ByteSlice::from(text.as_bytes()));
    push_byte(state, HashByte(b')'));
}

/// Explicit stack frame for iterative canonical preorder `ExpressionKey` hashing.
enum HashTask<'ast> {
    /// Hash one `OxcNode` subtree.
    Node(OxcNode<'ast>),
    /// Hash a borrowed identifier leaf text directly.
    IdentLeaf(&'ast str),
    /// Emit a closing `)` delimiter for a composite node.
    CloseParen,
    /// Remaining `ArrayExpression` elements hashed left-to-right.
    ArrayExprElems(&'ast [ArrayExpressionElement<'ast>]),
    /// Remaining `ArrayPattern` elements hashed left-to-right starting at `idx`.
    ArrayPatternElems {
        /// Owning `ArrayPattern`.
        pat: &'ast ArrayPattern<'ast>,
        /// Next element index to hash.
        idx: usize,
    },
    /// Remaining `ArrayAssignmentTarget` elements and trailing rest children.
    ArrayAssignElems {
        /// Owning `ArrayAssignmentTarget`.
        arr: &'ast ArrayAssignmentTarget<'ast>,
        /// Next element slot index in `arr.elements`.
        elem_idx: usize,
        /// Base offset in `scratch` to truncate back to when done.
        start: usize,
        /// Next child index in `scratch`.
        cursor: usize,
        /// Exclusive end offset in `scratch`.
        end: usize,
    },
    /// Remaining general children in `scratch[start..end]` starting at `cursor`.
    ScratchRange {
        /// Base offset in `scratch` to truncate back to when done.
        start: usize,
        /// Next child index in `scratch`.
        cursor: usize,
        /// Exclusive end offset in `scratch`.
        end: usize,
    },
}

/// Push fast-path native `AstKind` hash work onto `stack` (returning `Flag::Raised` when handled).
fn push_fast_native<'ast>(
    state: &mut ExprShapeState<'_>,
    kind: AstKind<'ast>,
    len: Offset,
    scratch: &mut Vec<OxcNode<'ast>>,
    stack: &mut Vec<HashTask<'ast>>,
) -> Flag {
    if let AstKind::ParenthesizedExpression(paren) = kind {
        let inner = AstKind::from_expression(paren.expression.without_parentheses());
        stack.push(HashTask::Node(expressions::wrap_ast_node(inner)));
        return Flag::Raised;
    }
    if let AstKind::IdentifierReference(ident) = kind {
        hash_identifier(state, ident.name.as_str());
        return Flag::Raised;
    }
    if let AstKind::IdentifierName(ident) = kind {
        hash_identifier(state, ident.name.as_str());
        return Flag::Raised;
    }
    if matches!(kind, AstKind::ThisExpression(_)) {
        push_bytes(state, ByteSlice::from(b"(this-expression:".as_slice()));
        push_u64(state, HashWord(0));
        push_bytes(state, ByteSlice::from(b":)".as_slice()));
        return Flag::Raised;
    }
    if let AstKind::StaticMemberExpression(mem) = kind {
        let op = if mem.optional { KEY_OPT_CHAIN } else { KEY_DOT };
        push_bytes(state, ByteSlice::from(b"(member-expression:".as_slice()));
        push_u64(state, HashWord(u64::try_from(op.len()).unwrap_or(u64::MAX)));
        push_byte(state, HashByte(b':'));
        push_bytes(state, ByteSlice::from(op.as_bytes()));
        let obj = AstKind::from_expression(mem.object.without_parentheses());
        stack.push(HashTask::CloseParen);
        stack.push(HashTask::IdentLeaf(mem.property.name.as_str()));
        stack.push(HashTask::Node(expressions::wrap_ast_node(obj)));
        return Flag::Raised;
    }
    if let AstKind::NumericLiteral(lit) = kind {
        push_bytes(state, ByteSlice::from(b"(literal".as_slice()));
        push_bytes(state, ByteSlice::from(KEY_NUMBER.as_bytes()));
        push_u64(state, HashWord(lit.value.to_bits()));
        push_byte(state, HashByte(b')'));
        return Flag::Raised;
    }
    push_array_native(state, kind, len, scratch, stack)
}

/// Push array expression, pattern, and assignment target hash work preserving elided hole slots.
fn push_array_native<'ast>(
    state: &mut ExprShapeState<'_>,
    kind: AstKind<'ast>,
    len: Offset,
    scratch: &mut Vec<OxcNode<'ast>>,
    stack: &mut Vec<HashTask<'ast>>,
) -> Flag {
    if let AstKind::ArrayExpression(arr) = kind {
        push_bytes(state, ByteSlice::from(b"(array-expression:".as_slice()));
        push_u64(
            state,
            HashWord(u64::try_from(arr.elements.len()).unwrap_or(u64::MAX)),
        );
        push_byte(state, HashByte(b':'));
        stack.push(HashTask::CloseParen);
        if !arr.elements.is_empty() {
            stack.push(HashTask::ArrayExprElems(&arr.elements));
        }
        return Flag::Raised;
    }
    if let AstKind::ArrayPattern(pat) = kind {
        push_bytes(state, ByteSlice::from(b"(array-pattern:".as_slice()));
        push_u64(
            state,
            HashWord(u64::try_from(pat.elements.len()).unwrap_or(u64::MAX)),
        );
        push_byte(state, HashByte(b':'));
        stack.push(HashTask::CloseParen);
        if let Some(rest) = pat.rest.as_deref() {
            stack.push(HashTask::Node(expressions::wrap_ast_node(
                AstKind::BindingRestElement(rest),
            )));
        }
        if !pat.elements.is_empty() {
            stack.push(HashTask::ArrayPatternElems { pat, idx: 0 });
        }
        return Flag::Raised;
    }
    if let AstKind::ArrayAssignmentTarget(arr) = kind {
        push_bytes(state, ByteSlice::from(b"(array-pattern:".as_slice()));
        push_u64(
            state,
            HashWord(u64::try_from(arr.elements.len()).unwrap_or(u64::MAX)),
        );
        push_byte(state, HashByte(b':'));
        let child_start = scratch.len();
        children::push_children(expressions::wrap_ast_node(kind), len, scratch);
        let child_end = scratch.len();
        stack.push(HashTask::CloseParen);
        stack.push(HashTask::ArrayAssignElems {
            arr,
            elem_idx: 0,
            start: child_start,
            cursor: child_start,
            end: child_end,
        });
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Push one `OxcNode` header into `state` and schedule its children on `stack`.
fn visit_hash_node<'ast>(
    state: &mut ExprShapeState<'_>,
    node: OxcNode<'ast>,
    len: Offset,
    scratch: &mut Vec<OxcNode<'ast>>,
    stack: &mut Vec<HashTask<'ast>>,
) {
    match node.kind {
        OxcKind::Native(kind) => {
            if push_fast_native(state, kind, len, scratch, stack) == Flag::Raised {
                return;
            }
            let name = match schemas::map_node_kind(kind) {
                NodeForm::Emit(emitted) => <&'static str>::from(emitted),
                NodeForm::Transparent => KEY_WRAPPER,
            };
            push_byte(state, HashByte(b'('));
            push_bytes(state, ByteSlice::from(name.as_bytes()));
            let detail = expr_key_detail(kind, state.source, state);
            push_byte(state, HashByte(b':'));
            push_u64(
                state,
                HashWord(u64::try_from(detail.0.len()).unwrap_or(u64::MAX)),
            );
            push_byte(state, HashByte(b':'));
            push_bytes(state, ByteSlice::from(detail.0.as_bytes()));
            if child_emit::is_native_leaf(kind) == Flag::Raised {
                push_byte(state, HashByte(b')'));
                return;
            }
        }
        OxcKind::SyntheticIdentifier(span) => {
            let text = span.source_text(state.source.0);
            push_byte(state, HashByte(b'('));
            push_bytes(
                state,
                ByteSlice::from(<&'static str>::from(node.node).as_bytes()),
            );
            push_byte(state, HashByte(b':'));
            push_u64(
                state,
                HashWord(u64::try_from(text.len()).unwrap_or(u64::MAX)),
            );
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
            push_bytes(
                state,
                ByteSlice::from(<&'static str>::from(node.node).as_bytes()),
            );
            push_byte(state, HashByte(b':'));
            push_u64(state, HashWord(0));
            push_byte(state, HashByte(b':'));
        }
    }
    let start = scratch.len();
    children::push_children(node, len, scratch);
    let end = scratch.len();
    stack.push(HashTask::CloseParen);
    if start < end {
        stack.push(HashTask::ScratchRange {
            start,
            cursor: start,
            end,
        });
    }
}

/// Advance one slot of an `ArrayAssignmentTarget` hash frame.
fn step_array_assign_elems<'ast>(
    state: &mut ExprShapeState<'_>,
    arr: &'ast ArrayAssignmentTarget<'ast>,
    elem_idx: usize,
    range: (usize, usize, usize),
    scratch: &mut Vec<OxcNode<'ast>>,
    stack: &mut Vec<HashTask<'ast>>,
) {
    let (start, cursor, end) = range;
    if let Some(elem) = arr.elements.get(elem_idx) {
        if elem.is_some() {
            if let Some(&child) = scratch.get(cursor) {
                stack.push(HashTask::ArrayAssignElems {
                    arr,
                    elem_idx: elem_idx + 1,
                    start,
                    cursor: cursor + 1,
                    end,
                });
                stack.push(HashTask::Node(child));
            } else {
                stack.push(HashTask::ArrayAssignElems {
                    arr,
                    elem_idx: elem_idx + 1,
                    start,
                    cursor,
                    end,
                });
            }
        } else {
            push_bytes(state, ByteSlice::from(b"(elision)".as_slice()));
            stack.push(HashTask::ArrayAssignElems {
                arr,
                elem_idx: elem_idx + 1,
                start,
                cursor,
                end,
            });
        }
    } else if cursor < end {
        if let Some(&child) = scratch.get(cursor) {
            stack.push(HashTask::ArrayAssignElems {
                arr,
                elem_idx,
                start,
                cursor: cursor + 1,
                end,
            });
            stack.push(HashTask::Node(child));
        } else {
            scratch.truncate(start);
        }
    } else {
        scratch.truncate(start);
    }
}

/// Hash one `OxcNode` subtree iteratively in canonical preorder into `state`.
fn hash_oxc_node<'ast>(
    state: &mut ExprShapeState<'_>,
    root: OxcNode<'ast>,
    len: Offset,
    scratch: &mut Vec<OxcNode<'ast>>,
) {
    let mut stack = Vec::with_capacity(16);
    stack.push(HashTask::Node(root));
    while let Some(task) = stack.pop() {
        match task {
            HashTask::Node(node) => visit_hash_node(state, node, len, scratch, &mut stack),
            HashTask::IdentLeaf(text) => hash_identifier(state, text),
            HashTask::CloseParen => push_byte(state, HashByte(b')')),
            HashTask::ArrayExprElems(elems) => {
                if let Some((first, rest)) = elems.split_first() {
                    if !rest.is_empty() {
                        stack.push(HashTask::ArrayExprElems(rest));
                    }
                    match first {
                        ArrayExpressionElement::Elision(_) => {
                            push_bytes(state, ByteSlice::from(b"(elision)".as_slice()));
                        }
                        ArrayExpressionElement::SpreadElement(spread) => {
                            stack.push(HashTask::Node(expressions::wrap_ast_node(
                                AstKind::SpreadElement(spread),
                            )));
                        }
                        match_expression!(ArrayExpressionElement) => {
                            let inner = AstKind::from_expression(
                                first.to_expression().without_parentheses(),
                            );
                            stack.push(HashTask::Node(expressions::wrap_ast_node(inner)));
                        }
                    }
                }
            }
            HashTask::ArrayPatternElems { pat, idx } => {
                if let Some(elem) = pat.elements.get(idx) {
                    stack.push(HashTask::ArrayPatternElems { pat, idx: idx + 1 });
                    if let Some(binding) = elem {
                        stack.push(HashTask::Node(expressions::wrap_ast_node(
                            children::binding_kind(binding),
                        )));
                    } else {
                        push_bytes(state, ByteSlice::from(b"(elision)".as_slice()));
                    }
                }
            }
            HashTask::ArrayAssignElems {
                arr,
                elem_idx,
                start,
                cursor,
                end,
            } => step_array_assign_elems(
                state,
                arr,
                elem_idx,
                (start, cursor, end),
                scratch,
                &mut stack,
            ),
            HashTask::ScratchRange { start, cursor, end } => {
                if cursor < end {
                    if let Some(&child) = scratch.get(cursor) {
                        stack.push(HashTask::ScratchRange {
                            start,
                            cursor: cursor + 1,
                            end,
                        });
                        stack.push(HashTask::Node(child));
                    } else {
                        scratch.truncate(start);
                    }
                } else {
                    scratch.truncate(start);
                }
            }
        }
    }
}

/// Compute a zero-heap-alloc 128-bit Merkle `ExpressionKey` digest using a reusable scratch buffer.
pub(in super::super) fn expression_key_with<'ast>(
    kind: AstKind<'ast>,
    source: SourceText<'_>,
    len: Offset,
    scratch: &mut Vec<OxcNode<'ast>>,
) -> SyntaxValue {
    let mut state = ExprShapeState::from(source);
    hash_oxc_node(&mut state, expressions::wrap_ast_node(kind), len, scratch);
    let digest = finish_inline(&state);
    let text = std::str::from_utf8(&digest.0).unwrap_or(EMPTY);
    SyntaxValue::Text(text.into())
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
