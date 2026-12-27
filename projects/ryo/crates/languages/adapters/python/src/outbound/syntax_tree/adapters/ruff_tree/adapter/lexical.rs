//! Dedicated zero-flag lexical-only `SyntaxTreeServicePort` for UTF-8-valid Python files with syntax errors.

use super::super::passes::{annotations, facts, token_masks, tokens};
use super::super::schemas;
use super::super::types::{ManifestDiagnostic, SourceText, TokenKindMasks};
use super::TreePoint;
use core::cell::OnceCell;
use core::marker::PhantomData;
use ruff_python_ast::token::Token as RuffToken;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, AnnotationKind, FactBytesMatch, FieldChild, NodeFacts, NodeLookup,
    NodeOperator, OperatorTag, SemanticEdge, SiblingEdges, SyntaxToken,
    TokenKindMasks as TreeTokenKindMasks, TokenSelection,
};
use ryo_language::{ByteSpan, FieldCode, Flag, Instruments, KindBits, Offset, SyntaxProperty};

/// Zero-sized synthetic file-root handle for a lexical-only Python view (zero AST nodes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LexicalRootNode;

/// No-op preorder traversal for [`RuffLexicalOnlyTree`] (visits zero AST productions).
pub(super) struct RuffLexicalPreorderWalk<'a, T, V> {
    /// Phantom borrow of the lexical-only tree view.
    tree: PhantomData<&'a T>,
    /// Phantom mutable borrow of the engine visitor.
    visitor: PhantomData<&'a mut V>,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for RuffLexicalPreorderWalk<'a, T, V> {
    fn from((_, _): (&'a T, &'a mut V)) -> Self {
        Self {
            tree: PhantomData,
            visitor: PhantomData,
        }
    }
}

impl<I, V> PreorderWalkServicePort for RuffLexicalPreorderWalk<'_, RuffLexicalOnlyTree<'_, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<LexicalRootNode>,
{
    fn run(self) -> Result<(), WalkError> {
        Ok(())
    }
}

/// Read-only lexical-only view over a UTF-8-valid Python file whose parser reported syntax errors.
///
/// Exposes only the synthetic file root (zero AST children) together with the raw lexed tokens and
/// comments so syntax-independent file, line, and comment queries still evaluate cleanly while the
/// session returns [`ryo_language::SyntaxAcceptance::Rejected`].
pub(super) struct RuffLexicalOnlyTree<'ast, I> {
    /// Raw lexed token slice from `ruff_python_parser::Parsed<Mod>`.
    tokens: &'ast [RuffToken],
    /// Validated UTF-8 source text.
    source: SourceText<'ast>,
    /// Source byte length for root span.
    source_len: Offset,
    /// Exclusive measurement kit.
    instruments: &'ast I,
    /// Lazily computed exact token presence/adjacency masks over `tokens`.
    token_kinds: OnceCell<TokenKindMasks>,
    /// Lazily materialized file comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
}

impl<'ast, I> RuffLexicalOnlyTree<'ast, I> {
    /// Construct a lexical-only tree view over `tokens` and `source`.
    pub(super) const fn new(
        tokens: &'ast [RuffToken],
        source: SourceText<'ast>,
        source_len: Offset,
        instruments: &'ast I,
    ) -> Self {
        Self {
            tokens,
            source,
            source_len,
            instruments,
            token_kinds: OnceCell::new(),
            comments: OnceCell::new(),
        }
    }

    /// Compute and cache exact lexical token presence and adjacency masks.
    fn masks(&self) -> &TokenKindMasks {
        self.token_kinds.get_or_init(|| {
            let empty_annotations = annotations::empty();
            token_masks::build_token_kind_masks(
                ManifestDiagnostic::Valid,
                self.source,
                self.tokens,
                &empty_annotations,
            )
        })
    }
}

impl<I: Instruments> SyntaxTreeServicePort for RuffLexicalOnlyTree<'_, I> {
    type Node = LexicalRootNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = RuffLexicalPreorderWalk<'a, Self, V>
    where
        Self: 'a;

    #[inline]
    fn root(&self) -> Self::Node {
        LexicalRootNode
    }

    #[inline]
    fn node(&self, _: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: KindBits(u16::MAX),
            field: FieldCode::NO_FIELD,
            tag: OperatorTag::Absent,
            span: ByteSpan {
                start: Offset::from(0_u32),
                end: self.source_len,
            },
        }
    }

    #[inline]
    fn node_kind(&self, _: Self::Node) -> KindBits {
        KindBits(u16::MAX)
    }

    #[inline]
    fn with_fact_bytes<R>(
        &self,
        _: Self::Node,
        property: SyntaxProperty,
        _: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        if facts::is_supported_property(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        Ok(FactBytesMatch::Absent)
    }

    #[inline]
    fn is_leaf(&self, _: Self::Node) -> Flag {
        Flag::Raised
    }

    #[inline]
    fn sibling_edges(&self, _: Self::Node) -> SiblingEdges {
        SiblingEdges::Both
    }

    #[inline]
    fn operator(&self, _: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    #[inline]
    fn children(&self, _: Self::Node, _: &mut Vec<Self::Node>) {}

    #[inline]
    fn field_children(&self, _: Self::Node, _: FieldCode, _: &mut Vec<Self::Node>) {}

    #[inline]
    fn field_child(&self, _: Self::Node, _: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Absent
    }

    fn tokens(&self, _: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        self.file_tokens(selection, out);
    }

    fn span_tokens(
        &self,
        _: Self::Node,
        _: ByteSpan,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        self.file_tokens(selection, out);
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        let empty_annotations = annotations::empty();
        tokens::push_file_tokens(
            self.tokens,
            self.source_len,
            &empty_annotations,
            selection,
            out,
        );
    }

    fn fact(&self, _: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if facts::is_supported_property(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        Ok(SyntaxValue::Absent)
    }

    fn token_fact(
        &self,
        _: Self::Node,
        _: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if facts::is_supported_property(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        Ok(SyntaxValue::Absent)
    }

    fn semantic_diagnostics(&self, _: &mut Vec<ByteSpan>) {}

    #[inline]
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Supported(self.masks().absent_nodes)
    }

    #[inline]
    fn token_kind_masks(&self) -> TreeTokenKindMasks {
        let masks = self.masks();
        TreeTokenKindMasks::supported(masks.present, masks.adjacent)
    }

    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.masks().present[kind]
    }

    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            self.instruments.measure(TreePoint::Comments.into(), || {
                schemas::collect_comments(self.tokens, self.source.0)
            })
        })
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        tokens::logical_line_end(self.tokens, self.source, offset)
    }

    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }

    fn flow_region(&self, _: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn semantic_edge(&self, _: Self::Node, _: SemanticEdge) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn semantic_edge_with_ancestors(
        &self,
        _: Self::Node,
        _: SemanticEdge,
        _: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    #[inline]
    fn has_semantic_edge(&self, _: Self::Node, _: SemanticEdge) -> Flag {
        Flag::Lowered
    }
}
