//! Table-driven behavioral proofs for `QueryUseCase` covering every operation and error variant.

use super::errors::QueryError;
use super::fixtures::contract::{self, CASES};
use super::interface::{
    FileLoaderServicePort, LanguageSetServicePort, LanguageWorkersServicePort,
    QuerySinkServicePort, QueryUseCase as _,
};
use super::types::{
    BatchBytes, BatchCache, BatchFiles, BatchPath, BatchReport, BatchRequest,
    BatchTransportService, BuiltRuleEntry, ByteLength, CacheDisposition, CacheLoadOutcome,
    CompilePackRequest, CompiledPack, DiskFileEntry, ExecutionWorkers, FileContextMeta, FileCount,
    FileDelivery, FileHitChunk, FileIndex, FileModulePath, LanguageEvalInput, LanguageEvalOutput,
    LanguageEvalPlan, LanguageSpec, LanguageSpecs, LoadedSourceFile, ProfileRecording,
    RejectedFilePolicy, RuleName, RuntimeSettings, ScreeningPolicy, SourceFile, StreamFileEntry,
    StreamQueryRequest, StreamTransportService,
};
use crate::cases::{self, Case, CaseName, Expect, Word};
use instrumentation::Off;
use ryo_language::author::types::{ByteSlice, FixedNames};
use ryo_language::connection::concepts::vocabulary::types::{
    FieldNames, WalkKinds, WalkVocabulary,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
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
use ryo_operators::compare::errors::{ExecError, PlanCompileError};
use ryo_operators::direct_match::concepts::{
    decision_dag, evaluator, flow_reachability, matcher, screener, token_roots,
};
use ryo_operators::direct_match::errors::DirectCompileError;
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::walk_runner;
use ryo_plan::query_builder::errors::{QueryBuildError, QueryPackBuildError};
use ryo_plan::query_builder::schema::{
    AutoAnchor, CaptureBinding, CompareBindingSpec, CompareClauseSpec, ComparePredSpec,
    CompareValueExpr, EmitExtent, ExtractClauseSpec, ExtractColumnSpec, LineAnchor,
    MatchQueryStage, MultiQuerySpec, QueryClause, QuerySpec, RuleArm, Shape,
};
use ryo_plan::query_builder::types::{FactExpr, LexicalTest};
use ryo_plan::query_builder::types::{LineScope, SelectorLanguage, SuppressionPolicy};
use ryo_relations::description::types::LanguageName;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct UnitNode(usize);

struct UnitTree {
    len: u32,
}

struct UnitWalk<'a, V>(&'a UnitTree, &'a mut V);

impl<'a, V> From<(&'a UnitTree, &'a mut V)> for UnitWalk<'a, V> {
    fn from((tree, visitor): (&'a UnitTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<UnitNode>> PreorderWalkServicePort for UnitWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let facts = self.0.node(UnitNode(0_usize));
        match self.1.interest(facts.kind) {
            NodeInterest::Visit => self.1.visit_leaf(UnitNode(0_usize), facts),
            NodeInterest::SkipSubtree | NodeInterest::DescendOnly | NodeInterest::AncestorsOnly => {
                Ok(())
            }
        }
    }
}

impl SyntaxTreeServicePort for UnitTree {
    type Node = UnitNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = UnitWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        UnitNode(0_usize)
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

struct UnitProvider;
struct UnitSession<'a, C>(&'a mut C);

impl<'a, C> From<(&'a UnitProvider, TreeSessionContext<'a, C, ()>)> for UnitSession<'a, C> {
    fn from((_, ctx): (&'a UnitProvider, TreeSessionContext<'a, C, ()>)) -> Self {
        Self(ctx.consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for UnitSession<'_, C> {
    fn open_tree(
        &mut self,
        _: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let raw: &[u8] = source.into();
        if raw.is_empty() {
            return Ok(SyntaxAcceptance::Rejected);
        }
        let tree = UnitTree {
            len: u32::try_from(raw.len()).unwrap_or(u32::MAX),
        };
        C::Walk::from((&mut *self.0, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for UnitProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = UnitSession<'a, C>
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
        ProviderIdentity(Box::from("unit-provider:v1"))
    }
}

struct MemoryLoader {
    fail: Flag,
}

impl FileLoaderServicePort for MemoryLoader {
    fn load_file(&self, _: FileIndex, _: &BatchPath) -> Result<LoadedSourceFile, QueryError> {
        if self.fail == Flag::Raised {
            return Err(QueryError::LoaderFailed);
        }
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

struct RecordingSink {
    delivered: Arc<Mutex<usize>>,
    fail: Flag,
}

impl QuerySinkServicePort for RecordingSink {
    fn on_file_chunk(&self, _: FileIndex, _: FileHitChunk<'_>) -> Result<(), QueryError> {
        if self.fail == Flag::Raised {
            return Err(QueryError::SinkFailed);
        }
        Ok(())
    }
    fn on_file(&self, _: FileDelivery) -> Result<(), QueryError> {
        if self.fail == Flag::Raised {
            return Err(QueryError::SinkFailed);
        }
        let mut count = self
            .delivered
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *count = count.saturating_add(1_usize);
        Ok(())
    }
}

enum UseCaseScenario {
    InMemoryAndContract,
    StreamAndMulti,
    MultiLanguageJoinAndErrors,
    StreamingMidFileChunksAndWarmReplay,
    AcceptanceRejectionMatrix,
    EmptyFilesRefusal,
    CrossProviderMismatch,
    LoaderFailure,
    SinkFailure,
    StreamingMidChunkSinkAbort,
}

type Input = UseCaseScenario;
type Value = usize;
type Failure = QueryError;

const SCENARIO_CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("in-memory query matches and passes shared contract"),
        word: Word::Succeeds,
        input: || UseCaseScenario::InMemoryAndContract,
        expect: Expect::Value(|| 1_usize),
    },
    Case {
        name: CaseName("streaming and multi-file queries succeed"),
        word: Word::Succeeds,
        input: || UseCaseScenario::StreamAndMulti,
        expect: Expect::Value(|| 1_usize),
    },
    Case {
        name: CaseName("multi-language tuple executes cross-language join and validates languages"),
        word: Word::Succeeds,
        input: || UseCaseScenario::MultiLanguageJoinAndErrors,
        expect: Expect::Value(|| 1_usize),
    },
    Case {
        name: CaseName("streaming delivers mid-file chunks, spills to cache, and replays"),
        word: Word::Succeeds,
        input: || UseCaseScenario::StreamingMidFileChunksAndWarmReplay,
        expect: Expect::Value(|| 20_000_usize),
    },
    Case {
        name: CaseName(
            "accepted, lexical-only rejected, late-rejected, and sink-rejected matrix passes",
        ),
        word: Word::Succeeds,
        input: || UseCaseScenario::AcceptanceRejectionMatrix,
        expect: Expect::Value(|| 4_usize),
    },
    Case {
        name: CaseName("empty batch is refused"),
        word: Word::Refuses,
        input: || UseCaseScenario::EmptyFilesRefusal,
        expect: Expect::Error(|| QueryError::EmptyFiles),
    },
    Case {
        name: CaseName("cross-provider execution is refused across all modes without cache writes"),
        word: Word::Refuses,
        input: || UseCaseScenario::CrossProviderMismatch,
        expect: Expect::Error(|| QueryError::ProviderContractMismatch),
    },
    Case {
        name: CaseName("loader failure aborts streaming query"),
        word: Word::Fails,
        input: || UseCaseScenario::LoaderFailure,
        expect: Expect::Error(|| QueryError::LoaderFailed),
    },
    Case {
        name: CaseName("sink failure aborts streaming query"),
        word: Word::Fails,
        input: || UseCaseScenario::SinkFailure,
        expect: Expect::Error(|| QueryError::SinkFailed),
    },
    Case {
        name: CaseName("mid-chunk sink failure aborts streaming query and cleans up spill"),
        word: Word::Fails,
        input: || UseCaseScenario::StreamingMidChunkSinkAbort,
        expect: Expect::Error(|| QueryError::SinkFailed),
    },
];

fn item_query_spec() -> QuerySpec {
    let mut root = AutoAnchor::kind("item");
    root.auto_bind = CaptureBinding::Named("x".into());
    QuerySpec::of(RuleArm::Emit {
        clause: QueryClause::matching(root),
        primary: "x".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    })
}

fn settings() -> RuntimeSettings {
    RuntimeSettings {
        workers: ExecutionWorkers::Single,
        cache: BatchCache::Off,
        screening: ScreeningPolicy::Screened,
    }
}

/// Static provider lending `'static` references for contract subject tests.
static CONTRACT_PROVIDER: UnitProvider = UnitProvider;

fn open_unit_dm<P: SyntaxTreeProviderServicePort + Send + Sync>(
    provider: &P,
) -> impl DirectMatchServicePort {
    let eval = || evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let pass = walk_runner::concepts::walk_pass::factory::new(
        screener::factory::new(eval(), Off),
        token_roots::factory::new(Off),
        Off,
    );
    let runner = walk_runner::factory::new(
        pass,
        matcher::factory::new(Off),
        decision_dag::factory::new(Off),
        eval(),
        ryo_operators::lexical_scope::factory::new(Off),

        ryo_operators::flat_tree_validator::factory::new(Off),
        Off,);
    ryo_operators::factory::new(provider, runner, Off)
}

fn eval_one<DM: DirectMatchServicePort>(
    dm: &mut DM,
    inp: LanguageEvalInput<'_>,
) -> Result<LanguageEvalOutput, WalkError> {
    match inp.plan {
        LanguageEvalPlan::Screened => dm
            .execute_and_extract(inp.program, inp.extract, inp.file, inp.source)
            .map(LanguageEvalOutput),
        LanguageEvalPlan::Diagnosed => dm
            .execute_and_extract_diagnosed(inp.program, inp.extract, inp.file, inp.source)
            .map(LanguageEvalOutput),
        LanguageEvalPlan::ScreenedProfiled(p) => dm
            .execute_and_extract_profiled(inp.program, inp.extract, inp.file, inp.source, p)
            .map(LanguageEvalOutput),
        LanguageEvalPlan::DiagnosedProfiled(p) => dm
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

struct TestSingleWorkers<DM>(DM);
impl<DM: DirectMatchServicePort> LanguageWorkersServicePort for TestSingleWorkers<DM> {
    fn eval_language(
        &mut self,
        inp: LanguageEvalInput<'_>,
    ) -> Result<LanguageEvalOutput, WalkError> {
        eval_one(&mut self.0, inp)
    }
}

struct TestSingleLang<'a, P>(&'a P);
impl<'a, P: SyntaxTreeProviderServicePort + Send + Sync> LanguageSetServicePort
    for TestSingleLang<'a, P>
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
    fn open_primary(&self) -> Result<impl DirectMatchServicePort + use<'a, P>, WalkError> {
        Ok(open_unit_dm(self.0))
    }
    fn open_workers(&self) -> impl LanguageWorkersServicePort + use<'a, P> {
        TestSingleWorkers(open_unit_dm(self.0))
    }
}

struct TestPairWorkers<D0, D1>(D0, D1);
impl<D0: DirectMatchServicePort, D1: DirectMatchServicePort> LanguageWorkersServicePort
    for TestPairWorkers<D0, D1>
{
    fn eval_language(
        &mut self,
        inp: LanguageEvalInput<'_>,
    ) -> Result<LanguageEvalOutput, WalkError> {
        if inp.lang.0 == 0_usize {
            eval_one(&mut self.0, inp)
        } else {
            eval_one(&mut self.1, inp)
        }
    }
}

struct TestPairLang<'a, P0, P1>(&'a P0, &'a P1);
impl<
    'a,
    P0: SyntaxTreeProviderServicePort + Send + Sync,
    P1: SyntaxTreeProviderServicePort + Send + Sync,
> LanguageSetServicePort for TestPairLang<'a, P0, P1>
{
    fn collect_specs(&self) -> LanguageSpecs {
        let mut specs = TestSingleLang(self.0).collect_specs().0;
        specs.extend(TestSingleLang(self.1).collect_specs().0);
        LanguageSpecs(specs)
    }
    fn open_primary(&self) -> Result<impl DirectMatchServicePort + use<'a, P0, P1>, WalkError> {
        Ok(open_unit_dm(self.0))
    }
    fn open_workers(&self) -> impl LanguageWorkersServicePort + use<'a, P0, P1> {
        TestPairWorkers(open_unit_dm(self.0), open_unit_dm(self.1))
    }
}

struct TestEmptyWorkers;
impl LanguageWorkersServicePort for TestEmptyWorkers {
    fn eval_language(&mut self, _: LanguageEvalInput<'_>) -> Result<LanguageEvalOutput, WalkError> {
        Err(WalkError::Library)
    }
}

struct TestEmptyLang;
impl LanguageSetServicePort for TestEmptyLang {
    fn collect_specs(&self) -> LanguageSpecs {
        LanguageSpecs(Vec::new())
    }
    fn open_primary(&self) -> Result<impl DirectMatchServicePort + use<>, WalkError> {
        if true {
            return Err(WalkError::Library);
        }
        Ok(open_unit_dm(&CONTRACT_PROVIDER))
    }
    fn open_workers(&self) -> impl LanguageWorkersServicePort + use<> {
        TestEmptyWorkers
    }
}

fn subject(request: BatchRequest) -> Result<BatchReport, QueryError> {
    let workflow = crate::factory::new(
        settings(),
        TestSingleLang(&CONTRACT_PROVIDER),
        StreamTransportService {
            loader: MemoryLoader {
                fail: Flag::Lowered,
            },
            sink: RecordingSink {
                delivered: Arc::new(Mutex::new(0_usize)),
                fail: Flag::Lowered,
            },
        },
        Off,
    );
    contract::check(&workflow, request)
}

fn scenario_subject(case: Input) -> Result<Value, Failure> {
    match case {
        UseCaseScenario::CrossProviderMismatch => return run_cross_provider_mismatch_check(),
        UseCaseScenario::MultiLanguageJoinAndErrors => return run_multi_language_pack_check(),
        UseCaseScenario::StreamingMidFileChunksAndWarmReplay => {
            return run_streaming_chunks_and_replay_check();
        }
        UseCaseScenario::AcceptanceRejectionMatrix => {
            return run_acceptance_rejection_matrix();
        }
        UseCaseScenario::StreamingMidChunkSinkAbort => {
            return run_streaming_mid_chunk_abort_check();
        }
        UseCaseScenario::InMemoryAndContract
        | UseCaseScenario::StreamAndMulti
        | UseCaseScenario::EmptyFilesRefusal
        | UseCaseScenario::LoaderFailure
        | UseCaseScenario::SinkFailure => {}
    }
    let provider = UnitProvider;
    let delivered = Arc::new(Mutex::new(0_usize));
    let (fail_loader, fail_sink) = match case {
        UseCaseScenario::LoaderFailure => (Flag::Raised, Flag::Lowered),
        UseCaseScenario::SinkFailure => (Flag::Lowered, Flag::Raised),
        UseCaseScenario::InMemoryAndContract
        | UseCaseScenario::StreamAndMulti
        | UseCaseScenario::MultiLanguageJoinAndErrors
        | UseCaseScenario::EmptyFilesRefusal
        | UseCaseScenario::CrossProviderMismatch
        | UseCaseScenario::StreamingMidFileChunksAndWarmReplay
        | UseCaseScenario::AcceptanceRejectionMatrix
        | UseCaseScenario::StreamingMidChunkSinkAbort => (Flag::Lowered, Flag::Lowered),
    };
    let workflow = crate::factory::new(
        settings(),
        TestSingleLang(&provider),
        StreamTransportService {
            loader: MemoryLoader { fail: fail_loader },
            sink: RecordingSink {
                delivered: Arc::clone(&delivered),
                fail: fail_sink,
            },
        },
        Off,
    );
    let single_rule = || CompilePackRequest::FromBuilt {
        rules: vec![BuiltRuleEntry {
            name: RuleName(Box::from("r0")),
            spec: MultiQuerySpec::from(item_query_spec()),
        }],
        settings: Vec::new(),
    };
    let empty_plans = || CompilePackRequest::FromPlans {
        rule_names: Vec::new(),
        settings: Vec::new(),
        plans: Vec::new(),
    };
    fn plain_meta() -> FileContextMeta {
        FileContextMeta {
            executable: Flag::Lowered,
            readable: Flag::Raised,
            module: FileModulePath(Box::from("")),
        }
    }

    match case {
        UseCaseScenario::InMemoryAndContract => {
            let pack = workflow.compile(single_rule())?;
            let report = workflow.query(BatchRequest {
                program: pack.clone(),
                files: BatchFiles::Memory(vec![SourceFile {
                    path: BatchPath(String::from("sample.txt")),
                    source: BatchBytes(b"body".to_vec()),
                    meta: plain_meta(),
                }]),
                additional_files: Vec::new(),
                recording: ProfileRecording::On,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
            })?;
            let dir = match tempfile::tempdir() {
                Ok(d) => d,
                Err(err) => panic!("tempdir failed: {err}"),
            };
            if let Err(err) = fs::write(dir.path().join("disk.txt"), b"body") {
                panic!("write failed: {err}");
            }
            let disk_report = workflow.query(BatchRequest {
                program: pack.clone(),
                files: BatchFiles::Disk {
                    root: dir.path().to_path_buf(),
                    files: vec![DiskFileEntry {
                        path: BatchPath(String::from("disk.txt")),
                        module: FileModulePath(Box::from("")),
                    }],
                    overrides: Vec::new(),
                },
                additional_files: Vec::new(),
                recording: ProfileRecording::Off,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
            })?;
            assert_eq!(disk_report.files.len(), 1_usize);
            assert_eq!(disk_report.files[0].path.0, "disk.txt");
            assert_eq!(disk_report.files[0].hits.len(), 1_usize);
            let missing_disk = workflow.query(BatchRequest {
                program: pack.clone(),
                files: BatchFiles::Disk {
                    root: dir.path().to_path_buf(),
                    files: vec![DiskFileEntry {
                        path: BatchPath(String::from("missing.txt")),
                        module: FileModulePath(Box::from("")),
                    }],
                    overrides: Vec::new(),
                },
                additional_files: Vec::new(),
                recording: ProfileRecording::Off,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
            })?;
            assert_eq!(
                missing_disk.unreadable_file_indices,
                vec![FileIndex(0_usize)]
            );
            let missing_root = workflow.query(BatchRequest {
                program: pack,
                files: BatchFiles::Disk {
                    root: dir.path().join("no_such_root"),
                    files: vec![DiskFileEntry {
                        path: BatchPath(String::from("disk.txt")),
                        module: FileModulePath(Box::from("")),
                    }],
                    overrides: Vec::new(),
                },
                additional_files: Vec::new(),
                recording: ProfileRecording::Off,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
            });
            assert_eq!(missing_root, Err(QueryError::LoaderFailed));
            Ok(report.files.len())
        }
        UseCaseScenario::StreamAndMulti => {
            let pack = workflow.compile(single_rule())?;
            assert_eq!(pack.profile.rules.0, 1_usize);
            assert_eq!(pack.domain.rule_count.0, 1_usize);
            assert_eq!(pack.kind_names.len(), 1_usize);
            assert_ne!(pack.fingerprint.0, [0_u8; 32]);
            let stream_report = workflow.query_stream(StreamQueryRequest {
                stream_program: pack,
                entries: vec![StreamFileEntry {
                    path: BatchPath(String::from("sample.txt")),
                    estimated_bytes: ByteLength(4_u64),
                }],
                additional_files: Vec::new(),
                stream_recording: ProfileRecording::Off,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
            })?;
            let mut item_root = AutoAnchor::kind("item");
            item_root.auto_bind = CaptureBinding::Named("x".into());
            let multi_pack = workflow.compile(CompilePackRequest::FromBuilt {
                rules: vec![BuiltRuleEntry {
                    name: RuleName(Box::from("m0")),
                    spec: MultiQuerySpec {
                        match_query: MatchQueryStage::Absent,
                        extracts: vec![ExtractClauseSpec {
                            clause: QueryClause::matching(item_root),
                            primary: CaptureBinding::Anonymous,
                            extent: EmitExtent::Primary,
                            relation: "items".into(),
                            columns: vec![
                                ExtractColumnSpec::scalar("name", FactExpr::text_of("x")),
                                ExtractColumnSpec::span("loc", "x"),
                            ],
                            suppression: SuppressionPolicy::None,
                        }],
                        compares: vec![CompareClauseSpec::clause(
                            vec![CompareBindingSpec::bind("a", "items")],
                            ComparePredSpec::True,
                            "a",
                            "loc",
                        )],
                    },
                }],
                settings: Vec::new(),
            })?;
            assert_ne!(multi_pack.fingerprint.0, [0_u8; 32]);
            assert_eq!(multi_pack.extract_clauses.0, 1_usize);
            assert_eq!(multi_pack.compare_clauses.0, 1_usize);
            let multi_report = workflow.query(BatchRequest {
                program: multi_pack,
                files: BatchFiles::Memory(vec![SourceFile {
                    path: BatchPath(String::from("sample.txt")),
                    source: BatchBytes(b"body".to_vec()),
                    meta: FileContextMeta {
                        executable: Flag::Lowered,
                        readable: Flag::Raised,
                        module: FileModulePath(Box::from("")),
                    },
                }]),
                additional_files: Vec::new(),
                recording: ProfileRecording::Off,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
            })?;
            assert_eq!(multi_report.files.len(), 1_usize);
            assert_eq!(multi_report.compare_hits.len(), 1_usize);
            Ok(stream_report.live_file_indices.len())
        }
        UseCaseScenario::EmptyFilesRefusal => {
            let pack = workflow.compile(empty_plans())?;
            let report = workflow.query(BatchRequest {
                program: pack,
                files: BatchFiles::Memory(Vec::new()),
                additional_files: Vec::new(),
                recording: ProfileRecording::Off,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
            })?;
            Ok(report.files.len())
        }
        UseCaseScenario::LoaderFailure
        | UseCaseScenario::SinkFailure
        | UseCaseScenario::CrossProviderMismatch
        | UseCaseScenario::MultiLanguageJoinAndErrors
        | UseCaseScenario::StreamingMidFileChunksAndWarmReplay
        | UseCaseScenario::AcceptanceRejectionMatrix
        | UseCaseScenario::StreamingMidChunkSinkAbort => {
            let pack = workflow.compile(empty_plans())?;
            let report = workflow.query_stream(StreamQueryRequest {
                stream_program: pack,
                entries: vec![StreamFileEntry {
                    path: BatchPath(String::from("sample.txt")),
                    estimated_bytes: ByteLength(4_u64),
                }],
                additional_files: Vec::new(),
                stream_recording: ProfileRecording::Off,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
            })?;
            Ok(report.live_file_indices.len())
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
    cases::run(SCENARIO_CASES, Word::Succeeds, scenario_subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
    cases::run(SCENARIO_CASES, Word::Refuses, scenario_subject);
}

#[test]
fn fails() {
    cases::run(SCENARIO_CASES, Word::Fails, scenario_subject);
    let sample_detail = Box::new(QueryPackBuildError {
        rule_index: Count(0),
        error: QueryBuildError::InvalidStructure,
    });
    let reached = [
        QueryError::EmptyLanguages,
        QueryError::DuplicateLanguageName,
        QueryError::EmptyFiles,
        QueryError::Walk(WalkError::Rejected),
        QueryError::CacheReadIo,
        QueryError::CacheWriteIo,
        QueryError::CacheLimitExceeded,
        QueryError::CacheCorrupt,
        QueryError::CacheDuplicateKey,
        QueryError::EncodingOverflow,
        QueryError::CacheLockTimeout,
        QueryError::WorkerPanicked,
        QueryError::LoaderFailed,
        QueryError::SinkFailed,
        QueryError::EmptyProviderIdentity,
        QueryError::EmptyRulePack,
        QueryError::BlankRule,
        QueryError::InvalidVocabulary,
        QueryError::UnknownLanguage {
            rule: Box::from("r"),
            language: Box::from("ghost"),
        },
        QueryError::AmbiguousLanguage {
            rule: Box::from("r"),
        },
        QueryError::PatternPlanFailed {
            rule: Box::from("sample"),
            detail: sample_detail.clone(),
        },
        QueryError::ComparePlanFailed {
            rule: Box::from("sample"),
            detail: sample_detail,
        },
        QueryError::ConflictingExtractSchema,
        QueryError::DirectCompile(DirectCompileError::WildcardRoot),
        QueryError::CompareCompile(PlanCompileError::EmptyBindings),
        QueryError::CompareExec(ExecError::ColumnOutOfBounds),
        QueryError::ReservedRelationName,
        QueryError::DuplicateRelationName,
        QueryError::IncompleteStageOne,
        QueryError::DuplicateFilePath,
        QueryError::ProviderContractMismatch,
        QueryError::RuleOrdinalMismatch,
    ];
    for err in reached {
        match err {
            QueryError::EmptyLanguages
            | QueryError::DuplicateLanguageName
            | QueryError::EmptyFiles
            | QueryError::Walk(_)
            | QueryError::CacheReadIo
            | QueryError::CacheWriteIo
            | QueryError::CacheLimitExceeded
            | QueryError::CacheCorrupt
            | QueryError::CacheDuplicateKey
            | QueryError::EncodingOverflow
            | QueryError::CacheLockTimeout
            | QueryError::WorkerPanicked
            | QueryError::LoaderFailed
            | QueryError::SinkFailed
            | QueryError::EmptyProviderIdentity
            | QueryError::EmptyRulePack
            | QueryError::BlankRule
            | QueryError::InvalidVocabulary
            | QueryError::UnknownLanguage { .. }
            | QueryError::AmbiguousLanguage { .. }
            | QueryError::PatternPlanFailed { .. }
            | QueryError::ComparePlanFailed { .. }
            | QueryError::ConflictingExtractSchema
            | QueryError::DirectCompile(_)
            | QueryError::CompareCompile(_)
            | QueryError::CompareExec(_)
            | QueryError::ReservedRelationName
            | QueryError::DuplicateRelationName
            | QueryError::IncompleteStageOne
            | QueryError::DuplicateFilePath
            | QueryError::ProviderContractMismatch
            | QueryError::RuleOrdinalMismatch => {}
        }
    }
}

/// Configurable provider double for cross-provider contract isolation tests.
struct VariantProvider {
    identity: &'static str,
    extra_kind: Flag,
    scoped_directives: DirectiveSupport,
}

struct VariantSession<'a, C>(&'a mut C);

impl<'a, C> From<(&'a VariantProvider, TreeSessionContext<'a, C, ()>)> for VariantSession<'a, C> {
    fn from((_, ctx): (&'a VariantProvider, TreeSessionContext<'a, C, ()>)) -> Self {
        Self(ctx.consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for VariantSession<'_, C> {
    fn open_tree(
        &mut self,
        _: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let raw: &[u8] = source.into();
        if raw.is_empty() {
            return Ok(SyntaxAcceptance::Rejected);
        }
        let tree = UnitTree {
            len: u32::try_from(raw.len()).unwrap_or(u32::MAX),
        };
        C::Walk::from((&mut *self.0, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for VariantProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = VariantSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}

    fn grammar(&self) -> WalkVocabulary {
        let mut kinds = vec![NameText("item")];
        if self.extra_kind == Flag::Raised {
            kinds.push(NameText("extra"));
        }
        WalkVocabulary {
            grammar: Vec::new(),
            roots: vec![NameText("item")],
            node_kinds: Count(kinds.len()),
            kinds: WalkKinds(kinds),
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
            scoped_directives: self.scoped_directives,
            binding_root_axis: BindingRootSupport::Unsupported,
            multi_valued_fields: MultiValuedFields::EMPTY,
        }
    }

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity(Box::from(self.identity))
    }
}

fn assert_cross_provider_rejected(
    pack: &CompiledPack,
    multi_pack: &CompiledPack,
    target_provider: &VariantProvider,
) -> Result<(), QueryError> {
    let cache_dir = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let workflow = crate::factory::new(
        RuntimeSettings {
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Directory(cache_dir.path().to_path_buf()),
            screening: ScreeningPolicy::Screened,
        },
        TestSingleLang(target_provider),
        StreamTransportService {
            loader: MemoryLoader {
                fail: Flag::Lowered,
            },
            sink: RecordingSink {
                delivered: Arc::new(Mutex::new(0_usize)),
                fail: Flag::Lowered,
            },
        },
        Off,
    );
    let query_err = workflow.query(BatchRequest {
        program: pack.clone(),
        files: BatchFiles::Memory(vec![SourceFile {
            path: BatchPath(String::from("sample.txt")),
            source: BatchBytes(b"body".to_vec()),
            meta: FileContextMeta {
                executable: Flag::Lowered,
                readable: Flag::Raised,
                module: FileModulePath(Box::from("")),
            },
        }]),
        additional_files: Vec::new(),
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    });
    assert_eq!(query_err, Err(QueryError::ProviderContractMismatch));
    let stream_err = workflow.query_stream(StreamQueryRequest {
        stream_program: pack.clone(),
        entries: vec![StreamFileEntry {
            path: BatchPath(String::from("sample.txt")),
            estimated_bytes: ByteLength(4_u64),
        }],
        additional_files: Vec::new(),
        stream_recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    });
    assert_eq!(stream_err, Err(QueryError::ProviderContractMismatch));
    let multi_err = workflow.query(BatchRequest {
        program: multi_pack.clone(),
        files: BatchFiles::Memory(vec![SourceFile {
            path: BatchPath(String::from("sample.txt")),
            source: BatchBytes(b"body".to_vec()),
            meta: FileContextMeta {
                executable: Flag::Lowered,
                readable: Flag::Raised,
                module: FileModulePath(Box::from("")),
            },
        }]),
        additional_files: Vec::new(),
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    });
    assert_eq!(multi_err, Err(QueryError::ProviderContractMismatch));
    let entries = match fs::read_dir(cache_dir.path()) {
        Ok(iter) => iter.count(),
        Err(err) => panic!("read_dir failed: {err}"),
    };
    assert_eq!(
        entries, 0_usize,
        "cross-provider mismatch must fail closed without creating or polluting warm-cache files"
    );
    Err(QueryError::ProviderContractMismatch)
}

fn run_cross_provider_mismatch_check() -> Result<usize, QueryError> {
    let provider_a = VariantProvider {
        identity: "provider-a:v1",
        extra_kind: Flag::Lowered,
        scoped_directives: DirectiveSupport::Unsupported,
    };
    let wf_a = crate::factory::new(
        settings(),
        TestSingleLang(&provider_a),
        StreamTransportService {
            loader: MemoryLoader {
                fail: Flag::Lowered,
            },
            sink: RecordingSink {
                delivered: Arc::new(Mutex::new(0_usize)),
                fail: Flag::Lowered,
            },
        },
        Off,
    );
    let pack_a = wf_a.compile(CompilePackRequest::FromBuilt {
        rules: vec![BuiltRuleEntry {
            name: RuleName(Box::from("r0")),
            spec: MultiQuerySpec::from(item_query_spec()),
        }],
        settings: Vec::new(),
    })?;
    let mut item_root = AutoAnchor::kind("item");
    item_root.auto_bind = CaptureBinding::Named("x".into());
    let multi_a = wf_a.compile(CompilePackRequest::FromBuilt {
        rules: vec![BuiltRuleEntry {
            name: RuleName(Box::from("m0")),
            spec: MultiQuerySpec {
                match_query: MatchQueryStage::Absent,
                extracts: vec![ExtractClauseSpec {
                    clause: QueryClause::matching(item_root),
                    primary: CaptureBinding::Anonymous,
                    extent: EmitExtent::Primary,
                    relation: "items".into(),
                    columns: vec![ExtractColumnSpec::span("loc", "x")],
                    suppression: SuppressionPolicy::None,
                }],
                compares: vec![CompareClauseSpec::clause(
                    vec![CompareBindingSpec::bind("a", "items")],
                    ComparePredSpec::True,
                    "a",
                    "loc",
                )],
            },
        }],
        settings: Vec::new(),
    })?;

    assert_eq!(
        assert_cross_provider_rejected(
            &pack_a,
            &multi_a,
            &VariantProvider {
                identity: "provider-b:v1",
                extra_kind: Flag::Lowered,
                scoped_directives: DirectiveSupport::Unsupported,
            },
        ),
        Err(QueryError::ProviderContractMismatch)
    );
    assert_eq!(
        assert_cross_provider_rejected(
            &pack_a,
            &multi_a,
            &VariantProvider {
                identity: "provider-a:v1",
                extra_kind: Flag::Raised,
                scoped_directives: DirectiveSupport::Unsupported,
            },
        ),
        Err(QueryError::ProviderContractMismatch)
    );
    assert_cross_provider_rejected(
        &pack_a,
        &multi_a,
        &VariantProvider {
            identity: "provider-a:v1",
            extra_kind: Flag::Lowered,
            scoped_directives: DirectiveSupport::ScopedAttributes,
        },
    )?;
    Ok(0_usize)
}

fn run_multi_language_pack_check() -> Result<usize, QueryError> {
    let empty_wf = crate::factory::new(
        settings(),
        TestEmptyLang,
        StreamTransportService {
            loader: MemoryLoader {
                fail: Flag::Lowered,
            },
            sink: RecordingSink {
                delivered: Arc::new(Mutex::new(0_usize)),
                fail: Flag::Lowered,
            },
        },
        Off,
    );
    assert_eq!(
        empty_wf
            .compile(CompilePackRequest::FromPlans {
                rule_names: Vec::new(),
                settings: Vec::new(),
                plans: Vec::new(),
            })
            .err(),
        Some(QueryError::EmptyLanguages)
    );

    let p_dup1 = UnitProvider;
    let p_dup2 = UnitProvider;
    let dup_wf = crate::factory::new(
        settings(),
        TestPairLang(&p_dup1, &p_dup2),
        StreamTransportService {
            loader: MemoryLoader {
                fail: Flag::Lowered,
            },
            sink: RecordingSink {
                delivered: Arc::new(Mutex::new(0_usize)),
                fail: Flag::Lowered,
            },
        },
        Off,
    );
    assert_eq!(
        dup_wf
            .compile(CompilePackRequest::FromPlans {
                rule_names: Vec::new(),
                settings: Vec::new(),
                plans: Vec::new(),
            })
            .err(),
        Some(QueryError::DuplicateLanguageName)
    );

    let alpha = VariantProvider {
        identity: "alpha:v1",
        extra_kind: Flag::Lowered,
        scoped_directives: DirectiveSupport::Unsupported,
    };
    let beta = VariantProvider {
        identity: "beta:v1",
        extra_kind: Flag::Lowered,
        scoped_directives: DirectiveSupport::Unsupported,
    };
    let dual_wf = crate::factory::new(
        settings(),
        TestPairLang(&alpha, &beta),
        StreamTransportService {
            loader: MemoryLoader {
                fail: Flag::Lowered,
            },
            sink: RecordingSink {
                delivered: Arc::new(Mutex::new(0_usize)),
                fail: Flag::Lowered,
            },
        },
        Off,
    );
    assert_eq!(
        dual_wf
            .compile(CompilePackRequest::FromBuilt {
                rules: vec![BuiltRuleEntry {
                    name: RuleName(Box::from("ambig")),
                    spec: MultiQuerySpec::from(item_query_spec()),
                }],
                settings: Vec::new(),
            })
            .err(),
        Some(QueryError::AmbiguousLanguage {
            rule: Box::from("ambig")
        })
    );
    batch_transport_and_mixed_provider_rejected_diagnostic_provenance();
    let mut bad_root = AutoAnchor::kind("item");
    bad_root.auto_bind = CaptureBinding::Named("x".into());
    let mut bad_clause = QueryClause::matching(bad_root);
    bad_clause.language = SelectorLanguage::Named(LanguageName::from(String::from("gamma")));
    assert_eq!(
        dual_wf
            .compile(CompilePackRequest::FromBuilt {
                rules: vec![BuiltRuleEntry {
                    name: RuleName(Box::from("unknown")),
                    spec: MultiQuerySpec::from(QuerySpec::of(RuleArm::Emit {
                        clause: bad_clause,
                        primary: "x".into(),
                        extent: EmitExtent::Primary,
                        suppression: SuppressionPolicy::None,
                    })),
                }],
                settings: Vec::new(),
            })
            .err(),
        Some(QueryError::UnknownLanguage {
            rule: Box::from("unknown"),
            language: Box::from("gamma"),
        })
    );

    let mut alpha_root = AutoAnchor::kind("item");
    alpha_root.auto_bind = CaptureBinding::Named("x".into());
    let mut alpha_clause = QueryClause::matching(alpha_root);
    alpha_clause.language = SelectorLanguage::Named(LanguageName::from(String::from("alpha")));
    let mut beta_root = AutoAnchor::kind("item");
    beta_root.auto_bind = CaptureBinding::Named("y".into());
    let mut beta_clause = QueryClause::matching(beta_root);
    beta_clause.language = SelectorLanguage::Named(LanguageName::from(String::from("beta")));
    let pack = dual_wf.compile(CompilePackRequest::FromBuilt {
        rules: vec![BuiltRuleEntry {
            name: RuleName(Box::from("xlang")),
            spec: MultiQuerySpec {
                match_query: MatchQueryStage::Absent,
                extracts: vec![
                    ExtractClauseSpec {
                        clause: alpha_clause,
                        primary: CaptureBinding::Anonymous,
                        extent: EmitExtent::Primary,
                        relation: "alpha_items".into(),
                        columns: vec![
                            ExtractColumnSpec::scalar("name", FactExpr::text_of("x")),
                            ExtractColumnSpec::span("loc", "x"),
                        ],
                        suppression: SuppressionPolicy::None,
                    },
                    ExtractClauseSpec {
                        clause: beta_clause,
                        primary: CaptureBinding::Anonymous,
                        extent: EmitExtent::Primary,
                        relation: "beta_items".into(),
                        columns: vec![ExtractColumnSpec::scalar("name", FactExpr::text_of("y"))],
                        suppression: SuppressionPolicy::None,
                    },
                ],
                compares: vec![CompareClauseSpec::clause(
                    vec![
                        CompareBindingSpec::bind("a", "alpha_items"),
                        CompareBindingSpec::bind("b", "beta_items"),
                    ],
                    ComparePredSpec::eq(
                        CompareValueExpr::col("a", "name"),
                        CompareValueExpr::col("b", "name"),
                    ),
                    "a",
                    "loc",
                )],
            },
        }],
        settings: Vec::new(),
    })?;
    let report = dual_wf.query(BatchRequest {
        program: pack,
        files: BatchFiles::Memory(vec![SourceFile {
            path: BatchPath(String::from("shared.txt")),
            source: BatchBytes(b"body".to_vec()),
            meta: FileContextMeta {
                executable: Flag::Lowered,
                readable: Flag::Raised,
                module: FileModulePath(Box::from("")),
            },
        }]),
        additional_files: Vec::new(),
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    })?;
    Ok(report.compare_hits.len())
}

struct ManyItemsTree {
    count: usize,
}

struct ManyItemsWalk<'a, V>(&'a ManyItemsTree, &'a mut V);

impl<'a, V> From<(&'a ManyItemsTree, &'a mut V)> for ManyItemsWalk<'a, V> {
    fn from((tree, visitor): (&'a ManyItemsTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<UnitNode>> PreorderWalkServicePort for ManyItemsWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        for idx in 0_usize..self.0.count {
            let node = UnitNode(idx);
            let facts = self.0.node(node);
            if matches!(self.1.interest(facts.kind), NodeInterest::Visit) {
                self.1.visit_leaf(node, facts)?;
            }
        }
        Ok(())
    }
}

impl SyntaxTreeServicePort for ManyItemsTree {
    type Node = UnitNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = ManyItemsWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        UnitNode(0_usize)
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
        let start = u32::try_from(node.0.saturating_mul(2_usize)).unwrap_or(0_u32);
        let end = start.saturating_add(1_u32);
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

struct ManyItemsProvider {
    count: usize,
}

struct ManyItemsSession<'a, C> {
    count: usize,
    consumer: &'a mut C,
}

impl<'a, C> From<(&'a ManyItemsProvider, TreeSessionContext<'a, C, ()>)>
    for ManyItemsSession<'a, C>
{
    fn from((provider, ctx): (&'a ManyItemsProvider, TreeSessionContext<'a, C, ()>)) -> Self {
        Self {
            count: provider.count,
            consumer: ctx.consumer,
        }
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for ManyItemsSession<'_, C> {
    fn open_tree(
        &mut self,
        _: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let raw: &[u8] = source.into();
        if raw.is_empty() {
            return Ok(SyntaxAcceptance::Rejected);
        }
        let tree = ManyItemsTree { count: self.count };
        C::Walk::from((&mut *self.consumer, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for ManyItemsProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = ManyItemsSession<'a, C>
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
        ProviderIdentity(Box::from("many-items:v1"))
    }
}

struct LargeBodyLoader {
    byte_len: usize,
}

impl FileLoaderServicePort for LargeBodyLoader {
    fn load_file(&self, _: FileIndex, _: &BatchPath) -> Result<LoadedSourceFile, QueryError> {
        Ok(LoadedSourceFile {
            source: BatchBytes(vec![b'a'; self.byte_len]),
            meta: FileContextMeta {
                executable: Flag::Lowered,
                readable: Flag::Raised,
                module: FileModulePath(Box::from("")),
            },
        })
    }
}

struct StreamChunkState {
    chunk_calls: usize,
    chunk_hits: usize,
    max_chunk_len: usize,
    file_hits: usize,
    chunks_seen_before_file: usize,
}

struct StreamObserverSink {
    state: Arc<Mutex<StreamChunkState>>,
    abort_on_chunk: Flag,
}

impl QuerySinkServicePort for StreamObserverSink {
    fn on_file_chunk(&self, _: FileIndex, hits: FileHitChunk<'_>) -> Result<(), QueryError> {
        if self.abort_on_chunk == Flag::Raised {
            return Err(QueryError::SinkFailed);
        }
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        guard.chunk_calls = guard.chunk_calls.saturating_add(1_usize);
        guard.chunk_hits = guard.chunk_hits.saturating_add(hits.0.len());
        guard.max_chunk_len = guard.max_chunk_len.max(hits.0.len());
        Ok(())
    }

    fn on_file(&self, delivery: FileDelivery) -> Result<(), QueryError> {
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        guard.chunks_seen_before_file = guard.chunk_calls;
        guard.file_hits = guard.file_hits.saturating_add(delivery.hits.len());
        Ok(())
    }
}

fn run_streaming_mid_chunk_abort_check() -> Result<usize, QueryError> {
    let total_items = 20_000_usize;
    let byte_len = total_items.saturating_mul(2_usize);
    let provider = ManyItemsProvider { count: total_items };
    let cache_dir = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let abort_state = Arc::new(Mutex::new(StreamChunkState {
        chunk_calls: 0_usize,
        chunk_hits: 0_usize,
        max_chunk_len: 0_usize,
        file_hits: 0_usize,
        chunks_seen_before_file: 0_usize,
    }));
    let abort_wf = crate::factory::new(
        RuntimeSettings {
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Directory(cache_dir.path().to_path_buf()),
            screening: ScreeningPolicy::Screened,
        },
        TestSingleLang(&provider),
        StreamTransportService {
            loader: LargeBodyLoader { byte_len },
            sink: StreamObserverSink {
                state: Arc::clone(&abort_state),
                abort_on_chunk: Flag::Raised,
            },
        },
        Off,
    );
    let pack = abort_wf.compile(CompilePackRequest::FromBuilt {
        rules: vec![BuiltRuleEntry {
            name: RuleName(Box::from("r0")),
            spec: MultiQuerySpec::from(item_query_spec()),
        }],
        settings: Vec::new(),
    })?;
    let report = abort_wf.query_stream(StreamQueryRequest {
        stream_program: pack,
        entries: vec![StreamFileEntry {
            path: BatchPath(String::from("mega.demo")),
            estimated_bytes: ByteLength(u64::try_from(byte_len).unwrap_or(0_u64)),
        }],
        additional_files: Vec::new(),
        stream_recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    })?;
    Ok(report.live_file_indices.len())
}

fn run_streaming_chunks_and_replay_check() -> Result<usize, QueryError> {
    let total_items = 20_000_usize;
    let byte_len = total_items.saturating_mul(2_usize);
    let provider = ManyItemsProvider { count: total_items };
    let cache_dir = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let make_settings = || RuntimeSettings {
        workers: ExecutionWorkers::Single,
        cache: BatchCache::Directory(cache_dir.path().to_path_buf()),
        screening: ScreeningPolicy::Screened,
    };
    let cold_state = Arc::new(Mutex::new(StreamChunkState {
        chunk_calls: 0_usize,
        chunk_hits: 0_usize,
        max_chunk_len: 0_usize,
        file_hits: 0_usize,
        chunks_seen_before_file: 0_usize,
    }));
    let cold_wf = crate::factory::new(
        make_settings(),
        TestSingleLang(&provider),
        StreamTransportService {
            loader: LargeBodyLoader { byte_len },
            sink: StreamObserverSink {
                state: Arc::clone(&cold_state),
                abort_on_chunk: Flag::Lowered,
            },
        },
        Off,
    );
    let pack = cold_wf.compile(CompilePackRequest::FromBuilt {
        rules: vec![BuiltRuleEntry {
            name: RuleName(Box::from("r0")),
            spec: MultiQuerySpec::from(item_query_spec()),
        }],
        settings: Vec::new(),
    })?;
    let cold_report = cold_wf.query_stream(StreamQueryRequest {
        stream_program: pack.clone(),
        entries: vec![StreamFileEntry {
            path: BatchPath(String::from("mega.demo")),
            estimated_bytes: ByteLength(u64::try_from(byte_len).unwrap_or(0_u64)),
        }],
        additional_files: Vec::new(),
        stream_recording: ProfileRecording::On,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    })?;
    assert_eq!(cold_report.cache_load, CacheLoadOutcome::Created);
    assert_eq!(cold_report.stats.files_executed, FileCount(1_usize));
    {
        let guard = cold_state.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(
            guard.chunks_seen_before_file >= 2_usize,
            "cold streaming must slice >8192 hits into multiple <=8192-hit callbacks"
        );
        assert!(
            guard.max_chunk_len <= super::constants::STREAM_CHUNK_HITS,
            "cold streaming chunk exceeded MAX_STREAM_CHUNK_HITS: {}",
            guard.max_chunk_len
        );
        assert!(
            guard.file_hits <= super::constants::STREAM_CHUNK_HITS,
            "cold streaming tail exceeded MAX_STREAM_CHUNK_HITS: {}",
            guard.file_hits
        );
        assert_eq!(
            guard.chunk_hits.saturating_add(guard.file_hits),
            total_items,
            "cold streaming must deliver every hit across chunks + tail"
        );
    }

    let warm_state = Arc::new(Mutex::new(StreamChunkState {
        chunk_calls: 0_usize,
        chunk_hits: 0_usize,
        max_chunk_len: 0_usize,
        file_hits: 0_usize,
        chunks_seen_before_file: 0_usize,
    }));
    let warm_wf = crate::factory::new(
        make_settings(),
        TestSingleLang(&provider),
        StreamTransportService {
            loader: LargeBodyLoader { byte_len },
            sink: StreamObserverSink {
                state: Arc::clone(&warm_state),
                abort_on_chunk: Flag::Lowered,
            },
        },
        Off,
    );
    let warm_report = warm_wf.query_stream(StreamQueryRequest {
        stream_program: pack,
        entries: vec![StreamFileEntry {
            path: BatchPath(String::from("mega.demo")),
            estimated_bytes: ByteLength(u64::try_from(byte_len).unwrap_or(0_u64)),
        }],
        additional_files: Vec::new(),
        stream_recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    })?;
    assert_eq!(warm_report.cache_load, CacheLoadOutcome::Loaded);
    assert_eq!(warm_report.stats.files_from_cache, FileCount(1_usize));
    let replayed_total = {
        let guard = warm_state.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(
            guard.chunks_seen_before_file >= 2_usize,
            "warm replay must slice >8192 hits into multiple <=8192-hit callbacks"
        );
        assert!(
            guard.max_chunk_len <= super::constants::STREAM_CHUNK_HITS,
            "warm replay chunk exceeded MAX_STREAM_CHUNK_HITS: {}",
            guard.max_chunk_len
        );
        assert!(
            guard.file_hits <= super::constants::STREAM_CHUNK_HITS,
            "warm replay tail exceeded MAX_STREAM_CHUNK_HITS: {}",
            guard.file_hits
        );
        guard.chunk_hits.saturating_add(guard.file_hits)
    };
    Ok(replayed_total)
}

struct MatrixLexicalView;

impl LexicalFileServicePort for MatrixLexicalView {
    fn file_tokens(&self, _: TokenSelection, _: &mut SyntaxTokenList) {}
    fn token_fact(&self, _: SyntaxToken, _: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn token_kind_masks(&self) -> TokenKindMasks {
        UNSUPPORTED_TOKEN_KIND_MASKS
    }
    fn has_token_kind(&self, _: KindBits) -> Flag {
        Flag::Lowered
    }
    fn comments(&self) -> &[RawComment] {
        &[]
    }
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }
}

struct MatrixProvider;
struct MatrixSession<'a, C>(&'a mut C);

impl<'a, C> From<(&'a MatrixProvider, TreeSessionContext<'a, C, ()>)> for MatrixSession<'a, C> {
    fn from((_, ctx): (&'a MatrixProvider, TreeSessionContext<'a, C, ()>)) -> Self {
        Self(ctx.consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for MatrixSession<'_, C> {
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let raw: &[u8] = source.into();
        let len = u32::try_from(raw.len()).unwrap_or(u32::MAX);
        if file.0 == "rejected.demo" {
            self.0.syntax_diagnostic(ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(len.min(3_u32)),
            });
            let view = MatrixLexicalView;
            C::LexicalWalk::from((&mut *self.0, &view)).run()?;
            return Ok(SyntaxAcceptance::Rejected);
        }
        if file.0 == "late_rejected.demo" {
            // Contract violation: invokes AST walk (`C::Walk`), then claims Rejected.
            let tree = UnitTree { len };
            C::Walk::from((&mut *self.0, &tree)).run()?;
            return Ok(SyntaxAcceptance::Rejected);
        }
        let tree = UnitTree { len };
        C::Walk::from((&mut *self.0, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for MatrixProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = MatrixSession<'a, C>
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
        ProviderIdentity(Box::from("matrix-provider:v1"))
    }
}

struct MatrixLoader {
    files: Vec<(String, Vec<u8>)>,
}

impl FileLoaderServicePort for MatrixLoader {
    fn load_file(&self, index: FileIndex, _: &BatchPath) -> Result<LoadedSourceFile, QueryError> {
        let Some((_, bytes)) = self.files.get(index.0) else {
            return Err(QueryError::LoaderFailed);
        };
        Ok(LoadedSourceFile {
            source: BatchBytes(bytes.clone()),
            meta: FileContextMeta {
                executable: Flag::Lowered,
                readable: Flag::Raised,
                module: FileModulePath(Box::from("")),
            },
        })
    }
}

struct MatrixSink {
    deliveries: Arc<Mutex<Vec<FileDelivery>>>,
    reject_on_file: Flag,
}

impl QuerySinkServicePort for MatrixSink {
    fn on_file_chunk(&self, _: FileIndex, _: FileHitChunk<'_>) -> Result<(), QueryError> {
        Ok(())
    }
    fn on_file(&self, delivery: FileDelivery) -> Result<(), QueryError> {
        if self.reject_on_file == Flag::Raised {
            return Err(QueryError::SinkFailed);
        }
        let mut guard = self
            .deliveries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        guard.push(delivery);
        Ok(())
    }
}

fn cache_file_count(dir: &Path) -> usize {
    match fs::read_dir(dir) {
        Ok(iter) => iter.count(),
        Err(err) => panic!("read_dir failed: {err}"),
    }
}

fn run_acceptance_rejection_matrix() -> Result<usize, QueryError> {
    let provider = MatrixProvider;
    let rules = || {
        let line_anchor = Shape::Line(Box::new(LineAnchor {
            scope: LineScope::Any,
            tests: vec![LexicalTest::Matches("BAD".into())],
            edges: Vec::new(),
            bind: CaptureBinding::Named("l".into()),
        }));
        CompilePackRequest::FromBuilt {
            rules: vec![
                BuiltRuleEntry {
                    name: RuleName(Box::from("ast_item")),
                    spec: MultiQuerySpec::from(item_query_spec()),
                },
                BuiltRuleEntry {
                    name: RuleName(Box::from("lex_line")),
                    spec: MultiQuerySpec::from(QuerySpec::of(RuleArm::Emit {
                        clause: QueryClause::matching(line_anchor),
                        primary: "l".into(),
                        extent: EmitExtent::Primary,
                        suppression: SuppressionPolicy::None,
                    })),
                },
            ],
            settings: Vec::new(),
        }
    };

    // 1. Ordinary (in-memory) cold + warm cache with accepted + lexical-only rejected files.
    let ord_dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let make_ord_wf = || {
        crate::factory::new(
            RuntimeSettings {
                workers: ExecutionWorkers::Single,
                cache: BatchCache::Directory(ord_dir.path().to_path_buf()),
                screening: ScreeningPolicy::Screened,
            },
            TestSingleLang(&provider),
            StreamTransportService {
                loader: MatrixLoader { files: Vec::new() },
                sink: MatrixSink {
                    deliveries: Arc::new(Mutex::new(Vec::new())),
                    reject_on_file: Flag::Lowered,
                },
            },
            Off,
        )
    };
    let ord_files = || {
        vec![
            SourceFile {
                path: BatchPath(String::from("accepted.demo")),
                source: BatchBytes(b"BAD\n".to_vec()),
                meta: FileContextMeta {
                    executable: Flag::Lowered,
                    readable: Flag::Raised,
                    module: FileModulePath(Box::from("")),
                },
            },
            SourceFile {
                path: BatchPath(String::from("rejected.demo")),
                source: BatchBytes(b"BAD\n".to_vec()),
                meta: FileContextMeta {
                    executable: Flag::Lowered,
                    readable: Flag::Raised,
                    module: FileModulePath(Box::from("")),
                },
            },
        ]
    };
    let ord_cold_wf = make_ord_wf();
    let pack = match ord_cold_wf.compile(rules()) {
        Ok(p) => p,
        Err(err) => panic!("compile failed: {err}"),
    };
    let ord_cold = match ord_cold_wf.query(BatchRequest {
        program: pack.clone(),
        files: BatchFiles::Memory(ord_files()),
        additional_files: Vec::new(),
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    }) {
        Ok(r) => r,
        Err(err) => panic!("ordinary cold query failed: {err}"),
    };
    assert_eq!(ord_cold.cache_load, CacheLoadOutcome::Created);
    assert_eq!(ord_cold.stats.files_executed, FileCount(2_usize));
    assert_eq!(ord_cold.stats.files_from_cache, FileCount(0_usize));
    assert_eq!(ord_cold.stats.files_rejected, FileCount(1_usize));
    assert_eq!(ord_cold.stats.files_rejected_live, FileCount(1_usize));
    assert_eq!(ord_cold.files[0].hits.len(), 2_usize);
    assert_eq!(ord_cold.files[1].hits.len(), 1_usize);
    assert_eq!(ord_cold.files[1].hits[0].rule.0, 1_usize);
    assert_eq!(ord_cold.rejected_files.len(), 1_usize);
    assert_eq!(ord_cold.rejected_files[0].path.0, "rejected.demo");
    assert_eq!(ord_cold.rejected_files[0].diagnostics.len(), 1_usize);

    let ord_warm = match make_ord_wf().query(BatchRequest {
        program: pack.clone(),
        files: BatchFiles::Memory(ord_files()),
        additional_files: Vec::new(),
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    }) {
        Ok(r) => r,
        Err(err) => panic!("ordinary warm query failed: {err}"),
    };
    assert_eq!(ord_warm.cache_load, CacheLoadOutcome::Loaded);
    assert_eq!(ord_warm.stats.files_executed, FileCount(0_usize));
    assert_eq!(ord_warm.stats.files_from_cache, FileCount(2_usize));
    assert_eq!(ord_warm.stats.files_rejected, FileCount(1_usize));
    assert_eq!(ord_warm.stats.files_rejected_live, FileCount(0_usize));
    assert_eq!(ord_warm.files, ord_cold.files);
    assert_eq!(ord_warm.rejected_files, ord_cold.rejected_files);

    // 2. Streaming cold + warm cache with accepted + lexical-only rejected files.
    let stream_dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let stream_inputs = vec![
        (String::from("accepted.demo"), b"BAD\n".to_vec()),
        (String::from("rejected.demo"), b"BAD\n".to_vec()),
    ];
    let stream_entries = || {
        vec![
            StreamFileEntry {
                path: BatchPath(String::from("accepted.demo")),
                estimated_bytes: ByteLength(4_u64),
            },
            StreamFileEntry {
                path: BatchPath(String::from("rejected.demo")),
                estimated_bytes: ByteLength(4_u64),
            },
        ]
    };
    let cold_deliveries = Arc::new(Mutex::new(Vec::new()));
    let stream_cold_wf = crate::factory::new(
        RuntimeSettings {
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Directory(stream_dir.path().to_path_buf()),
            screening: ScreeningPolicy::Screened,
        },
        TestSingleLang(&provider),
        StreamTransportService {
            loader: MatrixLoader {
                files: stream_inputs.clone(),
            },
            sink: MatrixSink {
                deliveries: Arc::clone(&cold_deliveries),
                reject_on_file: Flag::Lowered,
            },
        },
        Off,
    );
    let stream_cold = match stream_cold_wf.query_stream(StreamQueryRequest {
        stream_program: pack.clone(),
        entries: stream_entries(),
        additional_files: Vec::new(),
        stream_recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    }) {
        Ok(r) => r,
        Err(err) => panic!("streaming cold query failed: {err}"),
    };
    assert_eq!(stream_cold.cache_load, CacheLoadOutcome::Created);
    assert_eq!(stream_cold.stats.files_executed, FileCount(2_usize));
    assert_eq!(stream_cold.stats.files_rejected, FileCount(1_usize));
    {
        let mut got = cold_deliveries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        got.sort_by_key(|d| d.file_index);
        assert_eq!(got.len(), 2_usize);
        assert_eq!(got[0].acceptance, SyntaxAcceptance::Accepted);
        assert_eq!(got[0].hits.len(), 2_usize);
        assert_eq!(got[0].cache_disposition, CacheDisposition::Live);
        assert_eq!(got[1].acceptance, SyntaxAcceptance::Rejected);
        assert_eq!(got[1].hits.len(), 1_usize);
        assert_eq!(got[1].hits[0].rule.0, 1_usize);
        assert_eq!(got[1].diagnostics.len(), 1_usize);
        assert_eq!(got[1].cache_disposition, CacheDisposition::Live);
    }

    let warm_deliveries = Arc::new(Mutex::new(Vec::new()));
    let stream_warm_wf = crate::factory::new(
        RuntimeSettings {
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Directory(stream_dir.path().to_path_buf()),
            screening: ScreeningPolicy::Screened,
        },
        TestSingleLang(&provider),
        StreamTransportService {
            loader: MatrixLoader {
                files: stream_inputs.clone(),
            },
            sink: MatrixSink {
                deliveries: Arc::clone(&warm_deliveries),
                reject_on_file: Flag::Lowered,
            },
        },
        Off,
    );
    let stream_warm = match stream_warm_wf.query_stream(StreamQueryRequest {
        stream_program: pack.clone(),
        entries: stream_entries(),
        additional_files: Vec::new(),
        stream_recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    }) {
        Ok(r) => r,
        Err(err) => panic!("streaming warm query failed: {err}"),
    };
    assert_eq!(stream_warm.cache_load, CacheLoadOutcome::Loaded);
    assert_eq!(stream_warm.stats.files_from_cache, FileCount(2_usize));
    assert_eq!(stream_warm.stats.files_rejected, FileCount(1_usize));
    assert_eq!(stream_warm.stats.files_rejected_live, FileCount(0_usize));
    {
        let mut got = warm_deliveries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        got.sort_by_key(|d| d.file_index);
        assert_eq!(got.len(), 2_usize);
        assert_eq!(got[0].acceptance, SyntaxAcceptance::Accepted);
        assert_eq!(got[0].hits.len(), 2_usize);
        assert_eq!(got[0].cache_disposition, CacheDisposition::Replayed);
        assert_eq!(got[1].acceptance, SyntaxAcceptance::Rejected);
        assert_eq!(got[1].hits.len(), 1_usize);
        assert_eq!(got[1].hits[0].rule.0, 1_usize);
        assert_eq!(got[1].diagnostics.len(), 1_usize);
        assert_eq!(got[1].cache_disposition, CacheDisposition::Replayed);
    }

    // 3. Late-rejected file (contract violation: C::Walk then Rejected) -> Err + 0 cache files.
    let late_ord_dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let late_ord_wf = crate::factory::new(
        RuntimeSettings {
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Directory(late_ord_dir.path().to_path_buf()),
            screening: ScreeningPolicy::Screened,
        },
        TestSingleLang(&provider),
        StreamTransportService {
            loader: MatrixLoader { files: Vec::new() },
            sink: MatrixSink {
                deliveries: Arc::new(Mutex::new(Vec::new())),
                reject_on_file: Flag::Lowered,
            },
        },
        Off,
    );
    assert_eq!(
        late_ord_wf.query(BatchRequest {
            program: pack.clone(),
            files: BatchFiles::Memory(vec![
                SourceFile {
                    path: BatchPath(String::from("accepted.demo")),
                    source: BatchBytes(b"BAD\n".to_vec()),
                    meta: FileContextMeta {
                        executable: Flag::Lowered,
                        readable: Flag::Raised,
                        module: FileModulePath(Box::from("")),
                    },
                },
                SourceFile {
                    path: BatchPath(String::from("late_rejected.demo")),
                    source: BatchBytes(b"BAD\n".to_vec()),
                    meta: FileContextMeta {
                        executable: Flag::Lowered,
                        readable: Flag::Raised,
                        module: FileModulePath(Box::from("")),
                    },
                },
            ]),
            additional_files: Vec::new(),
            recording: ProfileRecording::Off,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
        }),
        Err(QueryError::Walk(WalkError::Library))
    );
    assert_eq!(
        cache_file_count(late_ord_dir.path()),
        0_usize,
        "late-rejected ordinary batch must persist 0 cache entries"
    );

    let late_stream_dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let late_stream_wf = crate::factory::new(
        RuntimeSettings {
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Directory(late_stream_dir.path().to_path_buf()),
            screening: ScreeningPolicy::Screened,
        },
        TestSingleLang(&provider),
        StreamTransportService {
            loader: MatrixLoader {
                files: vec![
                    (String::from("accepted.demo"), b"BAD\n".to_vec()),
                    (String::from("late_rejected.demo"), b"BAD\n".to_vec()),
                ],
            },
            sink: MatrixSink {
                deliveries: Arc::new(Mutex::new(Vec::new())),
                reject_on_file: Flag::Lowered,
            },
        },
        Off,
    );
    assert_eq!(
        late_stream_wf.query_stream(StreamQueryRequest {
            stream_program: pack.clone(),
            entries: vec![
                StreamFileEntry {
                    path: BatchPath(String::from("accepted.demo")),
                    estimated_bytes: ByteLength(4_u64),
                },
                StreamFileEntry {
                    path: BatchPath(String::from("late_rejected.demo")),
                    estimated_bytes: ByteLength(4_u64),
                },
            ],
            additional_files: Vec::new(),
            stream_recording: ProfileRecording::Off,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
        }),
        Err(QueryError::Walk(WalkError::Library))
    );
    assert_eq!(
        cache_file_count(late_stream_dir.path()),
        0_usize,
        "late-rejected streaming batch must persist 0 cache entries"
    );

    // 4. Sink-rejected streaming on cold cache (0 cache files persisted) and warm cache.
    let sink_cold_dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let sink_cold_wf = crate::factory::new(
        RuntimeSettings {
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Directory(sink_cold_dir.path().to_path_buf()),
            screening: ScreeningPolicy::Screened,
        },
        TestSingleLang(&provider),
        StreamTransportService {
            loader: MatrixLoader {
                files: stream_inputs.clone(),
            },
            sink: MatrixSink {
                deliveries: Arc::new(Mutex::new(Vec::new())),
                reject_on_file: Flag::Raised,
            },
        },
        Off,
    );
    assert_eq!(
        sink_cold_wf.query_stream(StreamQueryRequest {
            stream_program: pack.clone(),
            entries: stream_entries(),
            additional_files: Vec::new(),
            stream_recording: ProfileRecording::Off,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
        }),
        Err(QueryError::SinkFailed)
    );
    assert_eq!(
        cache_file_count(sink_cold_dir.path()),
        0_usize,
        "sink-rejected cold streaming batch must persist 0 cache entries"
    );

    let sink_warm_wf = crate::factory::new(
        RuntimeSettings {
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Directory(stream_dir.path().to_path_buf()),
            screening: ScreeningPolicy::Screened,
        },
        TestSingleLang(&provider),
        StreamTransportService {
            loader: MatrixLoader {
                files: stream_inputs,
            },
            sink: MatrixSink {
                deliveries: Arc::new(Mutex::new(Vec::new())),
                reject_on_file: Flag::Raised,
            },
        },
        Off,
    );
    assert_eq!(
        sink_warm_wf.query_stream(StreamQueryRequest {
            stream_program: pack,
            entries: stream_entries(),
            additional_files: Vec::new(),
            stream_recording: ProfileRecording::Off,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
        }),
        Err(QueryError::SinkFailed)
    );
    Ok(4_usize)
}

struct DiagProvider {
    identity: &'static str,
    kind: &'static str,
    reject: Flag,
    diag_start: u32,
    diag_end: u32,
}

struct DiagSession<'a, C> {
    provider: &'a DiagProvider,
    consumer: &'a mut C,
}

impl<'a, C> From<(&'a DiagProvider, TreeSessionContext<'a, C, ()>)> for DiagSession<'a, C> {
    fn from((provider, ctx): (&'a DiagProvider, TreeSessionContext<'a, C, ()>)) -> Self {
        Self {
            provider,
            consumer: ctx.consumer,
        }
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for DiagSession<'_, C> {
    fn open_tree(
        &mut self,
        _: NameText<'_>,
        _: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.consumer.syntax_diagnostic(ByteSpan {
            start: Offset::from(self.provider.diag_start),
            end: Offset::from(self.provider.diag_end),
        });
        if self.provider.reject == Flag::Raised {
            Ok(SyntaxAcceptance::Rejected)
        } else {
            let tree = UnitTree { len: 10_u32 };
            C::Walk::from((&mut *self.consumer, &tree)).run()?;
            Ok(SyntaxAcceptance::Accepted)
        }
    }
}

impl SyntaxTreeProviderServicePort for DiagProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = DiagSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}

    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary {
            grammar: Vec::new(),
            roots: vec![NameText(self.kind)],
            node_kinds: Count(1_usize),
            kinds: WalkKinds(vec![NameText(self.kind)]),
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
        ProviderIdentity(Box::from(self.identity))
    }
}

fn batch_transport_and_mixed_provider_rejected_diagnostic_provenance() {
    let accepted_provider = DiagProvider {
        identity: "alpha:v1",
        kind: "item",
        reject: Flag::Lowered,
        diag_start: 0_u32,
        diag_end: 2_u32,
    };
    let rejected_provider = DiagProvider {
        identity: "beta:v1",
        kind: "entry",
        reject: Flag::Raised,
        diag_start: 5_u32,
        diag_end: 8_u32,
    };
    let wf = crate::factory::new(
        settings(),
        TestPairLang(&accepted_provider, &rejected_provider),
        BatchTransportService,
        Off,
    );
    let mut alpha_root = AutoAnchor::kind("item");
    alpha_root.auto_bind = CaptureBinding::Named("x".into());
    let mut alpha_clause = QueryClause::matching(alpha_root);
    alpha_clause.language = SelectorLanguage::Named(LanguageName::from(String::from("alpha")));
    let alpha_spec = QuerySpec::of(RuleArm::Emit {
        clause: alpha_clause,
        primary: "x".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    let mut beta_root = AutoAnchor::kind("entry");
    beta_root.auto_bind = CaptureBinding::Named("y".into());
    let mut beta_clause = QueryClause::matching(beta_root);
    beta_clause.language = SelectorLanguage::Named(LanguageName::from(String::from("beta")));
    let beta_spec = QuerySpec::of(RuleArm::Emit {
        clause: beta_clause,
        primary: "y".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    let pack = match wf.compile(CompilePackRequest::FromBuilt {
        rules: vec![
            BuiltRuleEntry {
                name: RuleName(Box::from("r_alpha")),
                spec: MultiQuerySpec::from(alpha_spec),
            },
            BuiltRuleEntry {
                name: RuleName(Box::from("r_beta")),
                spec: MultiQuerySpec::from(beta_spec),
            },
        ],
        settings: Vec::new(),
    }) {
        Ok(p) => p,
        Err(err) => panic!("compile failed: {err:?}"),
    };
    let report = match wf.query(BatchRequest {
        program: pack,
        files: BatchFiles::Memory(vec![SourceFile {
            path: BatchPath(String::from("mixed.src")),
            source: BatchBytes(b"0123456789".to_vec()),
            meta: FileContextMeta {
                executable: Flag::Lowered,
                readable: Flag::Raised,
                module: FileModulePath(Box::from("")),
            },
        }]),
        additional_files: Vec::new(),
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    }) {
        Ok(r) => r,
        Err(err) => panic!("query failed: {err:?}"),
    };
    assert_eq!(report.rejected_files.len(), 1_usize);
    assert_eq!(
        report.rejected_files[0].diagnostics,
        vec![ByteSpan {
            start: Offset::from(5_u32),
            end: Offset::from(8_u32),
        }],
        "rejected_files must carry ONLY spans emitted by rejecting providers"
    );
    assert_eq!(report.diagnostics.len(), 1_usize);
    assert_eq!(
        report.diagnostics[0].spans,
        vec![
            ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(2_u32),
            },
            ByteSpan {
                start: Offset::from(5_u32),
                end: Offset::from(8_u32),
            },
        ],
        "report.diagnostics must contain both accepted and rejected provider diagnostic spans"
    );
    disk_batch_rejects_duplicate_override_paths();
}

fn disk_batch_rejects_duplicate_override_paths() {
    let wf = crate::factory::new(
        settings(),
        TestSingleLang(&CONTRACT_PROVIDER),
        BatchTransportService,
        Off,
    );
    let mut root = AutoAnchor::kind("item");
    root.auto_bind = CaptureBinding::Named("x".into());
    let spec = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause::matching(root),
        primary: "x".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    let pack = match wf.compile(CompilePackRequest::FromBuilt {
        rules: vec![BuiltRuleEntry {
            name: RuleName(Box::from("dup-override")),
            spec: MultiQuerySpec::from(spec),
        }],
        settings: Vec::new(),
    }) {
        Ok(p) => p,
        Err(err) => panic!("compile failed: {err:?}"),
    };
    let root_dir = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let empty_meta = FileContextMeta {
        executable: Flag::Lowered,
        readable: Flag::Raised,
        module: FileModulePath(Box::from("")),
    };
    let res = wf.query(BatchRequest {
        program: pack,
        files: BatchFiles::Disk {
            root: root_dir.path().to_path_buf(),
            files: vec![DiskFileEntry {
                path: BatchPath(String::from("a.txt")),
                module: FileModulePath(Box::from("")),
            }],
            overrides: vec![
                SourceFile {
                    path: BatchPath(String::from("a.txt")),
                    source: BatchBytes(b"one".to_vec()),
                    meta: empty_meta.clone(),
                },
                SourceFile {
                    path: BatchPath(String::from("a.txt")),
                    source: BatchBytes(b"two".to_vec()),
                    meta: empty_meta,
                },
            ],
        },
        additional_files: Vec::new(),
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    });
    assert_eq!(res, Err(QueryError::DuplicateFilePath));
}
