//! Replay workload exercising every method of `QueryUseCase`, `FileLoaderServicePort`, and `QuerySinkServicePort`.

use instrumentation::Instruments;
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
    AbsentNodeMask, BindingNodeFilter, FieldChild, FileSemanticSummary, NodeFacts, NodeInterest,
    NodeLookup, NodeOperator, OperatorTag, ScopedDirective, SemanticEdge, SiblingEdges,
    SyntaxFactBytes, SyntaxToken, TokenKindMasks, TokenSelection,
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
use ryo_plan::compare_plan::types::{ComparePlan, ExtractPlan, QueryPlan, StageOneMatch};
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::{
    FileLoaderServicePort, QuerySinkServicePort, QueryUseCase,
};
use ryo_query::inbound::use_cases::query::types::{
    AdapterIdentifier, BatchBytes, BatchCache, BatchPath, ByteLength, CompileMultiRequest,
    CompilePackRequest, CompiledMultiPack, CompiledPack, ExecutionWorkers, FileContextMeta,
    FileDelivery, FileHitChunk, FileIndex, FileModulePath, LoadedSourceFile, MultiFileReport,
    MultiFileRequest, ProfileRecording, QueryReport, QueryRequest, QuerySettings,
    RejectedFilePolicy, RuleName, RuleSourceEntry, RuleSourceText, ScreeningPolicy, SourceFile,
    StreamFileEntry, StreamQueryReport, StreamQueryRequest,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::path::PathBuf;
use std::str;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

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
    fn children(&self, _: Self::Node, _: &mut Vec<Self::Node>) {}
    fn field_children(&self, _: Self::Node, _: FieldCode, _: &mut Vec<Self::Node>) {}
    fn tokens(&self, _: Self::Node, _: TokenSelection, _: &mut Vec<SyntaxToken>) {}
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
    fn span_tokens(&self, _: Self::Node, _: ByteSpan, _: TokenSelection, _: &mut Vec<SyntaxToken>) {
    }
    fn file_tokens(&self, _: TokenSelection, _: &mut Vec<SyntaxToken>) {}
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
        _: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }
    fn has_semantic_edge(&self, _: Self::Node, _: SemanticEdge) -> Flag {
        Flag::Lowered
    }
    fn scoped_directives(&self, _: &mut Vec<ScopedDirective>) {}
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }
    fn binding_nodes(&self, _: BindingNodeFilter, _: &mut Vec<Self::Node>) {}
    fn token_fact(
        &self,
        _: Self::Node,
        _: SyntaxToken,
        _: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn semantic_diagnostics(&self, _: &mut Vec<ByteSpan>) {}
    fn has_token_kind(&self, _: KindBits) -> Flag {
        Flag::Lowered
    }
    fn flow_region(&self, _: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
}

/// Deterministic provider used by query replay workloads.
pub(crate) struct ReplayProvider;

/// Static provider instance lending `&'static ReplayProvider` to replay runs.
static REPLAY_PROVIDER: ReplayProvider = ReplayProvider;

/// Session lending [`ReplayTree`] to one consumer.
pub(crate) struct ReplaySession<'a, C>(&'a mut C);

