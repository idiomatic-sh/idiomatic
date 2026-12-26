//! Bound provider, consumer, and lazy read-only syntax tree contract test.

use super::interface::{SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort};
use crate::author::types::ByteSlice;
use crate::connection::concepts::vocabulary::types::WalkVocabulary;
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use crate::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use crate::walk::concepts::syntax_tree::schema::{
    AnnotationKind, FieldChild, FlowDemand, KindMask, NodeFacts, NodeInterest, NodeLookup,
    NodeOperator, OperatorTag, SemanticEdge, SiblingEdges, SyntaxToken, TokenSelection,
    TokenSignificance, WalkDecision,
};
use crate::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use crate::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
    TokenDemand,
};
use std::cell::{Cell, OnceCell};

struct SampleTree<'a> {
    nodes: [NodeFacts; 2],
    demand: TokenDemand,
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

impl<V: PreorderVisitorServicePort<usize>> PreorderWalkServicePort
    for SamplePreorderWalk<'_, '_, V>
{
    fn run(self) -> Result<(), WalkError> {
        let mut stack = vec![(0_usize, false)];
        let mut kids = Vec::new();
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
                    let ok = self.1.enter(node, facts)? == WalkDecision::Descend;
                    if ok {
                        stack.push((node, true));
                    }
                    ok
                }
            };
            if descend {
                kids.clear();
                self.0.children(node, &mut kids);
                for &child in kids.iter().rev() {
                    stack.push((child, false));
                }
            }
        }
        Ok(())
    }
}

impl<'t> SyntaxTreeServicePort for SampleTree<'t> {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = SamplePreorderWalk<'a, 't, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        0
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        self.nodes[node]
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

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        if node == 0 {
            out.push(1);
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        if node == 0 && self.node(1).field == field {
            out.push(1);
        }
    }

    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Multiple
    }

    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        if self.demand == TokenDemand::NodesOnly {
            return;
        }
        let cached = self.tokens.get_or_init(|| {
            self.token_builds.set(self.token_builds.get() + 1);
            vec![SyntaxToken {
                kind: KindBits(8),
                field: FieldCode::NO_FIELD,
                span: self.span,
                significance: TokenSignificance::Significant,
            }]
        });
        out.extend_from_slice(cached);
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

    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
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
        Ok(self
            .flow
            .get_or_init(|| {
                self.flow_builds.set(self.flow_builds.get() + 1);
                FlowRegion::default()
            })
            .clone())
    }

    fn semantic_edge(
        &self,
        _node: Self::Node,
        _edge: SemanticEdge,
        _track_ancestors: Flag,
        _ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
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
        WalkVocabulary::default()
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = SampleSession<'a, C>
    where
        Self: 'a;
}

impl<'a, C> From<(&'a SampleProvider, &'a mut C, &'a mut SampleStorage)> for SampleSession<'a, C> {
    fn from(
        (provider, consumer, storage): (&'a SampleProvider, &'a mut C, &'a mut SampleStorage),
    ) -> Self {
        Self(provider, consumer, storage)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for SampleSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        source: ByteSlice<'_>,
        demand: TokenDemand,
        _flow: FlowDemand,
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
            demand,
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

impl TreeConsumerServicePort for RecordingConsumer {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = RecordingWalk<'a, T>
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
        let mut children = Vec::new();
        self.1.children(root, &mut children);
        for child in children {
            let facts = self.1.node(child);
            self.0.visited.push((facts.kind, facts.field, facts.tag));
        }
        if self.0.query_lazy {
            let mut tokens = Vec::new();
            self.1.tokens(root, TokenSelection::All, &mut tokens);
            self.0.tokens += tokens.len();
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
            &mut consumer,
            &mut storage,
        ));
        assert_eq!(
            session.open_tree(
                "a.ts".into(),
                b"alpha".as_slice().into(),
                TokenDemand::NodesOnly,
                FlowDemand::Dormant,
            ),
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
            &mut consumer,
            &mut storage,
        ));
        assert_eq!(
            session.open_tree(
                "b.ts".into(),
                b"beta".as_slice().into(),
                TokenDemand::NodesOnly,
                FlowDemand::Active,
            ),
            Ok(SyntaxAcceptance::Accepted)
        );
        assert_eq!(
            session.open_tree(
                "c.ts".into(),
                b"gamma".as_slice().into(),
                TokenDemand::WithTokens,
                FlowDemand::Active,
            ),
            Ok(SyntaxAcceptance::Accepted)
        );
    }
    assert_eq!(storage.0, 3);
    assert_eq!(provider.token_builds.get(), 1);
    assert_eq!(provider.comment_builds.get(), 2);
    assert_eq!(provider.flow_builds.get(), 2);
    assert_eq!(provider.fact_queries.get(), 2);
    assert_eq!(consumer.tokens, 1);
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
    let mut narrow = KindMask::default();
    let mut wide = KindMask::default();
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
            .zip(KindMask::default().as_ref())
            .any(|(&lhs, &rhs)| (lhs & rhs) != 0)
    );
}

