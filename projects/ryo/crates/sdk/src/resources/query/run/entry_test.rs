//! Behavioral unit tests for the `query run` SDK entry covering all operations and error variants.

use super::errors::RunError;
use super::interface::{FileLoaderServicePort, QuerySinkServicePort, RunEntryServicePort as _};
use super::types::{
    BatchBytes, BatchCache, BatchPath, BuiltMultiQueryPackSpec, BuiltMultiQueryRule,
    BuiltQueryPackSpec, BuiltQueryRule, ByteOffset, CompiledMultiFileQuery, CompiledQuery,
    CorpusFileMeta, ExecutionWorkers, FileContextMeta, FileDelivery, FileIndex, HostedCell,
    HostedCellType, HostedColumnNullability, HostedColumnSpec, HostedRelationSpec, HostedRow,
    HostedTable, LoadedSourceFile, MultiFilePackSpec, MultiFileRuleSpec, MultiFileRunRequest,
    ProfileRecording, ProgramFingerprintDigest, ProviderName, QueryPackSpec, RejectedFilePolicy,
    RuleSource, RunRequest, ScreeningPolicy, SdkByteCount, SdkCellNumber, SdkCellText,
    SdkClauseCount, SdkColumnName, SdkCorpusBytes, SdkFileModule, SdkHitChunk, SdkLineCount,
    SdkRelationName, SdkRuleCount, SdkRuleName, SdkRuleSource, SdkSettings, SourceFile,
    StreamFileEntry, StreamRunRequest,
};
use crate::cases::{self, Case, CaseName, Expect, Word};
use instrumentation::Off;
use ryo_engine::inbound::use_cases::query::errors::QueryError;
use ryo_engine::inbound::use_cases::query::interface::{
    FileLoaderServicePort as CoreFileLoaderServicePort,
    QuerySinkServicePort as CoreQuerySinkServicePort, QueryUseCase,
};
use ryo_engine::inbound::use_cases::query::types::{
    AdapterIdentifier, BatchCache as CoreBatchCache, BatchExecutionStats,
    BatchPath as CoreBatchPath, CacheLoadOutcome as CoreCacheLoadOutcome, ClauseCount,
    ComparisonCompleteness as CoreComparisonCompleteness, CompileMultiRequest, CompilePackRequest,
    CompiledMultiPack, CompiledPack, ExecutionWorkers as CoreExecutionWorkers,
    ExpectedHostedSchema, ExtractedRowCount, FileCount, FileDelivery as CoreFileDelivery,
    FileFindings as CoreFileFindings, FileHitChunk as CoreFileHitChunk, FileIndex as CoreFileIndex,
    LoadedSourceFile as CoreLoadedSourceFile, MultiFileExecutionStats, MultiFileReport,
    MultiFileRequest, QueryReport, QueryRequest, QuerySettings,
    RecordedProfile as CoreRecordedProfile, RuleName as CoreRuleName, RuleSourceEntry,
    RuleSourceText as CoreRuleSourceText, ScreeningPolicy as CoreScreeningPolicy,
    StreamQueryReport, StreamQueryRequest,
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
use ryo_operators::compare::errors::CompareExecError;
use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};
use ryo_plan::compare_plan::types::{ComparePlan, ExtractPlan, QueryPlan, StageOneMatch};
use ryo_plan::query_builder::types::{
    CaptureBinding, CompareBindingSpec, CompareClauseSpec, ComparePredSpec, CompareValueExpr,
    EmitExtent, ExtractClauseSpec, ExtractColumnSpec, FactComparison, FactExpr, FileFilter,
    MatchQueryStage, MultiQuerySpec, NodeAnchor, QueryClause, QuerySpec, RuleArm,
    SuppressionPolicy,
};
use std::fs;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct SdkTestNode(usize);

struct SdkTestTree {
    len: u32,
}

struct SdkTestWalk<'a, V>(&'a SdkTestTree, &'a mut V);

