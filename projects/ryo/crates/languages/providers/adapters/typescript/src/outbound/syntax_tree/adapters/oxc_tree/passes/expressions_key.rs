//! Canonical 128-bit Merkle `ExpressionKey` hashing over live Oxc AST nodes.

use super::super::constants::{
    BASE64URL_ALPHABET, EMPTY, KEY_ARRAY_EXPR_PREFIX, KEY_ARRAY_PAT_PREFIX, KEY_ASYNC,
    KEY_ASYNC_STAR, KEY_BIGINT, KEY_BLOCK, KEY_CLOSE_COLON, KEY_CONSTRUCTOR, KEY_DOT, KEY_ELISION,
    KEY_EXPRESSION, KEY_GET, KEY_IDENT_PREFIX, KEY_IMPORT_META, KEY_INDEX, KEY_INIT,
    KEY_LITERAL_PREFIX, KEY_MEMBER_PREFIX, KEY_METHOD, KEY_NEW_TARGET, KEY_NUMBER, KEY_OPT_CHAIN,
    KEY_OPT_INDEX, KEY_OPT_PRIVATE, KEY_SET, KEY_STAR, KEY_STRING, KEY_THIS_PREFIX, KEY_WRAPPER,
};
use super::super::schemas;
use super::super::types::{
    ExprShapeState, HashByte, HashWord, InlineDigest, NodeForm, OxcKind, OxcNode, SourceText,
};
use super::{child_emit, children};
use oxc_ast::ast::{
    ArrayAssignmentTarget, ArrayExpressionElement, ArrayPattern, MethodDefinitionKind, PropertyKind,
};
use oxc_ast::{AstKind, match_expression};
use oxc_span::GetSpan as _;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::{Flag, Offset};

/// Convert a slice length to a 64-bit hash word without lossy `.unwrap_or`.
#[inline]
pub(super) fn len_word(len: ArrayElemIdx) -> HashWord {
    match u64::try_from(len.0) {
        Ok(val) => HashWord(val),
        Err(_) => HashWord(u64::MAX),
    }
}

/// Element slot index inside an array pattern or array assignment target.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub(in super::super) struct ArrayElemIdx(usize);

/// Index into `ExprKeyHasher::scratch`.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub(in super::super) struct HashScratchPos(usize);

/// Active slice window `[start..end)` with cursor inside `ExprKeyHasher::scratch`.
#[derive(Clone, Copy)]
pub(in super::super) struct HashScratchRange {
    /// Base offset in `scratch` to truncate back to when done.
    start: HashScratchPos,
    /// Next child index in `scratch`.
    cursor: HashScratchPos,
    /// Exclusive end offset in `scratch`.
    end: HashScratchPos,
}

