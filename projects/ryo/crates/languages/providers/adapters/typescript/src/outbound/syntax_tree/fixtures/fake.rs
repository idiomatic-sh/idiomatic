//! Deterministic fake implementation of `SyntaxTreeOutboundPort` for consumer unit tests.

use super::super::interface::SyntaxTreeOutboundPort;
use super::super::types::SessionState;
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{
    self as syntax_types, Dialect, DialectResolution, Kind, ScriptPath,
};
use crate::domain::tokens::types::Token;
use ryo_language::author::types::{ByteSlice, SourcePath};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    FileFlow, FlowRegion, RawComment, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirectiveList,
    SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks,
    TokenSelection, TokenSignificance,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::types::ProviderIdentity;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{
    ByteSpan, Count, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use std::rc::Rc;

/// Minimal two-node fake syntax tree satisfying `SyntaxTreeServicePort`.
struct FakeTree {
    /// Single synthetic token.
    tokens: [SyntaxToken; 1],
    /// Single synthetic comment.
    comments: [RawComment; 1],
    /// Empty flow region.
    flow: FlowRegion,
}

/// Synthetic node handle in `FakeTree`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum FakeNode {
    /// Synthetic `Program` root.
    Program,
    /// Synthetic `VariableDeclaration` child.
    VarDecl,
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
    type Node = FakeNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = FakePreorderWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        FakeNode::Program
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        let (kind, field) = match node {
            FakeNode::Program => (Node::Program, Field::None),
            FakeNode::VarDecl => (Node::VariableDeclaration, Field::Body),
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
        if node == FakeNode::VarDecl {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        if let SyntaxValue::Text(text) = self.fact(node, property)? {
            Ok(SyntaxFactBytes::Text(text))
        } else {
            Ok(SyntaxFactBytes::Absent)
        }
    }

    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Neither
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        if node == FakeNode::Program {
            out.0.push(FakeNode::VarDecl);
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        if node == FakeNode::Program && self.node(FakeNode::VarDecl).field == field {
            out.0.push(FakeNode::VarDecl);
        }
    }

    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Multiple
    }

    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, out: &mut SyntaxTokenList) {
        out.0.extend_from_slice(&self.tokens);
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

    fn scoped_directives(&self, out: &mut ScopedDirectiveList) {
        out.0.clear();
    }

    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

    fn binding_nodes(&self, _filter: BindingNodeFilter, out: &mut NodeList<Self::Node>) {
        out.0.clear();
    }

    fn token_fact(
        &self,
        _owner: Self::Node,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn semantic_diagnostics(&self, _out: &mut DiagnosticSpanList) {}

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

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from("typescript:fake")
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

impl<'a, C> From<(&'a SyntaxTreeFake, SessionState<'a, C, ()>)> for FakeSession<'a, C> {
    fn from((_provider, state): (&'a SyntaxTreeFake, SessionState<'a, C, ()>)) -> Self {
        Self(state.consumer)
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
            flow: FlowRegion {
                graph: Rc::new(FileFlow {
                    blocks: Vec::new(),
                    sites: Vec::new(),
                }),
                entry: Count::ZERO,
            },
        };
        C::Walk::from((&mut *self.0, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
