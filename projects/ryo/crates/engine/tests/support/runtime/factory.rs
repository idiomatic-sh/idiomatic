//! Test composition support for `ryo_engine` BDD, points, and replay suites.

use instrumentation::Instruments;
use ryo_engine::inbound::use_cases::query::errors::QueryError;
use ryo_engine::inbound::use_cases::query::interface::{
    FileLoaderServicePort, QuerySinkServicePort, QueryUseCase,
};
use ryo_engine::inbound::use_cases::query::types::{
    AdapterIdentifier, BatchBytes, BatchCache, BatchPath, BuiltRuleEntry, CompilePackRequest,
    CompiledPack, ExecutionWorkers, FileContextMeta, FileDelivery, FileHitChunk, FileIndex,
    FileModulePath, LoadedSourceFile, ProfileRecording, QueryRequest, QuerySettings, RuleName,
    ScreeningPolicy, SourceFile,
};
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
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirectiveList,
    SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks,
    TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::{
    ProviderIdentity, TreeSessionContext,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    BindingRootSupport, BindingTargetSource, ByteSpan, Count, DirectiveSupport, EscapeIntroducers,
    FieldCode, Flag, KindBits, MultiValuedFields, NameText, Offset, ProviderCapabilities,
    RawNameNormalization, StringDecodedSource, SyntaxAcceptance, SyntaxProperty,
    SyntaxPropertyMask,
};
use ryo_plan::query_builder::types::{
    CaptureBinding, EmitExtent, NodeAnchor, QueryClause, QuerySpec, RuleArm, SuppressionPolicy,
};

/// Opaque node handle for [`StubTree`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct StubNode(usize);

/// Minimal single-node syntax tree emitting one `item` leaf for non-empty files.
struct StubTree {
    /// Total source byte length.
    len: u32,
}

/// Preorder walker emitting the single root `item` node.
struct StubWalk<'a, V>(&'a StubTree, &'a mut V);

impl<'a, V> From<(&'a StubTree, &'a mut V)> for StubWalk<'a, V> {
    fn from((tree, visitor): (&'a StubTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<StubNode>> PreorderWalkServicePort for StubWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let facts = self.0.node(StubNode(0_usize));
        match self.1.interest(facts.kind) {
            NodeInterest::Visit => self.1.visit_leaf(StubNode(0_usize), facts),
            NodeInterest::SkipSubtree | NodeInterest::DescendOnly | NodeInterest::AncestorsOnly => {
                Ok(())
            }
        }
    }
}

impl SyntaxTreeServicePort for StubTree {
    type Node = StubNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = StubWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        StubNode(0_usize)
    }
    fn is_leaf(&self, _: Self::Node) -> Flag {
        Flag::Raised
    }
    fn sibling_edges(&self, _: Self::Node) -> SiblingEdges {
        SiblingEdges::Both
    }
    fn field_child(&self, _: Self::Node, _: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Absent
    }
    fn node(&self, _: Self::Node) -> NodeFacts {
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
    fn operator(&self, _: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }
    fn children(&self, _: Self::Node, _: &mut NodeList<Self::Node>) {}
    fn field_children(&self, _: Self::Node, _: FieldCode, _: &mut NodeList<Self::Node>) {}
    fn tokens(&self, _: Self::Node, _: TokenSelection, _: &mut SyntaxTokenList) {}
    fn fact(&self, _: Self::Node, _: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn fact_bytes(
        &self,
        _: Self::Node,
        _: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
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
    fn span_tokens(&self, _: Self::Node, _: ByteSpan, _: TokenSelection, _: &mut SyntaxTokenList) {}
    fn file_tokens(&self, _: TokenSelection, _: &mut SyntaxTokenList) {}
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }
    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }
    fn semantic_edge(&self, _: Self::Node, _: SemanticEdge) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }
    fn semantic_edge_with_ancestors(
        &self,
        _: Self::Node,
        _: SemanticEdge,
        _: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }
    fn has_semantic_edge(&self, _: Self::Node, _: SemanticEdge) -> Flag {
        Flag::Lowered
    }
    fn scoped_directives(&self, _: &mut ScopedDirectiveList) {}
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }
    fn binding_nodes(&self, _: BindingNodeFilter, _: &mut NodeList<Self::Node>) {}
    fn token_fact(
        &self,
        _: Self::Node,
        _: SyntaxToken,
        _: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn semantic_diagnostics(&self, _: &mut DiagnosticSpanList) {}
    fn has_token_kind(&self, _: KindBits) -> Flag {
        Flag::Lowered
    }
    fn flow_region(&self, _: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
}

/// Deterministic provider double returning one `item` node per non-empty file.
struct StubProvider;

/// Static provider instance lending `&'static StubProvider` to integration workflows.
static STUB_PROVIDER: StubProvider = StubProvider;

/// Session lending [`StubTree`] to one consumer.
struct StubSession<'a, C>(&'a mut C);