impl ExprShapeState<'_> {
    /// Mix a single byte into both 64-bit Merkle hash lanes.
    #[inline]
    pub(super) fn push_byte(&mut self, byte: HashByte) {
        self.h0.0 ^= u64::from(byte.0);
        self.h0.0 = self.h0.0.wrapping_mul(0x0000_0100_0000_01b3);
        self.h1.0 = self
            .h1
            .0
            .rotate_left(13)
            .wrapping_add(u64::from(byte.0))
            .wrapping_mul(0xff51_afd7_ed55_8ccd);
    }

    /// Mix a byte slice into both 64-bit Merkle hash lanes.
    #[inline]
    pub(super) fn push_bytes(&mut self, bytes: ByteSlice<'_>) {
        for &byte in <&[u8]>::from(bytes) {
            self.h0.0 ^= u64::from(byte);
            self.h0.0 = self.h0.0.wrapping_mul(0x0000_0100_0000_01b3);
            self.h1.0 = self
                .h1
                .0
                .rotate_left(13)
                .wrapping_add(u64::from(byte))
                .wrapping_mul(0xff51_afd7_ed55_8ccd);
        }
    }

    /// Mix a 64-bit word into both 64-bit Merkle hash lanes.
    #[inline]
    pub(super) fn push_u64(&mut self, word: HashWord) {
        self.push_bytes(ByteSlice::from(word.0.to_le_bytes().as_slice()));
    }

    /// Hash an identifier leaf into `self`.
    #[inline]
    pub(super) fn hash_identifier(&mut self, text: SourceText<'_>) {
        self.push_bytes(ByteSlice::from(KEY_IDENT_PREFIX));
        self.push_u64(len_word(ArrayElemIdx(text.0.len())));
        self.push_byte(HashByte(b':'));
        self.push_bytes(ByteSlice::from(text.0.as_bytes()));
        self.push_byte(HashByte(b')'));
    }

    /// Finalize both 64-bit lanes into a 22-byte inline UTF-8 base64url digest.
    pub(super) fn finish_inline(&self) -> InlineDigest {
        let mut x0 = self.h0.0 ^ (self.h0.0 >> 33_u32);
        x0 = x0.wrapping_mul(0xff51_afd7_ed55_8ccd_u64);
        x0 ^= x0 >> 33_u32;
        let mut x1 = self.h1.0 ^ (self.h1.0 >> 30_u32);
        x1 = x1.wrapping_mul(0xbf58_476d_1ce4_e5b9_u64);
        x1 ^= x1 >> 27_u32;
        let bits: u128 = (u128::from(x0) << 64_u32) | u128::from(x1);
        let mut out = [b'A'; 22];
        for (idx_pos, slot) in out.iter_mut().enumerate() {
            let shift = idx_pos * 6;
            let idx = match usize::try_from((bits >> shift) & 63_u128) {
                Ok(val) => val,
                Err(_) => 0_usize,
            };
            *slot = match BASE64URL_ALPHABET.get(idx) {
                Some(&ch) => ch,
                None => b'A',
            };
        }
        InlineDigest(out)
    }

    /// Extract canonical detail suffix for `ExpressionKey`.
    pub(super) fn expr_key_detail<'a>(
        &mut self,
        kind: AstKind<'a>,
        source: SourceText<'a>,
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
            self.push_byte(HashByte(if expr.prefix { b'p' } else { b's' }));
            return SourceText(expr.operator.as_str());
        }
        if let AstKind::BigIntLiteral(lit) = kind {
            self.push_bytes(ByteSlice::from(KEY_BIGINT.as_bytes()));
            return SourceText(lit.value.as_str());
        }
        if let AstKind::StringLiteral(lit) = kind {
            self.push_bytes(ByteSlice::from(KEY_STRING.as_bytes()));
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
        self.expr_key_member_detail(kind, source)
    }

    /// Extract canonical detail suffix for member, function, and literal `ExpressionKey` nodes.
    fn expr_key_member_detail<'a>(
        &mut self,
        kind: AstKind<'a>,
        source: SourceText<'a>,
    ) -> SourceText<'a> {
        if let AstKind::ObjectProperty(prop) = kind {
            self.push_byte(HashByte(if prop.computed { b'[' } else { b'.' }));
            return SourceText(match prop.kind {
                PropertyKind::Init if prop.method => KEY_METHOD,
                PropertyKind::Init => KEY_INIT,
                PropertyKind::Get => KEY_GET,
                PropertyKind::Set => KEY_SET,
            });
        }
        if let AstKind::MethodDefinition(method) = kind {
            self.push_byte(HashByte(if method.r#static { b's' } else { b'i' }));
            self.push_byte(HashByte(if method.computed { b'[' } else { b'.' }));
            return SourceText(match method.kind {
                MethodDefinitionKind::Constructor => KEY_CONSTRUCTOR,
                MethodDefinitionKind::Method => KEY_METHOD,
                MethodDefinitionKind::Get => KEY_GET,
                MethodDefinitionKind::Set => KEY_SET,
            });
        }
        if let AstKind::PropertyDefinition(prop) = kind {
            self.push_byte(HashByte(if prop.r#static { b's' } else { b'i' }));
            return SourceText(if prop.computed { KEY_INDEX } else { KEY_DOT });
        }
        if let AstKind::AccessorProperty(prop) = kind {
            self.push_byte(HashByte(if prop.r#static { b's' } else { b'i' }));
            return SourceText(if prop.computed { KEY_INDEX } else { KEY_DOT });
        }
        if let AstKind::ArrowFunctionExpression(func) = kind {
            self.push_byte(HashByte(if func.r#async { b'a' } else { b's' }));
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
}

/// Explicit stack frame for iterative canonical preorder `ExpressionKey` hashing.
pub(in super::super) enum HashTask<'ast> {
    /// Hash one `OxcNode` subtree.
    Node(OxcNode<'ast>),
    /// Hash a borrowed identifier leaf text directly.
    IdentLeaf(SourceText<'ast>),
    /// Emit a closing `)` delimiter for a composite node.
    CloseParen,
    /// Remaining `ArrayExpression` elements hashed left-to-right.
    ArrayExprElems(&'ast [ArrayExpressionElement<'ast>]),
    /// Remaining `ArrayPattern` elements hashed left-to-right starting at `idx`.
    ArrayPatternElems {
        /// Owning `ArrayPattern`.
        pat: &'ast ArrayPattern<'ast>,
        /// Next element index to hash.
        idx: ArrayElemIdx,
    },
    /// Remaining `ArrayAssignmentTarget` elements and trailing rest children.
    ArrayAssignElems {
        /// Owning `ArrayAssignmentTarget`.
        arr: &'ast ArrayAssignmentTarget<'ast>,
        /// Next element slot index in `arr.elements`.
        elem_idx: ArrayElemIdx,
        /// Slice window in `scratch`.
        range: HashScratchRange,
    },
    /// Remaining general children in `scratch[start..end]` starting at `cursor`.
    ScratchRange(HashScratchRange),
}

/// Upper bound on retained child-enumeration scratch capacity during `ExpressionKey` hashing.
const SCRATCH_RETAIN_CAP: usize = 256_usize;

/// Bundled reusable child and traversal-stack buffers for zero-alloc `ExpressionKey` hashing.
pub(in super::super) struct ExprKeyBuffers<'a, 'ast> {
    /// Reusable child-enumeration scratch buffer.
    pub(in super::super) scratch: &'a mut Vec<OxcNode<'ast>>,
    /// Reusable explicit traversal worklist stack.
    pub(in super::super) stack: &'a mut Vec<HashTask<'ast>>,
}

/// Cohesive iterative preorder `ExpressionKey` hasher over live Oxc AST nodes.
struct ExprKeyHasher<'src, 'buf, 'ast> {
    /// Active 128-bit Merkle hash state.
    state: ExprShapeState<'src>,
    /// Source byte length for child enumeration.
    len: Offset,
    /// Reusable child-enumeration scratch buffer.
    scratch: &'buf mut Vec<OxcNode<'ast>>,
    /// Explicit iterative traversal stack.
    stack: &'buf mut Vec<HashTask<'ast>>,
}

impl<'ast> ExprKeyHasher<'_, '_, 'ast> {
    /// Push fast-path native `AstKind` hash work onto `self.stack` (returning `Flag::Raised` when handled).
    fn push_fast_native(&mut self, kind: AstKind<'ast>) -> Flag {
        if let AstKind::ParenthesizedExpression(paren) = kind {
            let inner = AstKind::from_expression(paren.expression.without_parentheses());
            self.stack
                .push(HashTask::Node(child_emit::wrap_ast_node(inner)));
            return Flag::Raised;
        }
        if let AstKind::IdentifierReference(ident) = kind {
            self.state.hash_identifier(SourceText(ident.name.as_str()));
            return Flag::Raised;
        }
        if let AstKind::IdentifierName(ident) = kind {
            self.state.hash_identifier(SourceText(ident.name.as_str()));
            return Flag::Raised;
        }
        if matches!(kind, AstKind::ThisExpression(_)) {
            self.state.push_bytes(ByteSlice::from(KEY_THIS_PREFIX));
            self.state.push_u64(HashWord(0));
            self.state.push_bytes(ByteSlice::from(KEY_CLOSE_COLON));
            return Flag::Raised;
        }
        if let AstKind::StaticMemberExpression(mem) = kind {
            let op = if mem.optional { KEY_OPT_CHAIN } else { KEY_DOT };
            self.state.push_bytes(ByteSlice::from(KEY_MEMBER_PREFIX));
            self.state.push_u64(len_word(ArrayElemIdx(op.len())));
            self.state.push_byte(HashByte(b':'));
            self.state.push_bytes(ByteSlice::from(op.as_bytes()));
            let obj = AstKind::from_expression(mem.object.without_parentheses());
            self.stack.push(HashTask::CloseParen);
            self.stack
                .push(HashTask::IdentLeaf(SourceText(mem.property.name.as_str())));
            self.stack
                .push(HashTask::Node(child_emit::wrap_ast_node(obj)));
            return Flag::Raised;
        }
        if let AstKind::NumericLiteral(lit) = kind {
            self.state.push_bytes(ByteSlice::from(KEY_LITERAL_PREFIX));
            self.state
                .push_bytes(ByteSlice::from(KEY_NUMBER.as_bytes()));
            self.state.push_u64(HashWord(lit.value.to_bits()));
            self.state.push_byte(HashByte(b')'));
            return Flag::Raised;
        }
        Flag::Lowered
    }

    /// Push array expression, pattern, and assignment target hash work preserving elided hole slots.
    fn push_array_native(&mut self, kind: AstKind<'ast>) -> Flag {
        if let AstKind::ArrayExpression(arr) = kind {
            self.state
                .push_bytes(ByteSlice::from(KEY_ARRAY_EXPR_PREFIX));
            self.state
                .push_u64(len_word(ArrayElemIdx(arr.elements.len())));
            self.state.push_byte(HashByte(b':'));
            self.stack.push(HashTask::CloseParen);
            if !arr.elements.is_empty() {
                self.stack.push(HashTask::ArrayExprElems(&arr.elements));
            }
            return Flag::Raised;
        }
        if let AstKind::ArrayPattern(pat) = kind {
            self.state.push_bytes(ByteSlice::from(KEY_ARRAY_PAT_PREFIX));
            self.state
                .push_u64(len_word(ArrayElemIdx(pat.elements.len())));
            self.state.push_byte(HashByte(b':'));
            self.stack.push(HashTask::CloseParen);
            if let Some(rest) = pat.rest.as_deref() {
                self.stack.push(HashTask::Node(child_emit::wrap_ast_node(
                    AstKind::BindingRestElement(rest),
                )));
            }
            if !pat.elements.is_empty() {
                self.stack.push(HashTask::ArrayPatternElems {
                    pat,
                    idx: ArrayElemIdx(0),
                });
            }
            return Flag::Raised;
        }
        if let AstKind::ArrayAssignmentTarget(arr) = kind {
            self.state.push_bytes(ByteSlice::from(KEY_ARRAY_PAT_PREFIX));
            self.state
                .push_u64(len_word(ArrayElemIdx(arr.elements.len())));
            self.state.push_byte(HashByte(b':'));
            let child_start = self.scratch.len();
            children::push_children(child_emit::wrap_ast_node(kind), self.len, self.scratch);
            let child_end = self.scratch.len();
            self.stack.push(HashTask::CloseParen);
            self.stack.push(HashTask::ArrayAssignElems {
                arr,
                elem_idx: ArrayElemIdx(0),
                range: HashScratchRange {
                    start: HashScratchPos(child_start),
                    cursor: HashScratchPos(child_start),
                    end: HashScratchPos(child_end),
                },
            });
            return Flag::Raised;
        }
        Flag::Lowered
    }

    /// Push one `OxcNode` header into `self.state` and schedule its children on `self.stack`.
    fn visit_hash_node(&mut self, node: OxcNode<'ast>) {
        match node.kind {
            OxcKind::Native(kind) => {
                if self.push_fast_native(kind) == Flag::Raised
                    || self.push_array_native(kind) == Flag::Raised
                {
                    return;
                }
                let name = match schemas::map_node_kind(kind) {
                    NodeForm::Emit(emitted) => <&'static str>::from(emitted),
                    NodeForm::Transparent => KEY_WRAPPER,
                };
                self.state.push_byte(HashByte(b'('));
                self.state.push_bytes(ByteSlice::from(name.as_bytes()));
                let source = self.state.source;
                let detail = self.state.expr_key_detail(kind, source);
                self.state.push_byte(HashByte(b':'));
                self.state.push_u64(len_word(ArrayElemIdx(detail.0.len())));
                self.state.push_byte(HashByte(b':'));
                self.state.push_bytes(ByteSlice::from(detail.0.as_bytes()));
                if child_emit::is_native_leaf(kind) == Flag::Raised {
                    self.state.push_byte(HashByte(b')'));
                    return;
                }
            }
            OxcKind::SyntheticIdentifier(span) => {
                let text = span.source_text(self.state.source.0);
                self.state.push_byte(HashByte(b'('));
                self.state
                    .push_bytes(ByteSlice::from(<&'static str>::from(node.node).as_bytes()));
                self.state.push_byte(HashByte(b':'));
                self.state.push_u64(len_word(ArrayElemIdx(text.len())));
                self.state.push_byte(HashByte(b':'));
                self.state.push_bytes(ByteSlice::from(text.as_bytes()));
                self.state.push_byte(HashByte(b')'));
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
                self.state.push_byte(HashByte(b'('));
                self.state
                    .push_bytes(ByteSlice::from(<&'static str>::from(node.node).as_bytes()));
                self.state.push_byte(HashByte(b':'));
                self.state.push_u64(HashWord(0));
                self.state.push_byte(HashByte(b':'));
            }
        }
        let start = self.scratch.len();
        children::push_children(node, self.len, self.scratch);
        let end = self.scratch.len();
        self.stack.push(HashTask::CloseParen);
        if start < end {
            self.stack.push(HashTask::ScratchRange(HashScratchRange {
                start: HashScratchPos(start),
                cursor: HashScratchPos(start),
                end: HashScratchPos(end),
            }));
        }
    }

    /// Advance one slot of an `ArrayAssignmentTarget` hash frame.
    fn step_array_assign_elems(
        &mut self,
        arr: &'ast ArrayAssignmentTarget<'ast>,
        elem_idx: ArrayElemIdx,
        range: HashScratchRange,
    ) {
        let HashScratchRange { start, cursor, end } = range;
        if let Some(elem) = arr.elements.get(elem_idx.0) {
            if elem.is_some() {
                if let Some(&child) = self.scratch.get(cursor.0) {
                    self.stack.push(HashTask::ArrayAssignElems {
                        arr,
                        elem_idx: ArrayElemIdx(elem_idx.0 + 1),
                        range: HashScratchRange {
                            start,
                            cursor: HashScratchPos(cursor.0 + 1),
                            end,
                        },
                    });
                    self.stack.push(HashTask::Node(child));
                } else {
                    self.stack.push(HashTask::ArrayAssignElems {
                        arr,
                        elem_idx: ArrayElemIdx(elem_idx.0 + 1),
                        range,
                    });
                }
            } else {
                self.state.push_bytes(ByteSlice::from(KEY_ELISION));
                self.stack.push(HashTask::ArrayAssignElems {
                    arr,
                    elem_idx: ArrayElemIdx(elem_idx.0 + 1),
                    range,
                });
            }
        } else if cursor.0 < end.0 {
            if let Some(&child) = self.scratch.get(cursor.0) {
                self.stack.push(HashTask::ArrayAssignElems {
                    arr,
                    elem_idx,
                    range: HashScratchRange {
                        start,
                        cursor: HashScratchPos(cursor.0 + 1),
                        end,
                    },
                });
                self.stack.push(HashTask::Node(child));
            } else {
                self.scratch.truncate(start.0);
                if self.scratch.capacity() > SCRATCH_RETAIN_CAP {
                    self.scratch.shrink_to(SCRATCH_RETAIN_CAP);
                }
            }
        } else {
            self.scratch.truncate(start.0);
            if self.scratch.capacity() > SCRATCH_RETAIN_CAP {
                self.scratch.shrink_to(SCRATCH_RETAIN_CAP);
            }
        }
    }
    /// Drain `self.stack` iteratively until the entire expression subtree has been hashed.
    fn drain_stack(&mut self) {
        while let Some(task) = self.stack.pop() {
            match task {
                HashTask::Node(node) => self.visit_hash_node(node),
                HashTask::IdentLeaf(text) => self.state.hash_identifier(text),
                HashTask::CloseParen => self.state.push_byte(HashByte(b')')),
                HashTask::ArrayExprElems(elems) => {
                    if let Some((first, rest)) = elems.split_first() {
                        if !rest.is_empty() {
                            self.stack.push(HashTask::ArrayExprElems(rest));
                        }
                        match first {
                            ArrayExpressionElement::Elision(_) => {
                                self.state.push_bytes(ByteSlice::from(KEY_ELISION));
                            }
                            ArrayExpressionElement::SpreadElement(spread) => {
                                self.stack.push(HashTask::Node(child_emit::wrap_ast_node(
                                    AstKind::SpreadElement(spread),
                                )));
                            }
                            match_expression!(ArrayExpressionElement) => {
                                let inner = AstKind::from_expression(
                                    first.to_expression().without_parentheses(),
                                );
                                self.stack
                                    .push(HashTask::Node(child_emit::wrap_ast_node(inner)));
                            }
                        }
                    }
                }
                HashTask::ArrayPatternElems { pat, idx } => {
                    if let Some(elem) = pat.elements.get(idx.0) {
                        self.stack.push(HashTask::ArrayPatternElems {
                            pat,
                            idx: ArrayElemIdx(idx.0 + 1),
                        });
                        if let Some(binding) = elem {
                            self.stack.push(HashTask::Node(child_emit::wrap_ast_node(
                                children::binding_kind(binding),
                            )));
                        } else {
                            self.state.push_bytes(ByteSlice::from(KEY_ELISION));
                        }
                    }
                }
                HashTask::ArrayAssignElems {
                    arr,
                    elem_idx,
                    range,
                } => self.step_array_assign_elems(arr, elem_idx, range),
                HashTask::ScratchRange(HashScratchRange { start, cursor, end }) => {
                    if cursor.0 < end.0 {
                        if let Some(&child) = self.scratch.get(cursor.0) {
                            self.stack.push(HashTask::ScratchRange(HashScratchRange {
                                start,
                                cursor: HashScratchPos(cursor.0 + 1),
                                end,
                            }));
                            self.stack.push(HashTask::Node(child));
                        } else {
                            self.scratch.truncate(start.0);
                        }
                    } else {
                        self.scratch.truncate(start.0);
                    }
                }
            }
        }
    }
}

/// Compute a zero-heap-alloc 128-bit inline `ExpressionKey` digest using reusable buffers.
pub(in super::super) fn expression_key_digest<'ast>(
    mut kind: AstKind<'ast>,
    source: SourceText<'_>,
    len: Offset,
    buffers: &mut ExprKeyBuffers<'_, 'ast>,
) -> InlineDigest {
    while let AstKind::ParenthesizedExpression(paren) = kind {
        kind = AstKind::from_expression(paren.expression.without_parentheses());
    }
    let mut state = ExprShapeState::from(source);
    if let AstKind::IdentifierReference(ident) = kind {
        state.hash_identifier(SourceText(ident.name.as_str()));
        return state.finish_inline();
    }
    if let AstKind::IdentifierName(ident) = kind {
        state.hash_identifier(SourceText(ident.name.as_str()));
        return state.finish_inline();
    }
    if matches!(kind, AstKind::ThisExpression(_)) {
        state.push_bytes(ByteSlice::from(KEY_THIS_PREFIX));
        state.push_u64(HashWord(0));
        state.push_bytes(ByteSlice::from(KEY_CLOSE_COLON));
        return state.finish_inline();
    }
    if let AstKind::NumericLiteral(lit) = kind {
        state.push_bytes(ByteSlice::from(KEY_LITERAL_PREFIX));
        state.push_bytes(ByteSlice::from(KEY_NUMBER.as_bytes()));
        state.push_u64(HashWord(lit.value.to_bits()));
        state.push_byte(HashByte(b')'));
        return state.finish_inline();
    }
    buffers.stack.clear();
    if buffers.stack.capacity() > SCRATCH_RETAIN_CAP {
        buffers.stack.shrink_to(SCRATCH_RETAIN_CAP);
    }
    let mut hasher = ExprKeyHasher {
        state,
        len,
        scratch: buffers.scratch,
        stack: buffers.stack,
    };
    hasher
        .stack
        .push(HashTask::Node(child_emit::wrap_ast_node(kind)));
    hasher.drain_stack();
    hasher.state.finish_inline()
}

/// Compute a zero-heap-alloc 128-bit Merkle `ExpressionKey` `SyntaxValue` using reusable buffers.
pub(in super::super) fn expression_key_with<'ast>(
    kind: AstKind<'ast>,
    source: SourceText<'_>,
    len: Offset,
    buffers: &mut ExprKeyBuffers<'_, 'ast>,
) -> SyntaxValue {
    let digest = expression_key_digest(kind, source, len, buffers);
    let text = std::str::from_utf8(&digest.0).unwrap_or(EMPTY);
    SyntaxValue::Text(text.into())
}
