//! Bound provider, consumer, and lazy read-only syntax tree contract test.

use super::interface::{SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort};
use super::types::{ProviderIdentity, TreeSessionContext};
use crate::author::types::ByteSlice;
use crate::connection::concepts::vocabulary::constants::EMPTY_WALK_VOCABULARY;
use crate::connection::concepts::vocabulary::types::WalkVocabulary;
use crate::connection::errors::WalkError;
use crate::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use crate::walk::concepts::syntax_stream::schema::{FileFlow, FlowRegion, RawComment, SyntaxValue};
use crate::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use crate::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, EMPTY_KIND_MASK, FieldChild,
    FileSemanticSummary, NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, OperatorTag,
    ScopedDirectiveList, SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList,
    TokenKindMasks, TokenSelection, TokenSignificance, UNSUPPORTED_TOKEN_KIND_MASKS, WalkDecision,
};
use crate::walk::fixtures::token_collector;
use crate::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use crate::{
    BindingRootSupport, BindingTargetSource, ByteSpan, Count, DirectiveSupport, EscapeIntroducers,
    FieldCode, Flag, KindBits, MultiValuedFields, NameText, Offset, ProviderCapabilities,
    RawNameNormalization, StringDecodedSource, SyntaxAcceptance, SyntaxProperty,
    SyntaxPropertyMask,
};
use std::cell::{Cell, OnceCell};
use std::rc::Rc;
use crate::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use crate::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct TestNode(usize);

struct SampleTree<'a> {
    nodes: [NodeFacts; 2],
    span: ByteSpan,
    tokens: OnceCell<Vec<SyntaxToken>>,
    comments: OnceCell<Vec<RawComment>>,
    flow: OnceCell<FlowRegion>,
    token_builds: &'a Cell<usize>,
    comment_builds: &'a Cell<usize>,
    flow_builds: &'a Cell<usize>,
    fact_queries: &'a Cell<usize>,
    source: &'a [u8],
}

struct SamplePreorderWalk<'a, 't, V>(&'a SampleTree<'t>, &'a mut V);

impl<'a, 't, V> From<(&'a SampleTree<'t>, &'a mut V)> for SamplePreorderWalk<'a, 't, V> {
    fn from((tree, visitor): (&'a SampleTree<'t>, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<TestNode>> PreorderWalkServicePort
    for SamplePreorderWalk<'_, '_, V>
{
    fn run(self) -> Result<(), WalkError> {
        let mut stack = vec![(TestNode(0_usize), false)];
        let mut kids = NodeList(Vec::new());
        while let Some((node, leaving)) = stack.pop() {
            if leaving {
                self.1.leave(node);
                continue;
            }
            let facts = self.0.node(node);
            let descend = match self.1.interest(facts.kind) {
                NodeInterest::SkipSubtree => false,
                NodeInterest::DescendOnly => true,
                NodeInterest::AncestorsOnly if self.0.is_leaf(node) == Flag::Raised => false,
                NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                    let ok = self.1.enter(node, facts)? != WalkDecision::SkipSubtree;
                    if ok {
                        stack.push((node, true));
                    }
                    ok
                }
            };
            if descend {
                kids.0.clear();
                self.0.children(node, &mut kids);
                for &child in kids.0.iter().rev() {
                    stack.push((child, false));
                }
            }
        }
        Ok(())
    }
}

impl<'t> SyntaxTreeServicePort for SampleTree<'t> {
    type Node = TestNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = SamplePreorderWalk<'a, 't, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        TestNode(0)
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        self.nodes[node.0]
    }

    fn is_leaf(&self, _node: Self::Node) -> Flag {
        Flag::Lowered
    }

    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Both
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        if node.0 == 0 {
            out.0.push(TestNode(1));
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        if node.0 == 0 && self.node(TestNode(1)).field == field {
            out.0.push(TestNode(1));
        }
    }

    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Multiple
    }

    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, out: &mut SyntaxTokenList) {
        let cached = self.tokens.get_or_init(|| {
            self.token_builds.set(self.token_builds.get() + 1);
            vec![SyntaxToken {
                kind: KindBits(8),
                field: FieldCode::NO_FIELD,
                span: self.span,
                significance: TokenSignificance::Significant,
            }]
        });
        out.0.extend_from_slice(cached);
    }

    fn fact_bytes(
        &self,
        _node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        self.fact_queries.set(self.fact_queries.get() + 1);
        if property == SyntaxProperty::StaticName {
            return Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(self.source)));
        }
        Err(WalkError::Library)
    }

    fn fact(&self, _node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        self.fact_queries.set(self.fact_queries.get() + 1);
        if property == SyntaxProperty::StaticName {
            return Ok(SyntaxValue::Text(
                String::from_utf8_lossy(self.source).as_ref().into(),
            ));
        }
        Err(WalkError::Library)
    }

    fn comments(&self) -> &[RawComment] {
        self.comments
            .get_or_init(|| {
                self.comment_builds.set(self.comment_builds.get() + 1);
                Vec::new()
            })
            .as_slice()
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    fn scoped_directives(&self, _: &mut ScopedDirectiveList) {}

    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

    fn binding_nodes(&self, _: BindingNodeFilter, _: &mut NodeList<Self::Node>) {}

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
        Ok(self
            .flow
            .get_or_init(|| {
                self.flow_builds.set(self.flow_builds.get() + 1);
                FlowRegion {
                    graph: Rc::new(FileFlow {
                        blocks: Vec::new(),
                        sites: Vec::new(),
                    }),
                    entry: Count::ZERO,
                }
            })
            .clone())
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
        token_collector::collect_span_tokens(self, node, selection, out);
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        token_collector::collect_file_tokens(self, selection, out);
    }

    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        UNSUPPORTED_TOKEN_KIND_MASKS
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

