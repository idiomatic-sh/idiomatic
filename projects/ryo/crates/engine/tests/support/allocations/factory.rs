//! Test composition support for warmed zero-allocation `ryo_engine` execution checks.

use instrumentation::Off;
use ryo_engine::inbound::use_cases::query::errors::QueryError;
use ryo_engine::inbound::use_cases::query::interface::{
    FileLoaderServicePort, LanguageSetServicePort, LanguageWorkersServicePort,
    QuerySinkServicePort, QueryUseCase,
};
use ryo_engine::inbound::use_cases::query::types::{
    BatchBytes, BatchCache, BatchFiles, BatchPath, BatchReport, BatchRequest, BuiltRuleEntry,
    CompilePackRequest, CompiledPack, ExecutionWorkers, FileContextMeta, FileDelivery,
    FileHitChunk, FileIndex, FileModulePath, LanguageEvalInput, LanguageEvalOutput,
    LanguageEvalPlan, LanguageSpec, LanguageSpecs, LoadedSourceFile, ProfileRecording,
    RejectedFilePolicy, RuleName, RuntimeSettings, ScreeningPolicy, SourceFile,
    StreamTransportService,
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
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::concepts::{
    compiler as dm_compiler, decision_dag, evaluator, flow_reachability, matcher, screener,
    token_roots,
};
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::{DirectProgram, FileContext, FileExecutionOutcome};
use ryo_operators::walk_runner;
use ryo_plan::compare_plan::concepts::compare_lowerer;
use ryo_plan::pattern_lower;
use ryo_plan::pattern_plan::concepts::pattern_lowerer;
use ryo_plan::query_builder;
use ryo_plan::query_builder::interface::QueryBuilderServicePort as _;
use ryo_plan::query_builder::schema::{
    AutoAnchor, CaptureBinding, EmitExtent, MultiQuerySpec, QueryClause, QuerySpec, RuleArm,
};
use ryo_plan::query_builder::types::NodeTest;
use ryo_plan::query_builder::types::SuppressionPolicy;
use ryo_relations::description::types::{FieldWord, KindVocabulary, KindWord, LanguageName};
use std::hint;

/// Minimal loader double for verifying the full `ryo_engine` workflow before DHAT measurement.
struct AllocLoader;

impl FileLoaderServicePort for AllocLoader {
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

/// Minimal sink double for verifying the full `ryo_engine` workflow before DHAT measurement.
struct AllocSink;

impl QuerySinkServicePort for AllocSink {
    fn on_file_chunk(&self, _: FileIndex, _: FileHitChunk<'_>) -> Result<(), QueryError> {
        Ok(())
    }

    fn on_file(&self, _: FileDelivery) -> Result<(), QueryError> {
        Ok(())
    }
}

/// Minimal node handle for [`AllocTree`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct AllocNode(usize);

/// Single-node syntax tree emitting one `item` leaf covering the full source file.
struct AllocTree {
    /// Total source byte length.
    len: u32,
}

/// Preorder walker emitting the root `item` leaf node.
struct AllocWalk<'a, V>(&'a AllocTree, &'a mut V);

impl<'a, V> From<(&'a AllocTree, &'a mut V)> for AllocWalk<'a, V> {
    fn from((tree, visitor): (&'a AllocTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<AllocNode>> PreorderWalkServicePort for AllocWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let facts = self.0.node(AllocNode(0_usize));
        match self.1.interest(facts.kind) {
            NodeInterest::Visit => self.1.visit_leaf(AllocNode(0_usize), facts),
            NodeInterest::SkipSubtree | NodeInterest::DescendOnly | NodeInterest::AncestorsOnly => {
                Ok(())
            }
        }
    }
}

impl SyntaxTreeServicePort for AllocTree {
    type Node = AllocNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = AllocWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        AllocNode(0_usize)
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

/// Deterministic provider returning one `item` node per non-empty file.
struct AllocProvider;

/// Static provider instance lending `&'static AllocProvider` to the warmed direct-match executor.
static ALLOC_PROVIDER: AllocProvider = AllocProvider;

/// Provider session opening [`AllocTree`] without heap allocation.
struct AllocSession<'a, C>(&'a mut C);

impl<'a, C> From<(&'a AllocProvider, TreeSessionContext<'a, C, ()>)> for AllocSession<'a, C> {
    fn from((_, ctx): (&'a AllocProvider, TreeSessionContext<'a, C, ()>)) -> Self {
        Self(ctx.consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for AllocSession<'_, C> {
    fn open_tree(
        &mut self,
        _: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let raw: &[u8] = source.into();
        if raw.is_empty() {
            return Ok(SyntaxAcceptance::Rejected);
        }
        let tree = AllocTree {
            len: u32::try_from(raw.len()).unwrap_or(u32::MAX),
        };
        C::Walk::from((&mut *self.0, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for AllocProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = AllocSession<'a, C>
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
        ProviderIdentity(Box::from("allocations:stub"))
    }
}

/// Wire the production direct-match execution lane used inside `ryo_engine::factory::new`.
fn build_warm_matcher() -> impl DirectMatchServicePort {
    let pass = walk_runner::concepts::walk_pass::factory::new(
        screener::factory::new(
            evaluator::factory::new(flow_reachability::factory::new(Off), Off),
            Off,
        ),
        token_roots::factory::new(Off),
        Off,
    );
    let runner = walk_runner::factory::new(
        pass,
        matcher::factory::new(Off),
        decision_dag::factory::new(Off),
        evaluator::factory::new(flow_reachability::factory::new(Off), Off),
        ryo_operators::lexical_scope::factory::new(Off),

        ryo_operators::flat_tree_validator::factory::new(Off),
        Off,);
    ryo_operators::factory::new(&ALLOC_PROVIDER, runner, Off)
}

/// Opaque outcome from one warmed real-file execution pass, kept live across DHAT sampling.
pub(crate) struct WarmExecuteOutcome(Result<FileExecutionOutcome, WalkError>);

impl WarmExecuteOutcome {
    /// Assert that the warmed execution accepted the input file with zero matches.
    pub(crate) fn assert_accepted_empty(&self) {
        let outcome = match &self.0 {
            Ok(outcome) => outcome,
            Err(err) => panic!("warmed execute_diagnosed failed: {err:?}"),
        };
        assert_eq!(
            outcome.acceptance,
            SyntaxAcceptance::Accepted,
            "warmed file execution must accept non-empty input"
        );
        assert!(
            outcome.hits.is_empty(),
            "non-matching warmed file must emit zero hits"
        );
    }
}

/// Pre-compiled and pre-warmed engine + direct-match harness ready for zero-allocation execution measurement.
pub(crate) struct WarmExecuteHarness<W, D> {
    /// Production `ryo_engine` workflow instance.
    workflow: W,
    /// Retained clone keeping `empty_request.program` refcount > 1 across the DHAT window.
    _retained_pack: CompiledPack,
    /// Production direct-match executor wired to [`ALLOC_PROVIDER`].
    matcher: D,
    /// Compiled single-rule direct-match program built from a typed [`QuerySpec`].
    program: DirectProgram,
    /// Static file metadata reused across execution passes.
    file_ctx: FileContext<'static>,
}

/// Pair of outcomes returned from the single zero-allocation DHAT window.
pub(crate) struct WarmWindowResult {
    /// Result from `ryo_engine::QueryUseCase::query` on the pre-built empty batch.
    engine_guard: Result<BatchReport, QueryError>,
    /// Result from warmed real-file `DirectMatchServicePort::execute_diagnosed`.
    direct_outcome: WarmExecuteOutcome,
}

impl WarmWindowResult {
    /// Assert both the `ryo_engine` workflow guard and warmed real-file execution succeeded as expected.
    pub(crate) fn assert_expected(&self) {
        assert_eq!(
            self.engine_guard,
            Err(QueryError::EmptyFiles),
            "engine empty-batch guard must return QueryError::EmptyFiles"
        );
        self.direct_outcome.assert_accepted_empty();
    }
}

impl<W: QueryUseCase, D: DirectMatchServicePort> WarmExecuteHarness<W, D> {
    /// Exercise BOTH `ryo_engine::QueryUseCase::query` and warmed real-file execution inside one zero-alloc window.
    pub(crate) fn execute_warmed(&mut self, empty_request: BatchRequest) -> WarmWindowResult {
        let engine_guard = hint::black_box(self.workflow.query(hint::black_box(empty_request)));
        let result = hint::black_box(self.matcher.execute_diagnosed(
            hint::black_box(&self.program),
            hint::black_box(self.file_ctx),
            hint::black_box(ByteSlice::from(b"body".as_slice())),
        ));
        WarmWindowResult {
            engine_guard,
            direct_outcome: WarmExecuteOutcome(result),
        }
    }
}

/// Bundle returning the warmed harness alongside its pre-allocated empty-batch request.
pub(crate) struct WarmExecuteBundle<W, D> {
    /// Warmed workflow + direct-match harness.
    pub(crate) harness: WarmExecuteHarness<W, D>,
    /// Pre-built empty-batch request passed into the zero-allocation measurement window.
    pub(crate) empty_request: BatchRequest,
}

struct AllocWorkers<DM>(DM);

impl<DM: DirectMatchServicePort> LanguageWorkersServicePort for AllocWorkers<DM> {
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

struct AllocLanguageSet;

impl LanguageSetServicePort for AllocLanguageSet {
    fn collect_specs(&self) -> LanguageSpecs {
        LanguageSpecs(vec![LanguageSpec {
            name: LanguageName::from(String::from("alloc")),
            provider_identity: ALLOC_PROVIDER.provider_identity(),
            vocab: ALLOC_PROVIDER.grammar(),
            capabilities: ALLOC_PROVIDER.capabilities(),
        }])
    }
    fn open_primary(&self) -> Result<impl DirectMatchServicePort + use<>, WalkError> {
        Ok(build_warm_matcher())
    }
    fn open_workers(&self) -> impl LanguageWorkersServicePort + use<> {
        AllocWorkers(build_warm_matcher())
    }
}

/// Build and warm both the full `ryo_engine` workflow and its direct-match execution lane.
pub(crate) fn build_warm_execute()
-> WarmExecuteBundle<impl QueryUseCase, impl DirectMatchServicePort> {
    let mut root = AutoAnchor::kind("item");
    root.auto_bind = CaptureBinding::Named("x".into());
    root.auto_tests = vec![NodeTest::Text("needle".into())];
    let spec = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause::matching(root),
        primary: "x".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });

    let workflow = ryo_engine::factory::new(
        RuntimeSettings {
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Off,
            screening: ScreeningPolicy::Screened,
        },
        AllocLanguageSet,
        StreamTransportService {
            loader: AllocLoader,
            sink: AllocSink,
        },
        Off,
    );
    let pack = match workflow.compile(CompilePackRequest::FromBuilt {
        rules: vec![BuiltRuleEntry {
            name: RuleName(Box::from("r0")),
            spec: MultiQuerySpec::from(spec.clone()),
        }],
        settings: Vec::new(),
    }) {
        Ok(pack) => pack,
        Err(err) => panic!("workflow compile failed: {err}"),
    };
    let retained_pack = pack.clone();
    let empty_request = BatchRequest {
        program: pack.clone(),
        files: BatchFiles::Memory(Vec::new()),
        additional_files: Vec::new(),
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    };
    let warmed_batch = match workflow.query(BatchRequest {
        program: pack,
        files: BatchFiles::Memory(vec![SourceFile {
            path: BatchPath(String::from("sample.txt")),
            source: BatchBytes(b"needle".to_vec()),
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
        Ok(report) => report,
        Err(err) => panic!("profiled batch warmup failed: {err}"),
    };
    assert_eq!(
        warmed_batch.files.len(),
        1_usize,
        "profiled batch warmup must report one file"
    );
    assert_eq!(
        warmed_batch.files[0].hits.len(),
        1_usize,
        "profiled batch warmup must match needle input"
    );

    let vocab = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from(String::from("item"))],
        language: LanguageName::from(String::from("alloc")),
        kinds: vec![KindWord::from(String::from("item"))],
        fields: vec![FieldWord::from(String::new())],
        fixed: Vec::new(),
    };
    let caps = ALLOC_PROVIDER.capabilities();
    let builder = query_builder::factory::new(
        query_builder::concepts::builder::factory::new(
            pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off),
            compare_lowerer::factory::new(Off),
            Off,
        ),
        Off,
    );
    let plan = match builder.build_match(&spec, &vocab, Count(1_usize), caps) {
        Ok(plan) => plan,
        Err(err) => panic!("typed query build failed: {err}"),
    };
    let compiler = dm_compiler::factory::new(Off);
    let program = match compiler.compile_with_capabilities(&[], caps, &[plan]) {
        Ok(program) => program,
        Err(err) => panic!("direct match compilation failed: {err}"),
    };

    let mut matcher = build_warm_matcher();
    let file_ctx = FileContext::from("sample.txt");

    let hit_warmup = match matcher.execute_diagnosed(
        &program,
        file_ctx,
        ByteSlice::from(b"needle".as_slice()),
    ) {
        Ok(outcome) => outcome,
        Err(err) => panic!("hit warmup execution failed: {err}"),
    };
    assert_eq!(
        hit_warmup.acceptance,
        SyntaxAcceptance::Accepted,
        "hit warmup must accept input"
    );
    assert_eq!(
        hit_warmup.hits.len(),
        1_usize,
        "hit warmup must emit one match"
    );

    let miss_warmup =
        match matcher.execute_diagnosed(&program, file_ctx, ByteSlice::from(b"body".as_slice())) {
            Ok(outcome) => outcome,
            Err(err) => panic!("miss warmup execution failed: {err}"),
        };
    assert_eq!(
        miss_warmup.acceptance,
        SyntaxAcceptance::Accepted,
        "miss warmup must accept input"
    );
    assert!(
        miss_warmup.hits.is_empty(),
        "miss warmup must emit zero matches"
    );

    WarmExecuteBundle {
        harness: WarmExecuteHarness {
            workflow,
            _retained_pack: retained_pack,
            matcher,
            program,
            file_ctx,
        },
        empty_request,
    }
}
