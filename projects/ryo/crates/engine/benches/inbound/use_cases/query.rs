//! Replay workload exercising every method of `QueryUseCase`, `FileLoaderServicePort`, and `QuerySinkServicePort`.

use instrumentation::Instruments;
use ryo_engine::inbound::use_cases::query::errors::QueryError;
use ryo_engine::inbound::use_cases::query::interface::{
    FileLoaderServicePort, LanguageSetServicePort, LanguageWorkersServicePort,
    QuerySinkServicePort, QueryUseCase, StreamingEnabledServicePort,
};
use ryo_engine::inbound::use_cases::query::types::{
    BatchBytes, BatchCache, BatchFiles, BatchPath, BatchReport, BatchRequest, BuiltRuleEntry,
    ByteLength, CompilePackRequest, CompiledPack, ExecutionWorkers, FileContextMeta, FileDelivery,
    FileHitChunk, FileIndex, FileModulePath, LanguageEvalInput, LanguageEvalOutput,
    LanguageEvalPlan, LanguageSpec, LanguageSpecs, LoadedSourceFile, ProfileRecording,
    RejectedFilePolicy, RuleName, RuntimeSettings, ScreeningPolicy, SourceFile, StreamFileEntry,
    StreamQueryReport, StreamQueryRequest, StreamStep, StreamTransportService,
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
    UNSUPPORTED_TOKEN_KIND_MASKS,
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
use ryo_operators::direct_match::concepts::{
    decision_dag, evaluator, flow_reachability, matcher, screener, token_roots,
};
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::walk_runner;
use ryo_plan::query_builder::schema::{
    AutoAnchor, CaptureBinding, EmitExtent, MultiQuerySpec, QueryClause, QuerySpec, RuleArm,
};
use ryo_plan::query_builder::types::SuppressionPolicy;
use ryo_relations::description::types::LanguageName;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::path::PathBuf;
use std::str;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Node count emitted by the multi-chunk streaming replay provider (`> 16_384` flush threshold).
pub(crate) const STREAM_REPLAY_NODE_COUNT: usize = 17_000_usize;

/// Opaque node handle for [`ReplayTree`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct ReplayNode(usize);

/// Configurable AST tree emitting `count` `item` leaf nodes for replay workloads.
struct ReplayTree {
    /// Number of `item` leaf nodes emitted during preorder walk.
    count: usize,
    /// Total source byte length.
    len: u32,
}

/// Preorder walker emitting `count` `item` leaf nodes.
struct ReplayWalk<'a, V>(&'a ReplayTree, &'a mut V);

impl<'a, V> From<(&'a ReplayTree, &'a mut V)> for ReplayWalk<'a, V> {
    fn from((tree, visitor): (&'a ReplayTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<ReplayNode>> PreorderWalkServicePort for ReplayWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        for idx in 0_usize..self.0.count {
            let node = ReplayNode(idx);
            let facts = self.0.node(node);
            match self.1.interest(facts.kind) {
                NodeInterest::Visit => self.1.visit_leaf(node, facts)?,
                NodeInterest::SkipSubtree
                | NodeInterest::DescendOnly
                | NodeInterest::AncestorsOnly => {}
            }
        }
        Ok(())
    }
}

impl SyntaxTreeServicePort for ReplayTree {
    type Node = ReplayNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = ReplayWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        ReplayNode(0_usize)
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
    fn node(&self, node: Self::Node) -> NodeFacts {
        let (start, end) = if self.count == 1_usize {
            (0_u32, self.len)
        } else {
            let start = u32::try_from(node.0.saturating_mul(2_usize)).unwrap_or(0_u32);
            (start, start.saturating_add(1_u32))
        };
        NodeFacts {
            kind: KindBits::from(0_u16),
            field: FieldCode::from(0_u16),
            tag: OperatorTag::Absent,
            span: ByteSpan {
                start: Offset::from(start),
                end: Offset::from(end),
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
        UNSUPPORTED_TOKEN_KIND_MASKS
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
            count: 1_usize,
            len: u32::try_from(raw.len()).unwrap_or(u32::MAX),
        };
        C::Walk::from((&mut *self.0, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Multi-chunk streaming provider emitting one `item` node per two input bytes.
pub(crate) struct MultiChunkReplayProvider;

/// Static multi-chunk provider lending `&'static MultiChunkReplayProvider` to stream-sink replays.
static MULTI_CHUNK_REPLAY_PROVIDER: MultiChunkReplayProvider = MultiChunkReplayProvider;

/// Session lending a multi-node [`ReplayTree`] derived from source byte length.
pub(crate) struct MultiChunkReplaySession<'a, C>(&'a mut C);

impl<'a, C> From<(&'a MultiChunkReplayProvider, TreeSessionContext<'a, C, ()>)>
    for MultiChunkReplaySession<'a, C>
{
    fn from((_, ctx): (&'a MultiChunkReplayProvider, TreeSessionContext<'a, C, ()>)) -> Self {
        Self(ctx.consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for MultiChunkReplaySession<'_, C> {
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
            count: raw.len() / 2_usize,
            len: u32::try_from(raw.len()).unwrap_or(u32::MAX),
        };
        C::Walk::from((&mut *self.0, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for MultiChunkReplayProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = MultiChunkReplaySession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}

    fn grammar(&self) -> WalkVocabulary {
        REPLAY_PROVIDER.grammar()
    }

    fn capabilities(&self) -> ProviderCapabilities {
        REPLAY_PROVIDER.capabilities()
    }

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity(Box::from("query-bench:replay-stream"))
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

/// Replay streaming loader double for multi-chunk streaming workloads.
pub(crate) struct MultiChunkReplayLoader;

impl FileLoaderServicePort for MultiChunkReplayLoader {
    fn load_file(&self, _: FileIndex, _: &BatchPath) -> Result<LoadedSourceFile, QueryError> {
        Ok(LoadedSourceFile {
            source: BatchBytes(vec![b'a'; STREAM_REPLAY_NODE_COUNT.saturating_mul(2_usize)]),
            meta: FileContextMeta {
                executable: Flag::Lowered,
                readable: Flag::Raised,
                module: FileModulePath(Box::from("")),
            },
        })
    }
}

/// Independent mid-file chunk and terminal delivery counters for [`ReplaySink`].
pub(crate) struct ReplaySinkCounters {
    /// Total findings delivered via mid-file `on_file_chunk` callbacks.
    chunk_hits: AtomicUsize,
    /// Total invocations of mid-file `on_file_chunk` callbacks.
    chunk_calls: AtomicUsize,
    /// Largest single chunk delivered to `on_file_chunk`.
    max_chunk_len: AtomicUsize,
    /// Total findings delivered via terminal `on_file` callbacks.
    tail_hits: AtomicUsize,
}

impl ReplaySinkCounters {
    /// Construct zero-initialized independent streaming sink counters.
    fn new() -> Self {
        Self {
            chunk_hits: AtomicUsize::new(0_usize),
            chunk_calls: AtomicUsize::new(0_usize),
            max_chunk_len: AtomicUsize::new(0_usize),
            tail_hits: AtomicUsize::new(0_usize),
        }
    }
}

/// Snapshot of independent mid-file chunk and terminal delivery counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ReplayDeliverySnapshot {
    /// Total findings delivered via mid-file `on_file_chunk` callbacks.
    pub(crate) chunk_hits: usize,
    /// Total invocations of mid-file `on_file_chunk` callbacks.
    pub(crate) chunk_calls: usize,
    /// Largest single chunk delivered to `on_file_chunk`.
    pub(crate) max_chunk_len: usize,
    /// Total findings delivered via terminal `on_file` callbacks.
    pub(crate) tail_hits: usize,
}

/// Replay streaming sink tracking mid-file chunk and terminal deliveries independently.
pub(crate) struct ReplaySink {
    /// Shared independent counters updated by `on_file_chunk` and `on_file`.
    counters: Arc<ReplaySinkCounters>,
}

impl QuerySinkServicePort for ReplaySink {
    fn on_file_chunk(&self, _: FileIndex, hits: FileHitChunk<'_>) -> Result<(), QueryError> {
        let prev_calls = self
            .counters
            .chunk_calls
            .fetch_add(1_usize, Ordering::Relaxed);
        let prev_hits = self
            .counters
            .chunk_hits
            .fetch_add(hits.0.len(), Ordering::Relaxed);
        let prev_max = self
            .counters
            .max_chunk_len
            .fetch_max(hits.0.len(), Ordering::Relaxed);
        if prev_calls == usize::MAX || prev_hits == usize::MAX || prev_max == usize::MAX {
            return Err(QueryError::SinkFailed);
        }
        Ok(())
    }

    fn on_file(&self, delivery: FileDelivery) -> Result<(), QueryError> {
        let prev_tail = self
            .counters
            .tail_hits
            .fetch_add(delivery.hits.len(), Ordering::Relaxed);
        if prev_tail == usize::MAX {
            return Err(QueryError::SinkFailed);
        }
        Ok(())
    }
}

/// Replay workflow wrapper exposing independent streaming sink delivery observations.
pub(crate) struct ObservedWorkflow<W> {
    /// Underlying canonical `QueryUseCase` workflow.
    workflow: W,
    /// Shared independent counters incremented by the wired [`ReplaySink`].
    counters: Arc<ReplaySinkCounters>,
}

impl<W> ObservedWorkflow<W> {
    /// Reset all wired streaming sink delivery counters before a run.
    pub(crate) fn reset_delivered(&self) {
        self.counters.chunk_hits.store(0_usize, Ordering::Relaxed);
        self.counters.chunk_calls.store(0_usize, Ordering::Relaxed);
        self.counters
            .max_chunk_len
            .store(0_usize, Ordering::Relaxed);
        self.counters.tail_hits.store(0_usize, Ordering::Relaxed);
    }

    /// Read independent mid-file chunk and terminal delivery counts.
    pub(crate) fn delivery_snapshot(&self) -> ReplayDeliverySnapshot {
        ReplayDeliverySnapshot {
            chunk_hits: self.counters.chunk_hits.load(Ordering::Relaxed),
            chunk_calls: self.counters.chunk_calls.load(Ordering::Relaxed),
            max_chunk_len: self.counters.max_chunk_len.load(Ordering::Relaxed),
            tail_hits: self.counters.tail_hits.load(Ordering::Relaxed),
        }
    }

    /// Read the total count of findings delivered across chunk and terminal callbacks.
    pub(crate) fn delivered_hits(&self) -> usize {
        let snap = self.delivery_snapshot();
        snap.chunk_hits.saturating_add(snap.tail_hits)
    }
}

impl<W: QueryUseCase> QueryUseCase for ObservedWorkflow<W> {
    type Languages = W::Languages;
    type Transport = W::Transport;

    fn compile(&self, request: CompilePackRequest) -> Result<CompiledPack, QueryError> {
        self.workflow.compile(request)
    }

    fn query(&self, request: BatchRequest) -> Result<BatchReport, QueryError> {
        self.workflow.query(request)
    }

    fn query_stream(&self, request: StreamQueryRequest) -> Result<StreamQueryReport, QueryError>
    where
        Self::Transport: StreamingEnabledServicePort,
    {
        self.workflow.query_stream(request)
    }

    fn open_stream(
        &self,
        request: BatchRequest,
    ) -> Result<impl Iterator<Item = Result<StreamStep, QueryError>> + '_, QueryError> {
        self.workflow.open_stream(request)
    }
}

struct ReplayWorkers<DM>(DM);

impl<DM: DirectMatchServicePort> LanguageWorkersServicePort for ReplayWorkers<DM> {
    fn eval_language(
        &mut self,
        inp: LanguageEvalInput<'_>,
    ) -> Result<LanguageEvalOutput, WalkError> {
        match inp.plan {
            LanguageEvalPlan::Screened => self
                .0
                .execute_and_extract(inp.program, inp.extract, inp.file, inp.source)
                .map(LanguageEvalOutput),
            LanguageEvalPlan::Diagnosed => self
                .0
                .execute_and_extract_diagnosed(inp.program, inp.extract, inp.file, inp.source)
                .map(LanguageEvalOutput),
            LanguageEvalPlan::ScreenedProfiled(p) => self
                .0
                .execute_and_extract_profiled(inp.program, inp.extract, inp.file, inp.source, p)
                .map(LanguageEvalOutput),
            LanguageEvalPlan::DiagnosedProfiled(p) => self
                .0
                .execute_and_extract_diagnosed_profiled(
                    inp.program,
                    inp.extract,
                    inp.file,
                    inp.source,
                    p,
                )
                .map(LanguageEvalOutput),
        }
    }
}

struct ReplayLangSet<P: 'static, I>(&'static P, I);

impl<P: SyntaxTreeProviderServicePort + Send + Sync + 'static, I: Instruments + Send + Sync>
    LanguageSetServicePort for ReplayLangSet<P, I>
{
    fn collect_specs(&self) -> LanguageSpecs {
        let id = self.0.provider_identity();
        let name = id.0.split(':').next().unwrap_or("");
        LanguageSpecs(vec![LanguageSpec {
            name: LanguageName::from(String::from(name)),
            provider_identity: id,
            vocab: self.0.grammar(),
            capabilities: self.0.capabilities(),
        }])
    }

    fn open_primary(&self) -> Result<impl DirectMatchServicePort + use<P, I>, WalkError> {
        let i = &self.1;
        let eval =
            || evaluator::factory::new(flow_reachability::factory::new(i.clone()), i.clone());
        let pass = walk_runner::concepts::walk_pass::factory::new(
            screener::factory::new(eval(), i.clone()),
            token_roots::factory::new(i.clone()),
            i.clone(),
        );
        let runner = walk_runner::factory::new(
            pass,
            matcher::factory::new(i.clone()),
            decision_dag::factory::new(i.clone()),
            eval(),
            ryo_operators::lexical_scope::factory::new(i.clone()),
            ryo_operators::flat_tree_validator::factory::new(i.clone()),
            i.clone(),
        );
        Ok(ryo_operators::factory::new(self.0, runner, i.clone()))
    }

    fn open_workers(&self) -> impl LanguageWorkersServicePort + use<P, I> {
        let dm = match self.open_primary() {
            Ok(dm) => dm,
            Err(err) => panic!("replay primary failed: {err:?}"),
        };
        ReplayWorkers(dm)
    }
}

/// Build the replay `QueryUseCase` instance bound to `kit` with warm caching disabled.
pub(crate) fn replay_workflow<I>(
    kit: I,
) -> ObservedWorkflow<impl QueryUseCase<Transport = StreamTransportService<ReplayLoader, ReplaySink>>>
where
    I: Instruments + Send + Sync + 'static,
{
    let settings = RuntimeSettings {
        workers: ExecutionWorkers::Single,
        cache: BatchCache::Off,
        screening: ScreeningPolicy::Screened,
    };
    let counters = Arc::new(ReplaySinkCounters::new());
    let sink = ReplaySink {
        counters: Arc::clone(&counters),
    };
    let workflow = ryo_engine::factory::new(
        settings,
        ReplayLangSet(&REPLAY_PROVIDER, kit.clone()),
        StreamTransportService {
            loader: ReplayLoader,
            sink,
        },
        kit,
    );
    ObservedWorkflow { workflow, counters }
}

/// Build the multi-chunk streaming replay `QueryUseCase` instance bound to `kit`.
pub(crate) fn replay_workflow_streaming<I>(
    kit: I,
) -> ObservedWorkflow<
    impl QueryUseCase<Transport = StreamTransportService<MultiChunkReplayLoader, ReplaySink>>,
>
where
    I: Instruments + Send + Sync + 'static,
{
    let settings = RuntimeSettings {
        workers: ExecutionWorkers::Single,
        cache: BatchCache::Off,
        screening: ScreeningPolicy::Screened,
    };
    let counters = Arc::new(ReplaySinkCounters::new());
    let sink = ReplaySink {
        counters: Arc::clone(&counters),
    };
    let workflow = ryo_engine::factory::new(
        settings,
        ReplayLangSet(&MULTI_CHUNK_REPLAY_PROVIDER, kit.clone()),
        StreamTransportService {
            loader: MultiChunkReplayLoader,
            sink,
        },
        kit,
    );
    ObservedWorkflow { workflow, counters }
}

/// Build the replay `QueryUseCase` instance bound to `kit` and a warm-cache directory.
pub(crate) fn replay_workflow_cached<I>(
    cache_dir: PathBuf,
    kit: I,
) -> ObservedWorkflow<impl QueryUseCase<Transport = StreamTransportService<ReplayLoader, ReplaySink>>>
where
    I: Instruments + Send + Sync + 'static,
{
    let settings = RuntimeSettings {
        workers: ExecutionWorkers::Single,
        cache: BatchCache::Directory(cache_dir),
        screening: ScreeningPolicy::Screened,
    };
    let counters = Arc::new(ReplaySinkCounters::new());
    let sink = ReplaySink {
        counters: Arc::clone(&counters),
    };
    let workflow = ryo_engine::factory::new(
        settings,
        ReplayLangSet(&REPLAY_PROVIDER, kit.clone()),
        StreamTransportService {
            loader: ReplayLoader,
            sink,
        },
        kit,
    );
    ObservedWorkflow { workflow, counters }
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

impl<I: Instruments, W: QueryUseCase + 'static> ReplayCase<I, ObservedWorkflow<W>> for QueryReplay
where
    W::Transport: StreamingEnabledServicePort,
{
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
        let mut root = AutoAnchor::kind("item");
        root.auto_bind = CaptureBinding::Named("x".into());
        let pack = kit
            .compile(CompilePackRequest::FromBuilt {
                rules: vec![BuiltRuleEntry {
                    name: RuleName(Box::from("r0")),
                    spec: MultiQuerySpec::from(QuerySpec::of(RuleArm::Emit {
                        clause: QueryClause::matching(root),
                        primary: "x".into(),
                        extent: EmitExtent::Primary,
                        suppression: SuppressionPolicy::None,
                    })),
                }],
                settings: Vec::new(),
            })
            .map_err(|err| ReplayError::new(format!("replay compile failed: {err}")))?;
        kit.reset_delivered();
        if kit
            .query_stream(StreamQueryRequest {
                stream_program: pack.clone(),
                entries: vec![StreamFileEntry {
                    path: BatchPath(String::from("sample.txt")),
                    estimated_bytes: ByteLength(u64::try_from(input_bytes.len()).unwrap_or(0_u64)),
                }],
                additional_files: Vec::new(),
                stream_recording: ProfileRecording::Off,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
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
        match state.worker.query(BatchRequest {
            program: state.pack.clone(),
            files: BatchFiles::Memory(vec![SourceFile {
                path: BatchPath(String::from("sample.txt")),
                source: BatchBytes(state.input_bytes.clone()),
                meta: FileContextMeta {
                    executable: Flag::Lowered,
                    readable: Flag::Raised,
                    module: FileModulePath(Box::from("")),
                },
            }]),
            additional_files: Vec::new(),
            recording: ProfileRecording::On,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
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