impl<'a, V> From<(&'a SdkTestTree, &'a mut V)> for SdkTestWalk<'a, V> {
    fn from((tree, visitor): (&'a SdkTestTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<SdkTestNode>> PreorderWalkServicePort for SdkTestWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let facts = self.0.node(SdkTestNode(0_usize));
        match self.1.interest(facts.kind) {
            NodeInterest::Visit => self.1.visit_leaf(SdkTestNode(0_usize), facts),
            NodeInterest::SkipSubtree | NodeInterest::DescendOnly | NodeInterest::AncestorsOnly => {
                Ok(())
            }
        }
    }
}

impl SyntaxTreeServicePort for SdkTestTree {
    type Node = SdkTestNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = SdkTestWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        SdkTestNode(0_usize)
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

struct SdkTestProvider {
    identity: &'static str,
    extra_kind: Flag,
    scoped_directives: DirectiveSupport,
}

struct SdkTestSession<'a, C>(&'a mut C);

impl<'a, C> From<(&'a SdkTestProvider, TreeSessionContext<'a, C, ()>)> for SdkTestSession<'a, C> {
    fn from((_, ctx): (&'a SdkTestProvider, TreeSessionContext<'a, C, ()>)) -> Self {
        Self(ctx.consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for SdkTestSession<'_, C> {
    fn open_tree(
        &mut self,
        _: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let raw: &[u8] = source.into();
        if raw.is_empty() {
            return Ok(SyntaxAcceptance::Rejected);
        }
        let tree = SdkTestTree {
            len: u32::try_from(raw.len()).unwrap_or(u32::MAX),
        };
        C::Walk::from((&mut *self.0, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for SdkTestProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = SdkTestSession<'a, C>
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

const DEFAULT_TEST_PROVIDER: SdkTestProvider = SdkTestProvider {
    identity: "sdk-test:v1",
    extra_kind: Flag::Lowered,
    scoped_directives: DirectiveSupport::Unsupported,
};

fn test_query_settings() -> QuerySettings {
    QuerySettings {
        adapter_id: AdapterIdentifier(String::from("sdk-test")),
        workers: CoreExecutionWorkers::Single,
        cache: CoreBatchCache::Off,
        screening: CoreScreeningPolicy::Screened,
        modules: Vec::new(),
    }
}

/// Compile a valid sealed empty Stage-1 pack through `ryo_engine::factory::new`.
pub(super) fn compile_empty_pack() -> CompiledPack {
    let wf = ryo_engine::factory::new(
        test_query_settings(),
        &DEFAULT_TEST_PROVIDER,
        TestCoreLoader,
        TestCoreSink,
        Off,
    );
    match wf.compile(CompilePackRequest::FromPlans {
        rule_names: Vec::new(),
        settings: Vec::new(),
        plans: Vec::new(),
    }) {
        Ok(pack) => pack,
        Err(err) => panic!("compile_empty_pack failed: {err}"),
    }
}

fn compile_pack_with_rule_count(rule_count: usize) -> CompiledPack {
    if rule_count == 0_usize {
        return compile_empty_pack();
    }
    let wf = ryo_engine::factory::new(
        test_query_settings(),
        &DEFAULT_TEST_PROVIDER,
        TestCoreLoader,
        TestCoreSink,
        Off,
    );
    let rules = (0_usize..rule_count)
        .map(|idx| RuleSourceEntry {
            name: CoreRuleName(Box::from(format!("r{idx}"))),
            source: CoreRuleSourceText(Box::from("match x: item; emit x;")),
        })
        .collect();
    match wf.compile(CompilePackRequest::FromSources {
        rules,
        settings: Vec::new(),
    }) {
        Ok(pack) => pack,
        Err(err) => panic!("compile_pack_with_rule_count failed: {err}"),
    }
}

fn compile_empty_multi_pack(
    expected_hosted_schemas: Vec<ExpectedHostedSchema>,
) -> CompiledMultiPack {
    let wf = ryo_engine::factory::new(
        test_query_settings(),
        &DEFAULT_TEST_PROVIDER,
        TestCoreLoader,
        TestCoreSink,
        Off,
    );
    match wf.compile_multi(CompileMultiRequest::FromQueryPlan {
        query_plan: QueryPlan {
            match_plan: StageOneMatch::Absent,
            extract_plan: ExtractPlan::empty(),
            compare_plan: ComparePlan {
                clauses: Vec::new(),
            },
        },
        expected_hosted_schemas,
    }) {
        Ok(pack) => pack,
        Err(err) => panic!("compile_empty_multi_pack failed: {err}"),
    }
}

/// No-op core loader for entry unit tests.
struct TestCoreLoader;

impl CoreFileLoaderServicePort for TestCoreLoader {
    fn load_file(
        &self,
        index: CoreFileIndex,
        path: &CoreBatchPath,
    ) -> Result<CoreLoadedSourceFile, QueryError> {
        if index.0 == usize::MAX || path.0.is_empty() {
            return Err(QueryError::LoaderFailed);
        }
        Err(QueryError::LoaderFailed)
    }
}

/// No-op core sink for entry unit tests.
struct TestCoreSink;

impl CoreQuerySinkServicePort for TestCoreSink {
    fn on_file_chunk(
        &self,
        file_index: CoreFileIndex,
        hits: CoreFileHitChunk<'_>,
    ) -> Result<(), QueryError> {
        if file_index.0 == usize::MAX && hits.0.is_empty() {
            return Err(QueryError::SinkFailed);
        }
        Ok(())
    }

    fn on_file(&self, delivery: CoreFileDelivery) -> Result<(), QueryError> {
        if delivery.path.0.is_empty() {
            return Err(QueryError::SinkFailed);
        }
        Ok(())
    }
}

impl FileLoaderServicePort for TestCoreLoader {
    fn load_file(&self, index: FileIndex, path: &BatchPath) -> Result<LoadedSourceFile, RunError> {
        if index.0 == usize::MAX || path.0.is_empty() {
            return Err(RunError::LoaderFailed);
        }
        Err(RunError::LoaderFailed)
    }
}

impl QuerySinkServicePort for TestCoreSink {
    fn on_file_chunk(&self, file_index: FileIndex, hits: SdkHitChunk<'_>) -> Result<(), RunError> {
        if file_index.0 == usize::MAX && hits.0.is_empty() {
            return Err(RunError::SinkFailed);
        }
        Ok(())
    }

    fn on_file(&self, delivery: FileDelivery) -> Result<(), RunError> {
        if delivery.delivery_path.0.is_empty() {
            return Err(RunError::SinkFailed);
        }
        Ok(())
    }
}

/// Configurable workflow response mode for entry tests.
#[derive(Clone, Debug)]
enum StubOutcome {
    /// Succeed on all operations.
    Succeed,
    /// Fail every operation with this `QueryError`.
    Fail(QueryError),
}

/// Fake `QueryUseCase` exercising every SDK entry operation and failure mapping.
struct EntryStubWorkflow {
    /// Outcome policy for this test case.
    outcome: StubOutcome,
}

impl QueryUseCase for EntryStubWorkflow {
    type Loader = TestCoreLoader;
    type Sink = TestCoreSink;

    fn compile(&self, request: CompilePackRequest) -> Result<CompiledPack, QueryError> {
        if let StubOutcome::Fail(err) = &self.outcome {
            return Err(err.clone());
        }
        let rule_count = match request {
            CompilePackRequest::FromSources { rules, .. } => rules.len(),
            CompilePackRequest::FromBuilt { rules, .. } => rules.len(),
            CompilePackRequest::FromPlans { plans, .. } => plans.len(),
        };
        Ok(compile_pack_with_rule_count(rule_count))
    }

    fn compile_multi(&self, request: CompileMultiRequest) -> Result<CompiledMultiPack, QueryError> {
        if let StubOutcome::Fail(err) = &self.outcome {
            return Err(err.clone());
        }
        let expected_hosted_schemas = match request {
            CompileMultiRequest::FromSources {
                expected_hosted_schemas,
                ..
            }
            | CompileMultiRequest::FromBuilt {
                expected_hosted_schemas,
                ..
            }
            | CompileMultiRequest::FromQueryPlan {
                expected_hosted_schemas,
                ..
            }
            | CompileMultiRequest::FromPlans {
                expected_hosted_schemas,
                ..
            } => expected_hosted_schemas,
        };
        Ok(compile_empty_multi_pack(expected_hosted_schemas))
    }

    fn query(&self, request: QueryRequest) -> Result<QueryReport, QueryError> {
        if let StubOutcome::Fail(err) = &self.outcome {
            return Err(err.clone());
        }
        let files = request
            .files
            .iter()
            .enumerate()
            .map(|(idx, _)| CoreFileFindings {
                file_index: CoreFileIndex(idx),
                hits: vec![DirectHit {
                    rule: RuleOrdinal(0_usize),
                    id: NodeIdentity {
                        start: Offset::from(0_u32),
                        end: Offset::from(3_u32),
                        kind: KindBits::from(1_u16),
                    },
                    start: Offset::from(0_u32),
                    end: Offset::from(3_u32),
                }],
            })
            .collect();
        Ok(QueryReport {
            files,
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            live_file_indices: vec![CoreFileIndex(0_usize)],
            replayed_file_indices: Vec::new(),
            stats: BatchExecutionStats {
                files_executed: FileCount(request.files.len()),
                files_from_cache: FileCount(0_usize),
                files_rejected: FileCount(0_usize),
                files_rejected_live: FileCount(0_usize),
            },
            cache_load: CoreCacheLoadOutcome::Disabled,
            profile: CoreRecordedProfile::Off,
        })
    }

    fn query_stream(&self, request: StreamQueryRequest) -> Result<StreamQueryReport, QueryError> {
        if let StubOutcome::Fail(err) = &self.outcome {
            return Err(err.clone());
        }
        Ok(StreamQueryReport {
            live_file_indices: (0_usize..request.entries.len())
                .map(CoreFileIndex)
                .collect(),
            replayed_file_indices: Vec::new(),
            stats: BatchExecutionStats {
                files_executed: FileCount(request.entries.len()),
                files_from_cache: FileCount(0_usize),
                files_rejected: FileCount(0_usize),
                files_rejected_live: FileCount(0_usize),
            },
            cache_load: CoreCacheLoadOutcome::Disabled,
            profile: CoreRecordedProfile::Off,
        })
    }

    fn query_multi(&self, request: MultiFileRequest) -> Result<MultiFileReport, QueryError> {
        if let StubOutcome::Fail(err) = &self.outcome {
            return Err(err.clone());
        }
        Ok(MultiFileReport {
            files: Vec::new(),
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            compare_hits: Vec::new(),
            completeness: CoreComparisonCompleteness::Complete,
            stats: MultiFileExecutionStats {
                files_executed: FileCount(request.files.len()),
                files_extracted: FileCount(request.files.len()),
                files_rejected: FileCount(0_usize),
                rows_extracted: ExtractedRowCount(0_usize),
                compare_clauses_executed: ClauseCount(0_usize),
            },
            profile: CoreRecordedProfile::Off,
        })
    }
}

/// Operation scenario exercised by `CASES`.
#[derive(Clone, Debug)]
enum EntryScenario {
    /// Compile a Stage-1 rule pack.
    Compile(QueryPackSpec),
    /// Compile a 2-stage multi-file rule pack.
    CompileMulti(MultiFilePackSpec),
    /// Execute an in-memory batch run.
    Run(Box<RunRequest>),
    /// Execute a streaming batch run.
    RunStream(Box<StreamRunRequest>),
    /// Execute a 2-stage multi-file run.
    RunMulti(Box<MultiFileRunRequest>),
    /// Live SDK cross-provider rejection check across run, run_stream, and run_multi.
    LiveCrossProviderMismatch,
    /// Live SDK hosted span validation rejecting unknown `src/ghost.demo:0..2`.
    LiveHostedGhostSpan,
    /// Live SDK hosted row validation rejecting mismatched cell types.
    LiveHostedMismatchedCellType,
    /// Live SDK typed `compile_queries` parity and Stage-0 file filter check.
    LiveBuiltQueryParity,
    /// Live SDK typed `compile_multi_queries` extract + equi-join compare execution.
    LiveBuiltMultiQuery,
}

/// Declarative input pairing a scenario with a workflow stub outcome.
struct EntryInput {
    /// Scenario to dispatch on `RunEntryServicePort`.
    scenario: EntryScenario,
    /// Stub workflow outcome.
    outcome: StubOutcome,
}

/// Observed count summary returned by `subject`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ObservedCount(usize);

/// Input type tested by `CASES`.
type Input = EntryInput;
/// Success value produced by `subject`.
type Value = ObservedCount;
/// Failure returned by `RunEntryServicePort`.
type Failure = RunError;

/// Build an empty compiled Stage-1 handle.
fn empty_compiled() -> CompiledQuery {
    let pack = compile_empty_pack();
    let compiled_fingerprint = ProgramFingerprintDigest(pack.fingerprint().0);
    let compiled_profile = pack.program().profile.clone();
    CompiledQuery {
        compiled_pack: pack,
        compiled_fingerprint,
        compiled_rule_count: SdkRuleCount(1_usize),
        compiled_kind_names: Vec::new(),
        compiled_profile,
    }
}

/// Build an empty compiled 2-stage handle.
fn empty_multi_compiled() -> CompiledMultiFileQuery {
    let multi_pack = compile_empty_multi_pack(Vec::new());
    let multi_fingerprint = ProgramFingerprintDigest(multi_pack.fingerprint().0);
    CompiledMultiFileQuery {
        multi_pack,
        multi_fingerprint,
        extract_clauses: SdkClauseCount(0_usize),
    }
}

/// Build a valid single-file `RunRequest`.
fn valid_run_request() -> RunRequest {
    RunRequest {
        program: empty_compiled(),
        files: vec![SourceFile {
            path: BatchPath(String::from("sample.demo")),
            source: BatchBytes(b"body".to_vec()),
        }],
        recording: ProfileRecording::Off,
    }
}

/// Build a failing input triggering `err` on `run`.
fn fail_run(err: QueryError) -> EntryInput {
    EntryInput {
        scenario: EntryScenario::Run(Box::new(valid_run_request())),
        outcome: StubOutcome::Fail(err),
    }
}

/// Declarative entry test cases covering every operation and every `RunError` variant.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("compiles_stage_one_pack"),
        word: Word::Succeeds,
        input: || EntryInput {
            scenario: EntryScenario::Compile(QueryPackSpec {
                pack_rules: vec![RuleSource {
                    rule_name: SdkRuleName(String::from("r0")),
                    rule_source: SdkRuleSource(String::from("match x: item; emit x;")),
                }],
                pack_settings: Vec::new(),
            }),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Value(|| ObservedCount(1_usize)),
    },
    Case {
        name: CaseName("compiles_and_runs_typed_stage_one_queries"),
        word: Word::Succeeds,
        input: || EntryInput {
            scenario: EntryScenario::LiveBuiltQueryParity,
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Value(|| ObservedCount(1_usize)),
    },
    Case {
        name: CaseName("compiles_and_runs_typed_multi_stage_queries"),
        word: Word::Succeeds,
        input: || EntryInput {
            scenario: EntryScenario::LiveBuiltMultiQuery,
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Value(|| ObservedCount(2_usize)),
    },
    Case {
        name: CaseName("compiles_multi_file_pack"),
        word: Word::Succeeds,
        input: || EntryInput {
            scenario: EntryScenario::CompileMulti(MultiFilePackSpec {
                multi_rules: vec![MultiFileRuleSpec {
                    multi_rule_name: SdkRuleName(String::from("m0")),
                    multi_rule_source: SdkRuleSource(String::from("match x: item; emit x;")),
                    multi_rule_params: Vec::new(),
                }],
                hosted_specs: vec![HostedRelationSpec {
                    rel_name: SdkRelationName(String::from("owners")),
                    rel_columns: vec![HostedColumnSpec {
                        col_name: SdkColumnName(String::from("file")),
                        cell_type: HostedCellType::File,
                        nullability: HostedColumnNullability::NonNull,
                    }],
                }],
            }),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Value(|| ObservedCount(0_usize)),
    },
    Case {
        name: CaseName("runs_in_memory_batch"),
        word: Word::Succeeds,
        input: || EntryInput {
            scenario: EntryScenario::Run(Box::new(valid_run_request())),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Value(|| ObservedCount(1_usize)),
    },
    Case {
        name: CaseName("runs_stream_batch"),
        word: Word::Succeeds,
        input: || EntryInput {
            scenario: EntryScenario::RunStream(Box::new(StreamRunRequest {
                stream_program: empty_compiled(),
                stream_files: vec![StreamFileEntry {
                    stream_path: BatchPath(String::from("sample.demo")),
                    estimated_bytes: SdkByteCount(4_u64),
                }],
                stream_recording: ProfileRecording::Off,
            })),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Value(|| ObservedCount(1_usize)),
    },
    Case {
        name: CaseName("runs_multi_file_batch"),
        word: Word::Succeeds,
        input: || EntryInput {
            scenario: EntryScenario::RunMulti(Box::new(MultiFileRunRequest {
                multi_program: empty_multi_compiled(),
                multi_files: vec![SourceFile {
                    path: BatchPath(String::from("sample.demo")),
                    source: BatchBytes(b"body".to_vec()),
                }],
                additional_files: vec![CorpusFileMeta {
                    corpus_path: BatchPath(String::from("extra.txt")),
                    corpus_lines: SdkLineCount(1_u64),
                    corpus_bytes: SdkCorpusBytes(4_usize),
                }],
                hosted_tables: Vec::new(),
                multi_recording: ProfileRecording::Off,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
            })),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Value(|| ObservedCount(1_usize)),
    },
    Case {
        name: CaseName("refuses_empty_batch"),
        word: Word::Refuses,
        input: || EntryInput {
            scenario: EntryScenario::Run(Box::new(RunRequest {
                program: empty_compiled(),
                files: Vec::new(),
                recording: ProfileRecording::Off,
            })),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Error(|| RunError::EmptyFiles),
    },
    Case {
        name: CaseName("refuses_blank_path"),
        word: Word::Refuses,
        input: || EntryInput {
            scenario: EntryScenario::Run(Box::new(RunRequest {
                program: empty_compiled(),
                files: vec![SourceFile {
                    path: BatchPath(String::from("  ")),
                    source: BatchBytes(b"body".to_vec()),
                }],
                recording: ProfileRecording::Off,
            })),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Error(|| RunError::BlankPath),
    },
    Case {
        name: CaseName("refuses_empty_rule_pack"),
        word: Word::Refuses,
        input: || EntryInput {
            scenario: EntryScenario::Compile(QueryPackSpec {
                pack_rules: Vec::new(),
                pack_settings: Vec::new(),
            }),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Error(|| RunError::InvalidSpec),
    },
    Case {
        name: CaseName("refuses_reserved_relation_name"),
        word: Word::Refuses,
        input: || EntryInput {
            scenario: EntryScenario::RunMulti(Box::new(MultiFileRunRequest {
                multi_program: empty_multi_compiled(),
                multi_files: Vec::new(),
                additional_files: Vec::new(),
                hosted_tables: vec![HostedTable {
                    table_name: SdkRelationName(String::from("files")),
                    table_columns: vec![SdkColumnName(String::from("path"))],
                    table_rows: Vec::new(),
                }],
                multi_recording: ProfileRecording::Off,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
            })),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Error(|| RunError::ReservedRelationName),
    },
    Case {
        name: CaseName("refuses_duplicate_hosted_relation"),
        word: Word::Refuses,
        input: || EntryInput {
            scenario: EntryScenario::RunMulti(Box::new(MultiFileRunRequest {
                multi_program: empty_multi_compiled(),
                multi_files: Vec::new(),
                additional_files: Vec::new(),
                hosted_tables: vec![
                    HostedTable {
                        table_name: SdkRelationName(String::from("rel")),
                        table_columns: vec![SdkColumnName(String::from("c"))],
                        table_rows: Vec::new(),
                    },
                    HostedTable {
                        table_name: SdkRelationName(String::from("rel")),
                        table_columns: vec![SdkColumnName(String::from("c"))],
                        table_rows: Vec::new(),
                    },
                ],
                multi_recording: ProfileRecording::Off,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
            })),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Error(|| RunError::DuplicateRelationName),
    },
    Case {
        name: CaseName("refuses_invalid_hosted_column"),
        word: Word::Refuses,
        input: || EntryInput {
            scenario: EntryScenario::RunMulti(Box::new(MultiFileRunRequest {
                multi_program: empty_multi_compiled(),
                multi_files: Vec::new(),
                additional_files: Vec::new(),
                hosted_tables: vec![HostedTable {
                    table_name: SdkRelationName(String::from("rel")),
                    table_columns: vec![SdkColumnName(String::from("  "))],
                    table_rows: Vec::new(),
                }],
                multi_recording: ProfileRecording::Off,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
            })),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Error(|| RunError::InvalidHostedRelation),
    },
    Case {
        name: CaseName("refuses_inverted_hosted_span"),
        word: Word::Refuses,
        input: || EntryInput {
            scenario: EntryScenario::RunMulti(Box::new(MultiFileRunRequest {
                multi_program: empty_multi_compiled(),
                multi_files: Vec::new(),
                additional_files: Vec::new(),
                hosted_tables: vec![HostedTable {
                    table_name: SdkRelationName(String::from("rel")),
                    table_columns: vec![SdkColumnName(String::from("s"))],
                    table_rows: vec![HostedRow {
                        cells: vec![HostedCell::Span {
                            span_file: BatchPath(String::from("a.rs")),
                            span_start: ByteOffset(10_u32),
                            span_end: ByteOffset(2_u32),
                        }],
                    }],
                }],
                multi_recording: ProfileRecording::Off,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
            })),
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Error(|| RunError::HostedSchemaMismatch),
    },
    Case {
        name: CaseName("refuses_live_cross_provider_execution_without_polluting_cache"),
        word: Word::Refuses,
        input: || EntryInput {
            scenario: EntryScenario::LiveCrossProviderMismatch,
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Error(|| RunError::ProviderContractMismatch),
    },
    Case {
        name: CaseName("refuses_live_hosted_ghost_span_path"),
        word: Word::Refuses,
        input: || EntryInput {
            scenario: EntryScenario::LiveHostedGhostSpan,
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Error(|| RunError::HostedSchemaMismatch),
    },
    Case {
        name: CaseName("refuses_live_hosted_mismatched_cell_type"),
        word: Word::Refuses,
        input: || EntryInput {
            scenario: EntryScenario::LiveHostedMismatchedCellType,
            outcome: StubOutcome::Succeed,
        },
        expect: Expect::Error(|| RunError::HostedSchemaMismatch),
    },
    Case {
        name: CaseName("maps_compile_failure"),
        word: Word::Fails,
        input: || fail_run(QueryError::PatternPlanFailed),
        expect: Expect::Error(|| RunError::Compile),
    },
    Case {
        name: CaseName("maps_walk_failure"),
        word: Word::Fails,
        input: || fail_run(QueryError::Walk(WalkError::Unsupported)),
        expect: Expect::Error(|| RunError::Walk),
    },
    Case {
        name: CaseName("maps_cache_failure"),
        word: Word::Fails,
        input: || fail_run(QueryError::CacheCorrupt),
        expect: Expect::Error(|| RunError::Cache),
    },
    Case {
        name: CaseName("maps_worker_panic"),
        word: Word::Fails,
        input: || fail_run(QueryError::WorkerPanicked),
        expect: Expect::Error(|| RunError::WorkerPanicked),
    },
    Case {
        name: CaseName("maps_incomplete_stage_one"),
        word: Word::Fails,
        input: || fail_run(QueryError::IncompleteStageOne),
        expect: Expect::Error(|| RunError::IncompleteStageOne),
    },
    Case {
        name: CaseName("maps_duplicate_file_path"),
        word: Word::Fails,
        input: || fail_run(QueryError::DuplicateFilePath),
        expect: Expect::Error(|| RunError::DuplicateFilePath),
    },
    Case {
        name: CaseName("maps_compare_failure"),
        word: Word::Fails,
        input: || fail_run(QueryError::CompareExec(CompareExecError::ColumnOutOfBounds)),
        expect: Expect::Error(|| RunError::Compare),
    },
    Case {
        name: CaseName("maps_loader_failure"),
        word: Word::Fails,
        input: || fail_run(QueryError::LoaderFailed),
        expect: Expect::Error(|| RunError::LoaderFailed),
    },
    Case {
        name: CaseName("maps_sink_failure"),
        word: Word::Fails,
        input: || fail_run(QueryError::SinkFailed),
        expect: Expect::Error(|| RunError::SinkFailed),
    },
    Case {
        name: CaseName("maps_encoding_overflow"),
        word: Word::Fails,
        input: || fail_run(QueryError::EncodingOverflow),
        expect: Expect::Error(|| RunError::EncodingOverflow),
    },
    Case {
        name: CaseName("maps_provider_contract_mismatch"),
        word: Word::Fails,
        input: || fail_run(QueryError::ProviderContractMismatch),
        expect: Expect::Error(|| RunError::ProviderContractMismatch),
    },
];

/// Dispatch one scenario through `super::composition::build`.
fn subject(input: Input) -> Result<Value, Failure> {
    let subscriber = tracing_subscriber::fmt()
        .with_writer(std::io::sink)
        .finish();
    tracing::subscriber::with_default(subscriber, || {
        let entry = super::composition::build(
            EntryStubWorkflow {
                outcome: input.outcome,
            },
            Off,
        );
        match input.scenario {
            EntryScenario::Compile(spec) => {
                Ok(ObservedCount(entry.compile(spec)?.compiled_rule_count.0))
            }
            EntryScenario::CompileMulti(spec) => {
                Ok(ObservedCount(entry.compile_multi(spec)?.extract_clauses.0))
            }
            EntryScenario::Run(req) => Ok(ObservedCount(entry.run(*req)?.files.len())),
            EntryScenario::RunStream(req) => Ok(ObservedCount(
                entry.run_stream(*req)?.stream_live_indices.len(),
            )),
            EntryScenario::RunMulti(req) => Ok(ObservedCount(
                entry.run_multi(*req)?.multi_stats.multi_executed.0,
            )),
            EntryScenario::LiveCrossProviderMismatch => run_live_cross_provider_mismatch_check(),
            EntryScenario::LiveHostedGhostSpan => run_live_hosted_validation_check(Flag::Raised),
            EntryScenario::LiveHostedMismatchedCellType => {
                run_live_hosted_validation_check(Flag::Lowered)
            }
            EntryScenario::LiveBuiltQueryParity => run_live_built_query_parity(),
            EntryScenario::LiveBuiltMultiQuery => run_live_built_multi_query(),
        }
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

#[test]
fn fails() {
    cases::run(CASES, Word::Fails, subject);
}

struct LiveStreamLoader;

impl FileLoaderServicePort for LiveStreamLoader {
    fn load_file(&self, _: FileIndex, _: &BatchPath) -> Result<LoadedSourceFile, RunError> {
        Ok(LoadedSourceFile {
            loaded_source: BatchBytes(b"body".to_vec()),
            loaded_meta: FileContextMeta {
                executable: Flag::Lowered,
                readable: Flag::Raised,
                module: SdkFileModule(Box::from("")),
            },
        })
    }
}

struct LiveStreamSink;

impl QuerySinkServicePort for LiveStreamSink {
    fn on_file_chunk(&self, _: FileIndex, _: SdkHitChunk<'_>) -> Result<(), RunError> {
        Ok(())
    }

    fn on_file(&self, _: FileDelivery) -> Result<(), RunError> {
        Ok(())
    }
}

fn assert_sdk_cross_provider_rejected(
    compiled: &CompiledQuery,
    compiled_multi: &CompiledMultiFileQuery,
    target_provider: &SdkTestProvider,
    provider_name: &str,
) -> Result<(), RunError> {
    let cache_dir = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let entry = crate::factory::new(
        SdkSettings {
            provider_name: ProviderName(String::from(provider_name)),
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Directory(cache_dir.path().to_path_buf()),
            screening: ScreeningPolicy::Screened,
            modules: Vec::new(),
        },
        target_provider,
        LiveStreamLoader,
        LiveStreamSink,
    );
    assert_eq!(
        entry.run(RunRequest {
            program: compiled.clone(),
            files: vec![SourceFile {
                path: BatchPath(String::from("sample.demo")),
                source: BatchBytes(b"body".to_vec()),
            }],
            recording: ProfileRecording::Off,
        }),
        Err(RunError::ProviderContractMismatch)
    );
    assert_eq!(
        entry.run_stream(StreamRunRequest {
            stream_program: compiled.clone(),
            stream_files: vec![StreamFileEntry {
                stream_path: BatchPath(String::from("sample.demo")),
                estimated_bytes: SdkByteCount(4_u64),
            }],
            stream_recording: ProfileRecording::Off,
        }),
        Err(RunError::ProviderContractMismatch)
    );
    assert_eq!(
        entry.run_multi(MultiFileRunRequest {
            multi_program: compiled_multi.clone(),
            multi_files: vec![SourceFile {
                path: BatchPath(String::from("sample.demo")),
                source: BatchBytes(b"body".to_vec()),
            }],
            additional_files: Vec::new(),
            hosted_tables: Vec::new(),
            multi_recording: ProfileRecording::Off,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
        }),
        Err(RunError::ProviderContractMismatch)
    );
    let cache_entries = match fs::read_dir(cache_dir.path()) {
        Ok(iter) => iter.count(),
        Err(err) => panic!("read_dir failed: {err}"),
    };
    assert_eq!(
        cache_entries, 0_usize,
        "cross-provider execution must fail closed without creating warm-cache entries"
    );
    Err(RunError::ProviderContractMismatch)
}

fn run_live_cross_provider_mismatch_check() -> Result<ObservedCount, RunError> {
    let provider_a = SdkTestProvider {
        identity: "sdk-a:v1",
        extra_kind: Flag::Lowered,
        scoped_directives: DirectiveSupport::Unsupported,
    };
    let entry_a = crate::factory::new(
        SdkSettings {
            provider_name: ProviderName(String::from("demo")),
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Off,
            screening: ScreeningPolicy::Screened,
            modules: Vec::new(),
        },
        &provider_a,
        LiveStreamLoader,
        LiveStreamSink,
    );
    let compiled = entry_a.compile(QueryPackSpec {
        pack_rules: vec![RuleSource {
            rule_name: SdkRuleName(String::from("r0")),
            rule_source: SdkRuleSource(String::from("match x: item; emit x;")),
        }],
        pack_settings: Vec::new(),
    })?;
    let compiled_multi = entry_a.compile_multi(MultiFilePackSpec {
        multi_rules: vec![MultiFileRuleSpec {
            multi_rule_name: SdkRuleName(String::from("m0")),
            multi_rule_source: SdkRuleSource(String::from("match x: item; emit x;")),
            multi_rule_params: Vec::new(),
        }],
        hosted_specs: Vec::new(),
    })?;

    assert_eq!(
        assert_sdk_cross_provider_rejected(
            &compiled,
            &compiled_multi,
            &SdkTestProvider {
                identity: "sdk-b:v1",
                extra_kind: Flag::Lowered,
                scoped_directives: DirectiveSupport::Unsupported,
            },
            "demo",
        ),
        Err(RunError::ProviderContractMismatch)
    );
    assert_eq!(
        assert_sdk_cross_provider_rejected(
            &compiled,
            &compiled_multi,
            &SdkTestProvider {
                identity: "sdk-a:v1",
                extra_kind: Flag::Raised,
                scoped_directives: DirectiveSupport::Unsupported,
            },
            "demo",
        ),
        Err(RunError::ProviderContractMismatch)
    );
    assert_eq!(
        assert_sdk_cross_provider_rejected(
            &compiled,
            &compiled_multi,
            &SdkTestProvider {
                identity: "sdk-a:v1",
                extra_kind: Flag::Lowered,
                scoped_directives: DirectiveSupport::ScopedAttributes,
            },
            "demo",
        ),
        Err(RunError::ProviderContractMismatch)
    );
    assert_sdk_cross_provider_rejected(&compiled, &compiled_multi, &provider_a, "other-demo")?;
    Ok(ObservedCount(0_usize))
}

fn run_live_hosted_validation_check(check_ghost_span: Flag) -> Result<ObservedCount, RunError> {
    let provider = SdkTestProvider {
        identity: "sdk-hosted:v1",
        extra_kind: Flag::Lowered,
        scoped_directives: DirectiveSupport::Unsupported,
    };
    let entry = crate::factory::new(
        SdkSettings {
            provider_name: ProviderName(String::from("demo")),
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Off,
            screening: ScreeningPolicy::Screened,
            modules: Vec::new(),
        },
        &provider,
        LiveStreamLoader,
        LiveStreamSink,
    );
    let compiled_multi = entry.compile_multi(MultiFilePackSpec {
        multi_rules: vec![MultiFileRuleSpec {
            multi_rule_name: SdkRuleName(String::from("m0")),
            multi_rule_source: SdkRuleSource(String::from("match x: item; emit x;")),
            multi_rule_params: Vec::new(),
        }],
        hosted_specs: vec![HostedRelationSpec {
            rel_name: SdkRelationName(String::from("host.meta")),
            rel_columns: vec![
                HostedColumnSpec {
                    col_name: SdkColumnName(String::from("path")),
                    cell_type: HostedCellType::File,
                    nullability: HostedColumnNullability::NonNull,
                },
                HostedColumnSpec {
                    col_name: SdkColumnName(String::from("owner")),
                    cell_type: HostedCellType::Text,
                    nullability: HostedColumnNullability::NonNull,
                },
                HostedColumnSpec {
                    col_name: SdkColumnName(String::from("loc")),
                    cell_type: HostedCellType::Span,
                    nullability: HostedColumnNullability::Nullable,
                },
            ],
        }],
    })?;
    let row = if check_ghost_span == Flag::Raised {
        HostedRow {
            cells: vec![
                HostedCell::File(BatchPath(String::from("src/a.demo"))),
                HostedCell::Text(SdkCellText(String::from("alice"))),
                HostedCell::Span {
                    span_file: BatchPath(String::from("src/ghost.demo")),
                    span_start: ByteOffset(0_u32),
                    span_end: ByteOffset(2_u32),
                },
            ],
        }
    } else {
        HostedRow {
            cells: vec![
                HostedCell::File(BatchPath(String::from("src/a.demo"))),
                HostedCell::Number(SdkCellNumber(7_i64)),
                HostedCell::Absent,
            ],
        }
    };
    let report = entry.run_multi(MultiFileRunRequest {
        multi_program: compiled_multi,
        multi_files: vec![SourceFile {
            path: BatchPath(String::from("src/a.demo")),
            source: BatchBytes(b"fn a { 1 }".to_vec()),
        }],
        additional_files: Vec::new(),
        hosted_tables: vec![HostedTable {
            table_name: SdkRelationName(String::from("host.meta")),
            table_columns: vec![
                SdkColumnName(String::from("path")),
                SdkColumnName(String::from("owner")),
                SdkColumnName(String::from("loc")),
            ],
            table_rows: vec![row],
        }],
        multi_recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    })?;
    Ok(ObservedCount(report.multi_findings.len()))
}

fn run_live_built_query_parity() -> Result<ObservedCount, RunError> {
    let provider = SdkTestProvider {
        identity: "sdk-built:v1",
        extra_kind: Flag::Lowered,
        scoped_directives: DirectiveSupport::Unsupported,
    };
    let entry = crate::factory::new(
        SdkSettings {
            provider_name: ProviderName(String::from("demo")),
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Off,
            screening: ScreeningPolicy::Screened,
            modules: Vec::new(),
        },
        &provider,
        LiveStreamLoader,
        LiveStreamSink,
    );
    let ryoql = entry.compile(QueryPackSpec {
        pack_rules: vec![RuleSource {
            rule_name: SdkRuleName(String::from("r0")),
            rule_source: SdkRuleSource(String::from(
                r#"match x: item where x.file glob "src/**"; emit x;"#,
            )),
        }],
        pack_settings: Vec::new(),
    })?;
    let mut root = NodeAnchor::kind("item");
    root.node_bind = CaptureBinding::Named("x".into());
    let built = entry.compile_queries(BuiltQueryPackSpec {
        pack_rules: vec![BuiltQueryRule {
            rule_name: SdkRuleName(String::from("r0")),
            query: QuerySpec::of(RuleArm::Emit {
                clause: QueryClause {
                    files: FileFilter {
                        path_globs: vec!["src/**".into()],
                        ..FileFilter::any()
                    },
                    ..QueryClause::matching(root)
                },
                primary: "x".into(),
                extent: EmitExtent::Primary,
                suppression: SuppressionPolicy::None,
            }),
        }],
        pack_settings: Vec::new(),
    })?;
    assert_eq!(built.compiled_fingerprint, ryoql.compiled_fingerprint);
    let report = entry.run(RunRequest {
        program: built,
        files: vec![
            SourceFile {
                path: BatchPath(String::from("tests/skip.demo")),
                source: BatchBytes(b"body".to_vec()),
            },
            SourceFile {
                path: BatchPath(String::from("src/hit.demo")),
                source: BatchBytes(b"body".to_vec()),
            },
        ],
        recording: ProfileRecording::Off,
    })?;
    let total_hits: usize = report.files.iter().map(|file| file.hits.len()).sum();
    Ok(ObservedCount(total_hits))
}

fn run_live_built_multi_query() -> Result<ObservedCount, RunError> {
    let provider = SdkTestProvider {
        identity: "sdk-built-multi:v1",
        extra_kind: Flag::Lowered,
        scoped_directives: DirectiveSupport::Unsupported,
    };
    let entry = crate::factory::new(
        SdkSettings {
            provider_name: ProviderName(String::from("demo")),
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Off,
            screening: ScreeningPolicy::Screened,
            modules: Vec::new(),
        },
        &provider,
        LiveStreamLoader,
        LiveStreamSink,
    );
    let mut root = NodeAnchor::kind("item");
    root.node_bind = CaptureBinding::Named("x".into());
    let compiled = entry.compile_multi_queries(BuiltMultiQueryPackSpec {
        multi_rules: vec![BuiltMultiQueryRule {
            multi_rule_name: SdkRuleName(String::from("dup")),
            multi_query: MultiQuerySpec {
                match_query: MatchQueryStage::Absent,
                extracts: vec![ExtractClauseSpec {
                    clause: QueryClause::matching(root),
                    relation: "items".into(),
                    columns: vec![
                        ExtractColumnSpec::scalar("name", FactExpr::text_of("x")),
                        ExtractColumnSpec::span("loc", "x"),
                    ],
                    suppression: SuppressionPolicy::None,
                }],
                compares: vec![CompareClauseSpec::clause(
                    vec![
                        CompareBindingSpec::bind("a", "items"),
                        CompareBindingSpec::bind("b", "items"),
                    ],
                    ComparePredSpec::And(
                        Box::new(ComparePredSpec::eq(
                            CompareValueExpr::col("a", "name"),
                            CompareValueExpr::col("b", "name"),
                        )),
                        Box::new(ComparePredSpec::Compare {
                            left: CompareValueExpr::col("a", "loc"),
                            comparison: FactComparison::Unequal,
                            right: CompareValueExpr::col("b", "loc"),
                        }),
                    ),
                    "a",
                    "loc",
                )],
            },
        }],
        hosted_specs: Vec::new(),
    })?;
    let report = entry.run_multi(MultiFileRunRequest {
        multi_program: compiled,
        multi_files: vec![
            SourceFile {
                path: BatchPath(String::from("a.demo")),
                source: BatchBytes(b"same".to_vec()),
            },
            SourceFile {
                path: BatchPath(String::from("b.demo")),
                source: BatchBytes(b"same".to_vec()),
            },
        ],
        additional_files: Vec::new(),
        hosted_tables: Vec::new(),
        multi_recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::FailComparison,
    })?;
    Ok(ObservedCount(report.compare_hits.len()))
}