struct PreorderRecorder {
    entered: Vec<KindBits>,
    left: Vec<KindBits>,
}

impl PreorderVisitorServicePort<usize> for PreorderRecorder {
    fn interest(&self, kind: KindBits) -> NodeInterest {
        if kind == KindBits(1) {
            NodeInterest::Visit
        } else {
            NodeInterest::AncestorsOnly
        }
    }

    fn enter(&mut self, _node: usize, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.entered.push(facts.kind);
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, node: usize) {
        self.left.push(KindBits(u16::try_from(node).unwrap_or(0)));
    }

    fn visit_leaf(&mut self, node: usize, facts: NodeFacts) -> Result<(), WalkError> {
        if self.enter(node, facts)? == WalkDecision::Descend {
            self.leave(node);
        }
        Ok(())
    }
}

#[test]
fn preorder_visitor_walks_sample_tree_and_defaults() {
    let token_builds = Cell::new(0);
    let comment_builds = Cell::new(0);
    let flow_builds = Cell::new(0);
    let fact_queries = Cell::new(0);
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
        demand: TokenDemand::NodesOnly,
        span,
        tokens: OnceCell::new(),
        comments: OnceCell::new(),
        flow: OnceCell::new(),
        token_builds: &token_builds,
        comment_builds: &comment_builds,
        flow_builds: &flow_builds,
        fact_queries: &fact_queries,
        source: b"alpha",
    };
    assert_eq!(tree.sibling_edges(0), SiblingEdges::Both);
    assert_eq!(tree.field_child(0, FieldCode(3)), FieldChild::Multiple);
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
    assert_eq!(visitor.visit_leaf(1, tree.node(1)), Ok(()));
}

#[test]
fn semantic_edge_and_node_lookup_contract() {
    let token_builds = Cell::new(0);
    let comment_builds = Cell::new(0);
    let flow_builds = Cell::new(0);
    let fact_queries = Cell::new(0);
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
        demand: TokenDemand::NodesOnly,
        span,
        tokens: OnceCell::new(),
        comments: OnceCell::new(),
        flow: OnceCell::new(),
        token_builds: &token_builds,
        comment_builds: &comment_builds,
        flow_builds: &flow_builds,
        fact_queries: &fact_queries,
        source: b"alpha",
    };
    let mut ancestors = Vec::new();
    assert_eq!(
        tree.semantic_edge(1, SemanticEdge::Declaration, Flag::Raised, &mut ancestors),
        NodeLookup::Absent
    );
    assert_eq!(
        tree.semantic_edge(1, SemanticEdge::Shadowed, Flag::Lowered, &mut ancestors),
        NodeLookup::Absent
    );
    assert_ne!(SemanticEdge::Declaration, SemanticEdge::Shadowed);
    assert_eq!(NodeLookup::Found(1_usize), NodeLookup::Found(1_usize));
    assert_ne!(NodeLookup::Found(1_usize), NodeLookup::Absent);
}
