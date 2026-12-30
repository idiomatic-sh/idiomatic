//! Deterministic fake implementation of `SyntaxTreeOutboundPort` for consumer unit tests.

use super::super::interface::SyntaxTreeOutboundPort;
use super::super::types::TomlSessionState;
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind, TomlFileRecognition};
use crate::domain::tokens::types::Token;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirectiveList, SemanticEdge,
    SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks, TokenSelection,
    TokenSignificance,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};

/// Minimal three-node fake TOML syntax tree satisfying `SyntaxTreeServicePort`.
struct FakeTree {
    /// Single synthetic comment token emitted on demand.
    tokens: [SyntaxToken; 1],
    /// Single synthetic comment.
    comments: [RawComment; 1],
}

/// Synthetic node handle in `FakeTree`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum FakeNode {
    /// Synthetic `Document` root.
    Document,
    /// Synthetic `Pair` child.
    Pair,
    /// Synthetic `Table` child.
    Table,
}

/// Bound preorder traversal over `FakeTree`.
struct FakePreorderWalk<'a, V>(&'a FakeTree, &'a mut V);

impl<'a, V> From<(&'a FakeTree, &'a mut V)> for FakePreorderWalk<'a, V> {
    fn from((tree, visitor): (&'a FakeTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<FakeNode>> PreorderWalkServicePort for FakePreorderWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let FakePreorderWalk(tree, visitor) = self;
        let root = tree.root();
        let _interest = (root, visitor.interest(tree.node(root).kind));
        Ok(())
    }
}

impl SyntaxTreeServicePort for FakeTree {
    type Node = FakeNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = FakePreorderWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        FakeNode::Document
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        let (kind, field) = match node {
            FakeNode::Document => (Node::Document, Field::None),
            FakeNode::Pair => (Node::Pair, Field::None),
            FakeNode::Table => (Node::Table, Field::None),
        };
        NodeFacts {
            kind: syntax_types::kind_bits(Kind::Node(kind)),
            field: FieldCode::from(field),
            tag: OperatorTag::Absent,
            span: ByteSpan {
                start: 0_u32.into(),
                end: 1_u32.into(),
            },
        }
    }

    fn is_leaf(&self, node: Self::Node) -> Flag {
        if node == FakeNode::Document {
            Flag::Lowered
        } else {
            Flag::Raised
        }
    }

    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        match node {
            FakeNode::Pair => SiblingEdges::NoPrev,
            FakeNode::Table => SiblingEdges::NoNext,
            FakeNode::Document => SiblingEdges::Neither,
        }
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        if node == FakeNode::Document {
            out.0.push(FakeNode::Pair);
            out.0.push(FakeNode::Table);
        }
    }

    fn field_children(
        &self,
        _node: Self::Node,
        _field: FieldCode,
        _out: &mut NodeList<Self::Node>,
    ) {
    }

    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Absent
    }

    fn tokens(&self, node: Self::Node, _selection: TokenSelection, out: &mut SyntaxTokenList) {
        if node == FakeNode::Document {
            out.0.extend_from_slice(&self.tokens);
        }
    }

    fn fact(&self, _node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if property == SyntaxProperty::DecorationItem {
            Err(WalkError::Unsupported)
        } else {
            Ok(SyntaxValue::Absent)
        }
    }

    fn fact_bytes(
        &self,
        _node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        if property == SyntaxProperty::DecorationItem {
            Err(WalkError::Unsupported)
        } else {
            Ok(SyntaxFactBytes::Absent)
        }
    }

    fn token_fact(
        &self,
        _owner: Self::Node,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn semantic_diagnostics(&self, out: &mut DiagnosticSpanList) {
        out.0.clear();
    }

    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Raised
    }

    fn comments(&self) -> &[RawComment] {
        &self.comments
    }

    fn scoped_directives(&self, out: &mut ScopedDirectiveList) {
        out.0.clear();
    }

    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

    fn binding_nodes(&self, _filter: BindingNodeFilter, out: &mut NodeList<Self::Node>) {
        out.0.clear();
    }

    fn flow_region(&self, _entry: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.node(node).kind
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        _span: ByteSpan,
        selection: TokenSelection,
        out: &mut SyntaxTokenList,
    ) {
        let mut stack = vec![node];
        let mut children = NodeList(Vec::new());
        while let Some(cur) = stack.pop() {
            self.tokens(cur, selection, out);
            if self.is_leaf(cur) == Flag::Lowered {
                children.0.clear();
                self.children(cur, &mut children);
                stack.extend(children.0.iter().rev().copied());
            }
        }
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        self.span_tokens(
            self.root(),
            ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(0_u32),
            },
            selection,
            out,
        );
    }

    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }

    fn semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn semantic_edge_with_ancestors(
        &self,
        _node: Self::Node,
        _edge: SemanticEdge,
        _ancestors: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag {
        Flag::Lowered
    }
}

/// Deterministic fake `SyntaxTreeOutboundPort` double.
pub(crate) struct SyntaxTreeFake;

/// Borrowed session for `SyntaxTreeFake`.
pub(crate) struct FakeSession<'a, C>(&'a mut C);

impl SyntaxTreeOutboundPort for SyntaxTreeFake {
    type Storage = ();

    fn storage(&self) -> Self::Storage {}

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::ALL - SyntaxProperty::DecorationItem,
            token_properties: [SyntaxProperty::StaticName].into_iter().collect(),
            static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
            string_decoded_source: StringDecodedSource::LocalSpan,
            multi_valued_fields: MultiValuedFields::EMPTY,
            escape_introducers: EscapeIntroducers::Backslash,
            binding_target_source: BindingTargetSource::Verbatim,
            scoped_directives: DirectiveSupport::Unsupported,
            binding_root_axis: BindingRootSupport::Unsupported,
        }
    }

    fn provider_identity(&self) -> NameText<'static> {
        NameText::from("toml:fake")
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = FakeSession<'a, C>
    where
        Self: 'a;
}

impl<'a, C> From<(&'a SyntaxTreeFake, TomlSessionState<'a, C, ()>)> for FakeSession<'a, C> {
    fn from((_provider, state): (&'a SyntaxTreeFake, TomlSessionState<'a, C, ()>)) -> Self {
        Self(state.consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for FakeSession<'_, C> {
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        if TomlFileRecognition::from(file) == TomlFileRecognition::Unsupported {
            return Err(WalkError::Unsupported);
        }
        if str::from_utf8(source.into()).is_err() {
            return Err(WalkError::Rejected);
        }
        let span = ByteSpan {
            start: 0_u32.into(),
            end: 7_u32.into(),
        };
        let tree = FakeTree {
            tokens: [SyntaxToken {
                kind: syntax_types::kind_bits(Kind::Token(Token::Comment)),
                field: FieldCode::NO_FIELD,
                span,
                significance: TokenSignificance::Trivia,
            }],
            comments: [RawComment { span, body: span }],
        };
        C::Walk::from((&mut *self.0, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