impl<'a, C> From<(&'a ReplayProvider, TreeSessionContext<'a, C, ()>)> for ReplaySession<'a, C> {
    fn from((_, ctx): (&'a ReplayProvider, TreeSessionContext<'a, C, ()>)) -> Self {
        Self(ctx.consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for ReplaySession<'_, C> {
    fn open_tree(
        &mut self,
        _: NameText<'_>,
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

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity(Box::from("query-bench:replay"))
    }
}

/// Replay streaming loader double.
pub(crate) struct ReplayLoader;

impl FileLoaderServicePort for ReplayLoader {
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

/// Replay streaming sink counting every delivered chunk and tail finding.
pub(crate) struct ReplaySink {
    /// Total findings observed across `on_file_chunk` and `on_file`.
    delivered_hits: Arc<AtomicUsize>,
}

impl QuerySinkServicePort for ReplaySink {
    fn on_file_chunk(&self, _: FileIndex, hits: FileHitChunk<'_>) -> Result<(), QueryError> {
        drop(
            self.delivered_hits
                .fetch_add(hits.0.len(), Ordering::Relaxed),
        );
        Ok(())
    }

    fn on_file(&self, delivery: FileDelivery) -> Result<(), QueryError> {
        drop(
            self.delivered_hits
                .fetch_add(delivery.hits.len(), Ordering::Relaxed),
        );
        Ok(())
    }
}

/// Replay workflow wrapper exposing the wired streaming sink's delivered finding count.
pub(crate) struct ObservedWorkflow<W> {
    /// Underlying canonical `QueryUseCase` workflow.
    workflow: W,
    /// Shared counter incremented by the wired [`ReplaySink`].
    delivered_hits: Arc<AtomicUsize>,
}

impl<W> ObservedWorkflow<W> {
    /// Reset the wired streaming sink's delivered finding counter before a run.
    pub(crate) fn reset_delivered(&self) {
        self.delivered_hits.store(0_usize, Ordering::Relaxed);
    }

    /// Read the count of findings delivered to the wired streaming sink.
    pub(crate) fn delivered_hits(&self) -> usize {
        self.delivered_hits.load(Ordering::Relaxed)
    }
}

impl<W: QueryUseCase> QueryUseCase for ObservedWorkflow<W> {
    type Loader = W::Loader;
    type Sink = W::Sink;

    fn compile(&self, request: CompilePackRequest) -> Result<CompiledPack, QueryError> {
        self.workflow.compile(request)
    }

    fn compile_multi(&self, request: CompileMultiRequest) -> Result<CompiledMultiPack, QueryError> {
        self.workflow.compile_multi(request)
    }

    fn query(&self, request: QueryRequest) -> Result<QueryReport, QueryError> {
        self.workflow.query(request)
    }

    fn query_stream(&self, request: StreamQueryRequest) -> Result<StreamQueryReport, QueryError> {
        self.workflow.query_stream(request)
    }

    fn query_multi(&self, request: MultiFileRequest) -> Result<MultiFileReport, QueryError> {
        self.workflow.query_multi(request)
    }
}

/// Build the replay `QueryUseCase` instance bound to `kit` with warm caching disabled.
pub(crate) fn replay_workflow<I>(
    kit: I,
) -> ObservedWorkflow<impl QueryUseCase<Loader = ReplayLoader, Sink = ReplaySink>>
where
    I: Instruments + Send + Sync + 'static,
{
    let settings = QuerySettings {
        adapter_id: AdapterIdentifier(String::from("replay")),
        workers: ExecutionWorkers::Single,
        cache: BatchCache::Off,
        screening: ScreeningPolicy::Screened,
        modules: Vec::new(),
    };
    let delivered_hits = Arc::new(AtomicUsize::new(0_usize));
    let sink = ReplaySink {
        delivered_hits: Arc::clone(&delivered_hits),
    };
    let workflow = ryo_query::factory::new(settings, &REPLAY_PROVIDER, ReplayLoader, sink, kit);
    ObservedWorkflow {
        workflow,
        delivered_hits,
    }
}

/// Build the replay `QueryUseCase` instance bound to `kit` and a warm-cache directory.
pub(crate) fn replay_workflow_cached<I>(
    cache_dir: PathBuf,
    kit: I,
) -> ObservedWorkflow<impl QueryUseCase<Loader = ReplayLoader, Sink = ReplaySink>>
where
    I: Instruments + Send + Sync + 'static,
{
    let settings = QuerySettings {
        adapter_id: AdapterIdentifier(String::from("replay")),
        workers: ExecutionWorkers::Single,
        cache: BatchCache::Directory(cache_dir),
        screening: ScreeningPolicy::Screened,
        modules: Vec::new(),
    };
    let delivered_hits = Arc::new(AtomicUsize::new(0_usize));
    let sink = ReplaySink {
        delivered_hits: Arc::clone(&delivered_hits),
    };
    let workflow = ryo_query::factory::new(settings, &REPLAY_PROVIDER, ReplayLoader, sink, kit);
    ObservedWorkflow {
        workflow,
        delivered_hits,
    }
}

/// Replay case exercising every public method of `QueryUseCase` and its handles.
pub(crate) struct QueryReplay;

/// Prepared state for `QueryReplay`.
pub(crate) struct PreparedQuery<W> {
    /// Query workflow under replay.
    pub(crate) worker: W,
    /// Compiled Stage-1 pack.
    pub(crate) pack: CompiledPack,
    /// Input bytes loaded from fixture.
    pub(crate) input_bytes: Vec<u8>,
}

impl<I: Instruments, W: QueryUseCase + 'static> ReplayCase<I, ObservedWorkflow<W>> for QueryReplay {
    const OPERATION: OperationId = OperationId::new("query");
    type Prepared = PreparedQuery<ObservedWorkflow<W>>;
    type Expected = usize;
    type Output<'a> = usize;

    fn prepare(
        capture: &Capture,
        kit: ObservedWorkflow<W>,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let input_bytes = capture.file("sample.txt")?.to_vec();
        let expected_bytes = capture.file("answer.txt")?;
        let expected_text = str::from_utf8(expected_bytes)
            .map_err(|err| ReplayError::new(format!("non-UTF-8 expected finding count: {err}")))?;
        let expected: usize = expected_text
            .trim()
            .parse()
            .map_err(|err| ReplayError::new(format!("invalid expected finding count: {err}")))?;
        let pack = kit
            .compile(CompilePackRequest::FromSources {
                rules: vec![RuleSourceEntry {
                    name: RuleName(Box::from("r0")),
                    source: RuleSourceText(Box::from("match x: item; emit x;")),
                }],
                settings: Vec::new(),
            })
            .map_err(|err| ReplayError::new(format!("replay compile failed: {err}")))?;
        let multi_pack = kit
            .compile_multi(CompileMultiRequest::FromQueryPlan {
                query_plan: QueryPlan {
                    match_plan: StageOneMatch::Absent,
                    extract_plan: ExtractPlan::empty(),
                    compare_plan: ComparePlan {
                        clauses: Vec::new(),
                    },
                },
                expected_hosted_schemas: Vec::new(),
            })
            .map_err(|err| ReplayError::new(format!("replay compile_multi failed: {err}")))?;
        kit.reset_delivered();
        if kit
            .query_stream(StreamQueryRequest {
                stream_program: pack.clone(),
                entries: vec![StreamFileEntry {
                    path: BatchPath(String::from("sample.txt")),
                    estimated_bytes: ByteLength(u64::try_from(input_bytes.len()).unwrap_or(0_u64)),
                }],
                stream_recording: ProfileRecording::Off,
            })
            .is_err()
        {
            return Err(ReplayError::new("replay query_stream failed"));
        }
        if kit.delivered_hits() == 0_usize {
            return Err(ReplayError::new(
                "replay streaming sink observed zero delivered findings",
            ));
        }
        if kit
            .query_multi(MultiFileRequest {
                program: multi_pack,
                files: vec![SourceFile {
                    path: BatchPath(String::from("sample.txt")),
                    source: BatchBytes(input_bytes.clone()),
                }],
                additional_files: Vec::new(),
                hosted_tables: Vec::new(),
                recording: ProfileRecording::Off,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
            })
            .is_err()
        {
            return Err(ReplayError::new("replay query_multi failed"));
        }
        Ok(Preparation {
            prepared: PreparedQuery {
                worker: kit,
                pack,
                input_bytes,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        match state.worker.query(QueryRequest {
            program: state.pack.clone(),
            files: vec![SourceFile {
                path: BatchPath(String::from("sample.txt")),
                source: BatchBytes(state.input_bytes.clone()),
            }],
            recording: ProfileRecording::On,
        }) {
            Ok(report) => report.files.iter().map(|file| file.hits.len()).sum(),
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