struct SampleProvider {
    root_kind: KindBits,
    token_builds: Cell<usize>,
    comment_builds: Cell<usize>,
    flow_builds: Cell<usize>,
    fact_queries: Cell<usize>,
}
struct SampleStorage(usize);
struct SampleSession<'a, C>(&'a SampleProvider, &'a mut C, &'a mut SampleStorage);

impl SyntaxTreeProviderServicePort for SampleProvider {
    type Storage = SampleStorage;

    fn storage(&self) -> Self::Storage {
        SampleStorage(0)
    }

    fn grammar(&self) -> WalkVocabulary {
        EMPTY_WALK_VOCABULARY
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::ALL,
            token_properties: SyntaxPropertyMask::ALL,
            static_name_raw_bytes: RawNameNormalization::Normalized,
            string_decoded_source: StringDecodedSource::LocalSpan,
            multi_valued_fields: MultiValuedFields::EMPTY,
            escape_introducers: EscapeIntroducers::None,
            binding_target_source: BindingTargetSource::MayBeSynthetic,
            scoped_directives: DirectiveSupport::Unsupported,
            binding_root_axis: BindingRootSupport::Unsupported,
        }
    }

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from("test:sample")
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = SampleSession<'a, C>
    where
        Self: 'a;
}

impl<'a, C> From<(&'a SampleProvider, TreeSessionContext<'a, C, SampleStorage>)>
    for SampleSession<'a, C>
{
    fn from(
        (provider, context): (&'a SampleProvider, TreeSessionContext<'a, C, SampleStorage>),
    ) -> Self {
        Self(provider, context.consumer, context.storage)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for SampleSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let bytes = <&[u8]>::from(source);
        let end = u32::try_from(bytes.len()).map_err(|_error| WalkError::Library)?;
        self.2.0 += 1;
        let span = ByteSpan {
            start: 0_u32.into(),
            end: end.into(),
        };
        let tree = SampleTree {
            nodes: [
                NodeFacts {
                    kind: self.0.root_kind,
                    field: FieldCode(0),
                    tag: OperatorTag::Absent,
                    span,
                },
                NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(3),
                    tag: OperatorTag::Kind(KindBits(5)),
                    span,
                },
            ],
            span,
            tokens: OnceCell::new(),
            comments: OnceCell::new(),
            flow: OnceCell::new(),
            token_builds: &self.0.token_builds,
            comment_builds: &self.0.comment_builds,
            flow_builds: &self.0.flow_builds,
            fact_queries: &self.0.fact_queries,
            source: bytes,
        };
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

#[derive(Default)]
struct RecordingConsumer {
    query_lazy: bool,
    visited: Vec<(KindBits, FieldCode, OperatorTag)>,
    facts: Vec<SyntaxValue>,
    tokens: usize,
    comments: usize,
    flows: usize,
}

struct RecordingWalk<'a, T>(&'a mut RecordingConsumer, &'a T);

impl<'a, T> From<(&'a mut RecordingConsumer, &'a T)> for RecordingWalk<'a, T> {
    fn from((consumer, tree): (&'a mut RecordingConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

struct RecordingLexicalWalk<'a, L>(&'a mut RecordingConsumer, &'a L);

impl<'a, L> From<(&'a mut RecordingConsumer, &'a L)> for RecordingLexicalWalk<'a, L> {
    fn from((consumer, lexical): (&'a mut RecordingConsumer, &'a L)) -> Self {
        Self(consumer, lexical)
    }
}

impl<L: LexicalFileServicePort> TreeWalkServicePort for RecordingLexicalWalk<'_, L> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut tokens = SyntaxTokenList(Vec::new());
        self.1.file_tokens(TokenSelection::All, &mut tokens);
        self.0.tokens += tokens.0.len();
        self.0.comments += self.1.comments().len();
        Ok(())
    }
}

impl TreeConsumerServicePort for RecordingConsumer {
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = RecordingWalk<'a, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = RecordingLexicalWalk<'a, L>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for RecordingWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        self.0.visited.clear();
        let root = self.1.root();
        let root_facts = self.1.node(root);
        let _operator = self.1.operator(root);
        self.0
            .visited
            .push((root_facts.kind, root_facts.field, root_facts.tag));
        let mut children = NodeList(Vec::new());
        self.1.children(root, &mut children);
        for child in children.0 {
            let facts = self.1.node(child);
            self.0.visited.push((facts.kind, facts.field, facts.tag));
        }
        if self.0.query_lazy {
            let mut tokens = SyntaxTokenList(Vec::new());
            self.1.tokens(root, TokenSelection::All, &mut tokens);
            self.0.tokens += tokens.0.len();
            self.0.comments += self.1.comments().len();
            let _flow = self.1.flow_region(root)?;
            self.0.flows += 1;
            let value = self.1.fact(root, SyntaxProperty::StaticName)?;
            self.0.facts.push(value);
        }
        Ok(())
    }
}

#[test]
fn bound_provider_lends_lazy_read_only_tree_across_files() {
    let provider = SampleProvider {
        root_kind: KindBits(1),
        token_builds: Cell::new(0),
        comment_builds: Cell::new(0),
        flow_builds: Cell::new(0),
        fact_queries: Cell::new(0),
    };
    let mut storage = provider.storage();
    let mut consumer = RecordingConsumer::default();
    {
        let mut session = <SampleProvider as SyntaxTreeProviderServicePort>::Session::from((
            &provider,
            TreeSessionContext {
                consumer: &mut consumer,
                storage: &mut storage,
            },
        ));
        assert_eq!(
            session.open_tree("a.ts".into(), b"alpha".as_slice().into()),
            Ok(SyntaxAcceptance::Accepted)
        );
    }
    assert_eq!(provider.token_builds.get(), 0);
    assert_eq!(provider.comment_builds.get(), 0);
    assert_eq!(provider.flow_builds.get(), 0);
    assert_eq!(provider.fact_queries.get(), 0);
    assert_eq!(consumer.tokens, 0);

    consumer.query_lazy = true;
    {
        let mut session = <SampleProvider as SyntaxTreeProviderServicePort>::Session::from((
            &provider,
            TreeSessionContext {
                consumer: &mut consumer,
                storage: &mut storage,
            },
        ));
        assert_eq!(
            session.open_tree("b.ts".into(), b"beta".as_slice().into()),
            Ok(SyntaxAcceptance::Accepted)
        );
        assert_eq!(
            session.open_tree("c.ts".into(), b"gamma".as_slice().into()),
            Ok(SyntaxAcceptance::Accepted)
        );
    }
    assert_eq!(storage.0, 3);
    assert_eq!(provider.token_builds.get(), 2);
    assert_eq!(provider.comment_builds.get(), 2);
    assert_eq!(provider.flow_builds.get(), 2);
    assert_eq!(provider.fact_queries.get(), 2);
    assert_eq!(consumer.tokens, 2);
    assert_eq!(consumer.comments, 0);
    assert_eq!(consumer.flows, 2);
    assert_eq!(
        consumer.visited,
        vec![
            (KindBits(1), FieldCode(0), OperatorTag::Absent),
            (KindBits(2), FieldCode(3), OperatorTag::Kind(KindBits(5))),
        ]
    );
    assert_eq!(
        consumer.facts,
        vec![
            SyntaxValue::Text("beta".into()),
            SyntaxValue::Text("gamma".into()),
        ]
    );
}

#[test]
fn kind_mask_insert_contains_and_subset() {
    let mut narrow = EMPTY_KIND_MASK;
    let mut wide = EMPTY_KIND_MASK;
    narrow.extend([KindBits(7)]);
    wide.extend([KindBits(7), KindBits(513)]);
    assert_eq!(narrow[KindBits(7)], Flag::Raised);
    assert_eq!(narrow[KindBits(513)], Flag::Lowered);
    assert_eq!(wide[KindBits(513)], Flag::Raised);
    assert!(
        narrow
            .as_ref()
            .iter()
            .zip(wide.as_ref())
            .all(|(&lhs, &rhs)| (lhs & !rhs) == 0)
    );
    assert!(
        !wide
            .as_ref()
            .iter()
            .zip(narrow.as_ref())
            .all(|(&lhs, &rhs)| (lhs & !rhs) == 0)
    );
    assert!(
        narrow
            .as_ref()
            .iter()
            .zip(wide.as_ref())
            .any(|(&lhs, &rhs)| (lhs & rhs) != 0)
    );
    assert!(
        !narrow
            .as_ref()
            .iter()
            .zip(EMPTY_KIND_MASK.as_ref())
            .any(|(&lhs, &rhs)| (lhs & rhs) != 0)
    );
}

struct PreorderRecorder {
    entered: Vec<KindBits>,
    left: Vec<KindBits>,
}

impl PreorderVisitorServicePort<TestNode> for PreorderRecorder {
    fn interest(&self, kind: KindBits) -> NodeInterest {
        if kind == KindBits(1) {
            NodeInterest::Visit
        } else {
            NodeInterest::AncestorsOnly
        }
    }

    fn structural_interest(&self, kind: KindBits) -> NodeInterest {
        self.interest(kind)
    }

    fn enter(&mut self, _node: TestNode, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.entered.push(facts.kind);
        Ok(WalkDecision::Descend)
    }

    fn enter_ancestor(
        &mut self,
        _node: TestNode,
        _kind: KindBits,
    ) -> Result<WalkDecision, WalkError> {
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, node: TestNode) {
        self.left.push(KindBits(u16::try_from(node.0).unwrap_or(0)));
    }

    fn visit_leaf(&mut self, node: TestNode, facts: NodeFacts) -> Result<(), WalkError> {
        if self.enter(node, facts)? != WalkDecision::SkipSubtree {
            self.leave(node);
        }
        Ok(())
    }
}

fn build_sample_tree(counts: &[Cell<usize>; 4]) -> (SampleTree<'_>, ByteSpan) {
    let span = ByteSpan {
        start: 0_u32.into(),
        end: 5_u32.into(),
    };
    let tree = SampleTree {
        nodes: [
            NodeFacts {
                kind: KindBits(1),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span,
            },
            NodeFacts {
                kind: KindBits(2),
                field: FieldCode(3),
                tag: OperatorTag::Absent,
                span,
            },
        ],
        span,
        tokens: OnceCell::new(),
        comments: OnceCell::new(),
        flow: OnceCell::new(),
        token_builds: &counts[0],
        comment_builds: &counts[1],
        flow_builds: &counts[2],
        fact_queries: &counts[3],
        source: b"alpha",
    };
    (tree, span)
}

#[test]
fn preorder_visitor_walks_sample_tree_and_defaults() {
    let counts = [const { Cell::new(0) }; 4];
    let (tree, _span) = build_sample_tree(&counts);
    assert_eq!(tree.sibling_edges(TestNode(0)), SiblingEdges::Both);
    assert_eq!(
        tree.field_child(TestNode(0), FieldCode(3)),
        FieldChild::Multiple
    );
    let mut visitor = PreorderRecorder {
        entered: Vec::new(),
        left: Vec::new(),
    };
    assert_eq!(
        <SampleTree<'_> as SyntaxTreeServicePort>::Preorder::from((&tree, &mut visitor)).run(),
        Ok(())
    );
    assert_eq!(visitor.entered, vec![KindBits(1), KindBits(2)]);
    assert_eq!(visitor.left, vec![KindBits(1), KindBits(0)]);
    assert_eq!(
        visitor.visit_leaf(TestNode(1), tree.node(TestNode(1))),
        Ok(())
    );
}

#[test]
fn semantic_edge_and_node_lookup_contract() {
    let counts = [const { Cell::new(0) }; 4];
    let (tree, span) = build_sample_tree(&counts);
    let mut ancestors = NodeList(Vec::new());
    assert_eq!(tree.node_kind(TestNode(0)), KindBits(1));
    let mut span_toks = SyntaxTokenList(Vec::new());
    tree.span_tokens(TestNode(0), span, TokenSelection::All, &mut span_toks);
    let mut file_toks = SyntaxTokenList(Vec::new());
    tree.file_tokens(TokenSelection::All, &mut file_toks);
    assert_eq!(span_toks, file_toks);
    assert_eq!(tree.absent_node_mask(), AbsentNodeMask::Unsupported);
    assert_eq!(tree.token_kind_masks(), UNSUPPORTED_TOKEN_KIND_MASKS);
    assert_eq!(
        tree.has_semantic_edge(TestNode(1), SemanticEdge::Declaration),
        Flag::Lowered
    );
    assert_eq!(
        tree.semantic_edge_with_ancestors(TestNode(1), SemanticEdge::Declaration, &mut ancestors),
        NodeLookup::Absent
    );
    assert_eq!(
        tree.semantic_edge(TestNode(1), SemanticEdge::Shadowed),
        NodeLookup::Absent
    );
    assert_ne!(SemanticEdge::Declaration, SemanticEdge::Shadowed);
    assert_eq!(
        NodeLookup::Found(TestNode(1_usize)),
        NodeLookup::Found(TestNode(1_usize))
    );
    assert_ne!(NodeLookup::Found(TestNode(1_usize)), NodeLookup::Absent);
}

struct SampleLexicalFile {
    token: SyntaxToken,
    comments: [RawComment; 1],
}

impl LexicalFileServicePort for SampleLexicalFile {
    fn file_tokens(&self, _: TokenSelection, out: &mut SyntaxTokenList) {
        out.0.push(self.token);
    }

    fn token_fact(
        &self,
        _: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if property == SyntaxProperty::StaticName {
            Ok(SyntaxValue::Text("tok".into()))
        } else {
            Err(WalkError::Unsupported)
        }
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        UNSUPPORTED_TOKEN_KIND_MASKS
    }

    fn has_token_kind(&self, kind: KindBits) -> Flag {
        if kind == self.token.kind {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn comments(&self) -> &[RawComment] {
        &self.comments
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }
}

#[test]
fn lexical_file_service_port_runs_via_consumer_lexical_walk() {
    let span = ByteSpan {
        start: 0_u32.into(),
        end: 3_u32.into(),
    };
    let lexical = SampleLexicalFile {
        token: SyntaxToken {
            kind: KindBits(9_u16),
            field: FieldCode::NO_FIELD,
            span,
            significance: TokenSignificance::Significant,
        },
        comments: [RawComment { span, body: span }],
    };
    assert_eq!(lexical.has_token_kind(KindBits(9_u16)), Flag::Raised);
    assert_eq!(lexical.has_token_kind(KindBits(10_u16)), Flag::Lowered);
    assert_eq!(
        lexical.logical_line_end(Offset::from(3_u32)),
        Offset::from(3_u32)
    );
    assert_eq!(
        lexical.token_fact(lexical.token, SyntaxProperty::StaticName),
        Ok(SyntaxValue::Text("tok".into()))
    );
    assert_eq!(
        lexical.token_fact(lexical.token, SyntaxProperty::NumericRadix),
        Err(WalkError::Unsupported)
    );
    assert_eq!(lexical.token_kind_masks(), UNSUPPORTED_TOKEN_KIND_MASKS);

    let mut consumer = RecordingConsumer::default();
    let mut walk = <RecordingConsumer as TreeConsumerServicePort>::LexicalWalk::from((
        &mut consumer,
        &lexical,
    ));
    assert_eq!(walk.run(), Ok(()));
    assert_eq!(consumer.tokens, 1_usize);
    assert_eq!(consumer.comments, 1_usize);
}
