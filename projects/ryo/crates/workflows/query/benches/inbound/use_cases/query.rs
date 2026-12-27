//! Replay workload for `QueryUseCase`.

use instrumentation::{Instruments, Off};
use ryo_language::author::types::{ByteSlice, FixedNames};
use ryo_language::connection::concepts::vocabulary::types::{
    FieldNames, WalkKinds, WalkVocabulary,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, FactBytesMatch, FieldChild, FileSemanticSummary, NodeFacts,
    NodeInterest, NodeLookup, NodeOperator, OperatorTag, ScopedDirective, SemanticEdge,
    SiblingEdges, SyntaxToken, TokenKindMasks, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask, SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, Count, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use ryo_plan::pattern_plan::interface::PatternPlanServicePort as _;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::sealed::SealedQuery;
use ryo_query::inbound::use_cases::query::types::{
    BatchBytes, BatchPath, ProfileRecording, QueryRequest, SourceFile,
};
use ryo_relations::description::types::{FieldWord, KindVocabulary, KindWord, LanguageName};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::pattern::types::PatternLibrary;
use std::str;

/// Minimal single-node tree used by query replay workloads.
struct ReplayTree {
    /// Total source byte length.
    len: u32,
}

/// Preorder walker emitting one `item` leaf node.
struct ReplayWalk<'a, V>(&'a ReplayTree, &'a mut V);

impl<'a, V> From<(&'a ReplayTree, &'a mut V)> for ReplayWalk<'a, V> {
    fn from((tree, visitor): (&'a ReplayTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<usize>> PreorderWalkServicePort for ReplayWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let facts = self.0.node(0_usize);
        match self.1.interest(facts.kind) {
            NodeInterest::Visit => self.1.visit_leaf(0_usize, facts),
            NodeInterest::SkipSubtree | NodeInterest::DescendOnly | NodeInterest::AncestorsOnly => {
                Ok(())
            }
        }
    }
}

impl SyntaxTreeServicePort for ReplayTree {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = ReplayWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        0_usize
    }

    fn is_leaf(&self, _node: Self::Node) -> Flag {
        Flag::Raised
    }

    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Both
    }

    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Absent
    }

    fn node(&self, _node: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: KindBits::from(0_u16),
            field: FieldCode::from(0_u16),
            tag: OperatorTag::Absent,
            span: ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(self.len),
            },
        }
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn children(&self, _node: Self::Node, _out: &mut Vec<Self::Node>) {}

    fn field_children(&self, _node: Self::Node, _field: FieldCode, _out: &mut Vec<Self::Node>) {}

    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, _out: &mut Vec<SyntaxToken>) {}

    fn fact(&self, _node: Self::Node, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn with_fact_bytes<R>(
        &self,
        _node: Self::Node,
        _property: SyntaxProperty,
        _inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn comments(&self) -> &[RawComment] {
        &[]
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
        _ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag {
        Flag::Lowered
    }

    fn scoped_directives(&self, _out: &mut Vec<ScopedDirective>) {}

    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut Vec<Self::Node>) {}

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
        Flag::Lowered
    }

    fn flow_region(&self, _entry: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
}

/// Deterministic provider used by query replay workloads.
#[derive(Clone)]
pub(crate) struct ReplayProvider;

/// Session lending [`ReplayTree`] to one consumer.
pub(crate) struct ReplaySession<'a, C>(&'a mut C);

impl<'a, C> From<(&'a ReplayProvider, &'a mut C, &'a mut ())> for ReplaySession<'a, C> {
    fn from((_provider, consumer, ()): (&'a ReplayProvider, &'a mut C, &'a mut ())) -> Self {
        Self(consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for ReplaySession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let raw: &[u8] = source.into();
        if raw.is_empty() {
            return Ok(SyntaxAcceptance::Rejected);
        }
        let tree = ReplayTree {
            len: u32::try_from(raw.len()).unwrap_or(u32::MAX),
        };
        C::Walk::from((&mut *self.0, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for ReplayProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = ReplaySession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}

    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary {
            grammar: Vec::new(),
            roots: vec![NameText("item")],
            node_kinds: Count(1_usize),
            kinds: WalkKinds(vec![NameText("item")]),
            fields: FieldNames(vec![NameText("")]),
            fixed: FixedNames(Vec::new()),
        }
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::EMPTY,
            token_properties: SyntaxPropertyMask::EMPTY,
            static_name_raw_bytes: RawNameNormalization::Normalized,
            string_decoded_source: StringDecodedSource::LocalSpan,
            escape_introducers: EscapeIntroducers::Backslash,
            binding_target_source: BindingTargetSource::Verbatim,
            scoped_directives: DirectiveSupport::Unsupported,
            binding_root_axis: BindingRootSupport::Unsupported,
            multi_valued_fields: MultiValuedFields::EMPTY,
        }
    }

    fn provider_identity(&self) -> String {
        String::from("query-bench:replay")
    }
}

/// Compile the deterministic replay [`SealedQuery`].
pub(crate) fn replay_sealed_query() -> Result<SealedQuery<ReplayProvider>, ReplayError> {
    let provider = ReplayProvider;
    let vocab = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from(String::from("item"))],
        language: LanguageName::from(String::from("replay")),
        kinds: vec![KindWord::from(String::from("item"))],
        fields: vec![FieldWord::from(String::new())],
        fixed: Vec::new(),
    };
    let caps = provider.capabilities();
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    let planner = ryo_plan::factory::new(parser, Off);
    let plan = planner
        .lower_with_capabilities(
            "match x: item; emit x;".into(),
            &vocab,
            Count(1_usize),
            caps,
        )
        .map_err(|err| ReplayError::new(format!("replay rule lower failed: {err:?}")))?;
    let rule_names = [Box::from("r0")];
    SealedQuery::compile(provider, "replay", &rule_names, &[], &[plan], Off)
        .map_err(|err| ReplayError::new(format!("replay query compile failed: {err}")))
}

/// Replay case exercising `QueryUseCase::query`.
pub(crate) struct QueryReplay;

/// Prepared state for `QueryReplay`.
pub(crate) struct PreparedQuery<W> {
    /// Query workflow under replay.
    worker: W,
    /// Batch request replayed on each iteration.
    request: QueryRequest,
}

impl<I: Instruments, W: QueryUseCase + 'static> ReplayCase<I, W> for QueryReplay {
    const OPERATION: OperationId = OperationId::new("query");
    type Prepared = PreparedQuery<W>;
    type Expected = usize;
    type Output<'a> = usize;

    fn prepare(
        capture: &Capture,
        kit: W,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let input_bytes = capture.file("sample.txt")?.to_vec();
        let expected_bytes = capture.file("answer.txt")?;
        let expected_text = str::from_utf8(expected_bytes)
            .map_err(|err| ReplayError::new(format!("non-UTF-8 expected finding count: {err}")))?;
        let expected: usize = expected_text
            .trim()
            .parse()
            .map_err(|err| ReplayError::new(format!("invalid expected finding count: {err}")))?;
        let request = QueryRequest {
            files: vec![SourceFile {
                path: BatchPath(String::from("sample.txt")),
                source: BatchBytes(input_bytes),
            }],
            recording: ProfileRecording::On,
        };
        Ok(Preparation {
            prepared: PreparedQuery {
                worker: kit,
                request,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        match state.worker.query(state.request.clone()) {
            Ok(report) => report.files.len(),
            Err(_) => 0_usize,
        }
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "findings",
            if actual == *expected {
                Ok(())
            } else {
                Err(ReplayError::new(format!(
                    "expected {expected}, got {actual}"
                )))
            },
        );
    }
}
