//! Dedicated zero-flag lexical-only `SyntaxTreeServicePort` for UTF-8-valid Python files with syntax errors.

use super::super::passes::{annotations, facts, token_masks, tokens};
use super::super::schemas;
use super::super::types::{ManifestDiagnostic, SourceText, TokenKindMasks};
use super::TreePoint;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use core::cell::OnceCell;
use ruff_python_ast::token::Token as RuffToken;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, AnnotationKind, FactBytesMatch, FieldChild, KindMask, NodeFacts, NodeInterest,
    NodeLookup, NodeOperator, OperatorTag, SemanticEdge, SiblingEdges, SyntaxToken,
    TokenKindMasks as TreeTokenKindMasks, TokenSelection, WalkDecision,
};
use ryo_language::{ByteSpan, FieldCode, Flag, Instruments, KindBits, Offset, SyntaxProperty};
use strum::IntoEnumIterator as _;

/// Leaf `Node::Module` handle for a lexical-only Python view with zero child productions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LexicalRootNode;

/// Vocabulary `KindBits` for Python's outermost `Node::Module` production.
#[inline]
fn module_kind() -> KindBits {
    syntax_types::kind_bits(Kind::Node(Node::Module))
}

/// Exact absent-node mask for [`RuffLexicalOnlyTree`]: every AST node kind except `Node::Module` is absent.
fn lexical_absent_nodes() -> KindMask {
    let mut mask = KindMask::EMPTY;
    mask.extend(
        Node::iter()
            .filter(|&node| node != Node::Module)
            .map(|node| syntax_types::kind_bits(Kind::Node(node))),
    );
    mask
}

/// Preorder traversal for [`RuffLexicalOnlyTree`] visiting only its leaf `Node::Module` root.
pub(super) struct RuffLexicalPreorderWalk<'a, T, V> {
    /// Borrowed lexical-only tree view.
    tree: &'a T,
    /// Borrowed engine preorder visitor.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for RuffLexicalPreorderWalk<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<I, V> PreorderWalkServicePort for RuffLexicalPreorderWalk<'_, RuffLexicalOnlyTree<'_, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<LexicalRootNode>,
{
    fn run(self) -> Result<(), WalkError> {
        let root = self.tree.root();
        let kind = self.tree.node_kind(root);
        match self.visitor.interest(kind) {
            NodeInterest::Visit => self.visitor.visit_leaf(root, self.tree.node(root)),
            NodeInterest::AncestorsOnly => {
                if self.visitor.enter_ancestor(root, kind)? == WalkDecision::Descend {
                    self.visitor.leave(root);
                }
                Ok(())
            }
            NodeInterest::DescendOnly | NodeInterest::SkipSubtree => Ok(()),
        }
    }
}

/// Read-only lexical-only view over a UTF-8-valid Python file whose parser reported syntax errors.
///
/// Exposes a real leaf `Node::Module` root (`0..source_len`, zero child productions) together with
/// the raw lexed tokens and comments so syntax-independent file, line, token, and comment queries
/// still evaluate cleanly while the session returns [`ryo_language::SyntaxAcceptance::Rejected`].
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

    /// Compute and cache exact lexical token presence, adjacency, and non-module absence masks.
    fn masks(&self) -> &TokenKindMasks {
        self.token_kinds.get_or_init(|| {
            let empty_annotations = annotations::empty();
            let mut masks = token_masks::build_token_kind_masks(
                ManifestDiagnostic::Valid,
                self.source,
                self.tokens,
                &empty_annotations,
            );
            masks.absent_nodes = lexical_absent_nodes();
            masks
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
            kind: module_kind(),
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
        module_kind()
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
