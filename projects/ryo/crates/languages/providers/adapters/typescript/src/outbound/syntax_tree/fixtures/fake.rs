//! Deterministic fake implementation of `SyntaxTreeOutboundPort` for consumer unit tests.

use super::super::interface::SyntaxTreeOutboundPort;
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{
    self as syntax_types, Dialect, DialectResolution, Kind, ScriptPath,
};
use crate::domain::tokens::types::Token;
use ryo_language::author::types::{ByteSlice, SourcePath};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, FactBytesMatch, FieldChild, FileSemanticSummary, NodeFacts, NodeInterest,
    NodeLookup, NodeOperator, OperatorTag, ScopedDirective, SemanticEdge, SiblingEdges,
    SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};

/// Minimal two-node fake syntax tree satisfying `SyntaxTreeServicePort`.
struct FakeTree {
    /// Single synthetic token.
    tokens: [SyntaxToken; 1],
    /// Single synthetic comment.
    comments: [RawComment; 1],
    /// Empty flow region.
    flow: FlowRegion,
}

/// Bound preorder traversal over `FakeTree`.
struct FakePreorderWalk<'a, V>(&'a FakeTree, &'a mut V);

impl<'a, V> From<(&'a FakeTree, &'a mut V)> for FakePreorderWalk<'a, V> {
    fn from((tree, visitor): (&'a FakeTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<u8>> PreorderWalkServicePort for FakePreorderWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let FakePreorderWalk(tree, visitor) = self;
        let root = tree.root();
        let facts = tree.node(root);
        match visitor.interest(facts.kind) {
            NodeInterest::SkipSubtree
            | NodeInterest::DescendOnly
            | NodeInterest::AncestorsOnly
            | NodeInterest::Visit => Ok(()),
        }
    }
}

impl SyntaxTreeServicePort for FakeTree {
    type Node = u8;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = FakePreorderWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        0_u8
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        let (kind, field) = match node {
            0_u8 => (Node::Program, Field::None),
            _ => (Node::VariableDeclaration, Field::Body),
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
        if node == 1_u8 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn with_fact_bytes<R>(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        match self.fact(node, property)? {
            SyntaxValue::Text(text) => Ok(FactBytesMatch::Found(inspect(text.as_bytes()))),
            SyntaxValue::Absent
            | SyntaxValue::Number(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::Expression(_)
            | SyntaxValue::FloatOrder { .. }
            | SyntaxValue::Items(_) => Ok(FactBytesMatch::Absent),
        }
    }

    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Neither
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        if node == 0_u8 {
            out.push(1_u8);
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        if node == 0_u8 && self.node(1_u8).field == field {
            out.push(1_u8);
        }
    }

    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Multiple
    }

    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        out.extend_from_slice(&self.tokens);
    }

    fn fact(&self, _node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if property == SyntaxProperty::DecorationItem {
            Err(WalkError::Unsupported)
        } else {
            Ok(SyntaxValue::Absent)
        }
    }

    fn comments(&self) -> &[RawComment] {
        &self.comments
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
        out: &mut Vec<SyntaxToken>,
    ) {
        ryo_language::walk::concepts::syntax_tree::service::collect_span_tokens(
            self, node, selection, out,
        );
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        ryo_language::walk::concepts::syntax_tree::service::collect_file_tokens(
            self, selection, out,
        );
    }

    fn absent_node_mask(
        &self,
    ) -> ryo_language::walk::concepts::syntax_tree::schema::AbsentNodeMask {
        ryo_language::walk::concepts::syntax_tree::schema::AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(
        &self,
    ) -> ryo_language::walk::concepts::syntax_tree::schema::TokenKindMasks {
        ryo_language::walk::concepts::syntax_tree::schema::TokenKindMasks::UNSUPPORTED
    }

    fn semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn semantic_edge_with_ancestors(
        &self,
        _node: Self::Node,
        _edge: SemanticEdge,
        _ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag {
        Flag::Lowered
    }

    fn scoped_directives(&self, out: &mut Vec<ScopedDirective>) {
        out.clear();
    }

    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

    fn binding_nodes(&self, _filter: BindingNodeFilter, out: &mut Vec<Self::Node>) {
        out.clear();
    }

    fn token_fact(
        &self,
        _owner: Self::Node,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}

    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Raised
    }

    fn flow_region(&self, _entry: Self::Node) -> Result<FlowRegion, WalkError> {
        Ok(self.flow.clone())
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
            supported_properties: SyntaxPropertyMask::EMPTY,
            token_properties: SyntaxPropertyMask::EMPTY,
            static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
            string_decoded_source: StringDecodedSource::LocalSpan,
            multi_valued_fields: MultiValuedFields::EMPTY,
            escape_introducers: EscapeIntroducers::Backslash,
            binding_target_source: BindingTargetSource::MayBeSynthetic,
            scoped_directives: DirectiveSupport::Unsupported,
            binding_root_axis: BindingRootSupport::Unsupported,
        }
    }

    fn provider_identity(&self) -> String {
        String::from("typescript:fake")
    }

    fn dialect(&self, file: NameText<'_>) -> Result<Dialect, WalkError> {
        match DialectResolution::from(ScriptPath(SourcePath::from(<&str>::from(file)))) {
            DialectResolution::Matched(dialect) => Ok(dialect),
            DialectResolution::Unknown => Err(WalkError::Unsupported),
        }
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = FakeSession<'a, C>
    where
        Self: 'a;
}

impl<'a, C> From<(&'a SyntaxTreeFake, &'a mut C, &'a mut ())> for FakeSession<'a, C> {
    fn from((_provider, consumer, ()): (&'a SyntaxTreeFake, &'a mut C, &'a mut ())) -> Self {
        Self(consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for FakeSession<'_, C> {
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        if str::from_utf8(source.into()).is_err() {
            return Err(WalkError::Rejected);
        }
        debug_assert!(<&str>::from(file).len() < usize::MAX);
        let span = ByteSpan {
            start: 0_u32.into(),
            end: 1_u32.into(),
        };
        let tree = FakeTree {
            tokens: [SyntaxToken {
                kind: syntax_types::kind_bits(Kind::Token(Token::Keyword)),
                field: FieldCode::NO_FIELD,
                span,
                significance: TokenSignificance::Significant,
            }],
            comments: [RawComment { span, body: span }],
            flow: FlowRegion::empty(),
        };
        C::Walk::from((&mut *self.0, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
