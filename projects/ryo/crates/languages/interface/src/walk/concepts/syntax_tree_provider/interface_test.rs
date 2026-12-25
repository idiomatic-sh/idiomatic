//! Bound provider, consumer, and lazy read-only syntax tree contract test.

use super::interface::{SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort};
use crate::author::types::ByteSlice;
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_stream::schema::{FileFlow, RawComment, SyntaxValue};
use crate::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use crate::walk::concepts::syntax_tree::schema::{
    AnnotationKind, FlowDemand, NodeFacts, NodeOperator, OperatorTag, SyntaxToken,
    TokenSignificance,
};
use crate::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use crate::{
    ByteSpan, FieldCode, KindBits, NameText, SyntaxAcceptance, SyntaxProperty, TokenDemand,
};
use std::cell::{Cell, OnceCell};

struct SampleTree<'a> {
    nodes: [NodeFacts; 2],
    demand: TokenDemand,
    span: ByteSpan,
    tokens: OnceCell<Vec<SyntaxToken>>,
    comments: OnceCell<Vec<RawComment>>,
    flow: OnceCell<FileFlow>,
    token_builds: &'a Cell<usize>,
    comment_builds: &'a Cell<usize>,
    flow_builds: &'a Cell<usize>,
    fact_queries: &'a Cell<usize>,
    source: &'a [u8],
}

impl SyntaxTreeServicePort for SampleTree<'_> {
    type Node = usize;

    fn root(&self) -> Self::Node {
        0
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        self.nodes[node]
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

    fn tokens(
        &self,
        _node: Self::Node,
        _selection: crate::walk::concepts::syntax_tree::schema::TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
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

    fn has_token_kind(&self, _kind: KindBits) -> crate::Flag {
        crate::Flag::Raised
    }

    fn flow_graph(&self) -> Result<&FileFlow, WalkError> {
        Ok(self.flow.get_or_init(|| {
            self.flow_builds.set(self.flow_builds.get() + 1);
            FileFlow::default()
        }))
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

    fn grammar(&self) -> crate::connection::concepts::vocabulary::types::WalkVocabulary {
        crate::connection::concepts::vocabulary::types::WalkVocabulary::default()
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
            self.1.tokens(
                root,
                crate::walk::concepts::syntax_tree::schema::TokenSelection::All,
                &mut tokens,
            );
            self.0.tokens += tokens.len();
            self.0.comments += self.1.comments().len();
            let _flow = self.1.flow_graph()?;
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
    let mut narrow = crate::walk::concepts::syntax_tree::schema::KindMask::empty();
    let mut wide = crate::walk::concepts::syntax_tree::schema::KindMask::empty();
    narrow.insert(KindBits(7));
    wide.insert(KindBits(7));
    wide.insert(KindBits(513));
    assert_eq!(narrow.contains(KindBits(7)), crate::Flag::Raised);
    assert_eq!(narrow.contains(KindBits(513)), crate::Flag::Lowered);
    assert_eq!(wide.contains(KindBits(513)), crate::Flag::Raised);
    assert_eq!(narrow.is_subset_of(&wide), crate::Flag::Raised);
    assert_eq!(wide.is_subset_of(&narrow), crate::Flag::Lowered);
    assert_eq!(narrow.intersects(&wide), crate::Flag::Raised);
    assert_eq!(
        narrow.intersects(&crate::walk::concepts::syntax_tree::schema::KindMask::empty()),
        crate::Flag::Lowered
    );
}