impl<'a, C> From<(&'a StubProvider, TreeSessionContext<'a, C, ()>)> for StubSession<'a, C> {
    fn from((_, ctx): (&'a StubProvider, TreeSessionContext<'a, C, ()>)) -> Self {
        Self(ctx.consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for StubSession<'_, C> {
    fn open_tree(
        &mut self,
        _: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let raw: &[u8] = source.into();
        if raw.is_empty() {
            return Ok(SyntaxAcceptance::Rejected);
        }
        let tree = StubTree {
            len: u32::try_from(raw.len()).unwrap_or(u32::MAX),
        };
        C::Walk::from((&mut *self.0, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for StubProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = StubSession<'a, C>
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

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity(Box::from("query-runtime:stub"))
    }
}

/// Deterministic streaming loader double for integration tests.
pub(crate) struct StubLoader;

impl FileLoaderServicePort for StubLoader {
    fn load_file(&self, _: FileIndex, _: &BatchPath) -> Result<LoadedSourceFile, QueryError> {
        Ok(LoadedSourceFile {
            source: BatchBytes(b"body".to_vec()),
            meta: FileContextMeta {
                executable: Flag::Lowered,
                readable: Flag::Raised,
                module: FileModulePath(Box::from("")),
            },
        })
    }
}

/// Deterministic streaming sink double for integration tests.
pub(crate) struct StubSink;

impl QuerySinkServicePort for StubSink {
    fn on_file_chunk(&self, _: FileIndex, _: FileHitChunk<'_>) -> Result<(), QueryError> {
        Ok(())
    }

    fn on_file(&self, _: FileDelivery) -> Result<(), QueryError> {
        Ok(())
    }
}

/// Compile the standard single-rule pack matching root `item` nodes.
pub(crate) fn compile_stub_pack(workflow: &impl QueryUseCase) -> Result<CompiledPack, QueryError> {
    let mut root = NodeAnchor::kind("item");
    root.node_bind = CaptureBinding::Named("x".into());
    workflow.compile(CompilePackRequest::FromBuilt {
        rules: vec![BuiltRuleEntry {
            name: RuleName(Box::from("r0")),
            spec: QuerySpec::of(RuleArm::Emit {
                clause: QueryClause::matching(root),
                primary: "x".into(),
                extent: EmitExtent::Primary,
                suppression: SuppressionPolicy::None,
            }),
        }],
        settings: Vec::new(),
    })
}

/// Build a profiled single-file batch request.
pub(crate) fn profiled_request(program: CompiledPack) -> QueryRequest {
    QueryRequest {
        program,
        files: vec![SourceFile {
            path: BatchPath(String::from("sample.txt")),
            source: BatchBytes(b"body".to_vec()),
        }],
        recording: ProfileRecording::On,
    }
}

/// Build an empty batch request.
pub(crate) fn empty_request(program: CompiledPack) -> QueryRequest {
    QueryRequest {
        program,
        files: Vec::new(),
        recording: ProfileRecording::Off,
    }
}

/// Build the query workflow wired with caller-supplied instrumentation.
pub(crate) fn workflow_with(
    kit: impl Instruments + Send + Sync + 'static,
) -> Result<impl QueryUseCase<Loader = StubLoader, Sink = StubSink>, QueryError> {
    let settings = QuerySettings {
        adapter_id: AdapterIdentifier(String::from("stub")),
        workers: ExecutionWorkers::Single,
        cache: BatchCache::Off,
        screening: ScreeningPolicy::Screened,
    };
    Ok(ryo_engine::factory::new(
        settings,
        &STUB_PROVIDER,
        StubLoader,
        StubSink,
        kit,
    ))
}
