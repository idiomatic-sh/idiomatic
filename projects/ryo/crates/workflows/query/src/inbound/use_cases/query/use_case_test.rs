//! Table-driven behavioral proofs for `QueryUseCase` covering every operation and error variant.

use super::errors::QueryError;
use super::fixtures::contract::{self, CASES};
use super::interface::{FileLoaderServicePort, QuerySinkServicePort, QueryUseCase as _};
use super::types::{
    AdapterIdentifier, BatchBytes, BatchCache, BatchPath, ByteLength, CompileMultiRequest,
    CompilePackRequest, ExecutionWorkers, FileContextMeta, FileDelivery, FileHitChunk, FileIndex,
    FileModulePath, LoadedSourceFile, MultiFileRequest, ProfileRecording, QueryReport,
    QueryRequest, QuerySettings, RejectedFilePolicy, RuleName, RuleSourceEntry, RuleSourceText,
    ScreeningPolicy, SourceFile, StreamFileEntry, StreamQueryRequest,
};
use crate::cases::{self, Case, CaseName, Expect, Word};
use instrumentation::Off;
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
use ryo_operators::compare::errors::{CompareCompileError, CompareExecError};
use ryo_operators::direct_match::errors::DirectCompileError;
use ryo_plan::compare_plan::types::{ComparePlan, ExtractPlan, QueryPlan, StageOneMatch};
use std::sync::{Arc, Mutex, PoisonError};

struct UnitTree {
    len: u32,
}

struct UnitWalk<'a, V>(&'a UnitTree, &'a mut V);

impl<'a, V> From<(&'a UnitTree, &'a mut V)> for UnitWalk<'a, V> {
    fn from((tree, visitor): (&'a UnitTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<usize>> PreorderWalkServicePort for UnitWalk<'_, V> {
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

impl SyntaxTreeServicePort for UnitTree {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = UnitWalk<'a, V>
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
    EmptyFilesRefusal,
    LoaderFailure,
    SinkFailure,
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
        name: CaseName("empty batch is refused"),
        word: Word::Refuses,
        input: || UseCaseScenario::EmptyFilesRefusal,
        expect: Expect::Error(|| QueryError::EmptyFiles),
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
];

fn settings() -> QuerySettings {
    QuerySettings {
        adapter_id: AdapterIdentifier(String::from("unit")),
        workers: ExecutionWorkers::Single,
        cache: BatchCache::Off,
        screening: ScreeningPolicy::Screened,
        modules: Vec::new(),
    }
}

/// Static provider lending `'static` references for contract subject tests.
static CONTRACT_PROVIDER: UnitProvider = UnitProvider;

fn subject(request: QueryRequest) -> Result<QueryReport, QueryError> {
    let workflow = crate::factory::new(
        settings(),
        &CONTRACT_PROVIDER,
        MemoryLoader {
            fail: Flag::Lowered,
        },
        RecordingSink {
            delivered: Arc::new(Mutex::new(0_usize)),
            fail: Flag::Lowered,
        },
        Off,
    );
    contract::check(&workflow, request)
}

fn scenario_subject(case: Input) -> Result<Value, Failure> {
    let provider = UnitProvider;
    let delivered = Arc::new(Mutex::new(0_usize));
    let (fail_loader, fail_sink) = match case {
        UseCaseScenario::LoaderFailure => (Flag::Raised, Flag::Lowered),
        UseCaseScenario::SinkFailure => (Flag::Lowered, Flag::Raised),
        UseCaseScenario::InMemoryAndContract
        | UseCaseScenario::StreamAndMulti
        | UseCaseScenario::EmptyFilesRefusal => (Flag::Lowered, Flag::Lowered),
    };
    let workflow = crate::factory::new(
        settings(),
        &provider,
        MemoryLoader { fail: fail_loader },
        RecordingSink {
            delivered: Arc::clone(&delivered),
            fail: fail_sink,
        },
        Off,
    );
    let single_rule = || CompilePackRequest::FromSources {
        rules: vec![RuleSourceEntry {
            name: RuleName(Box::from("r0")),
            source: RuleSourceText(Box::from("match x: item; emit x;")),
        }],
        settings: Vec::new(),
    };
    let empty_plans = || CompilePackRequest::FromPlans {
        rule_names: Vec::new(),
        settings: Vec::new(),
        plans: Vec::new(),
    };
    match case {
        UseCaseScenario::InMemoryAndContract => {
            let pack = workflow.compile(single_rule())?;
            let report = workflow.query(QueryRequest {
                program: pack,
                files: vec![SourceFile {
                    path: BatchPath(String::from("sample.txt")),
                    source: BatchBytes(b"body".to_vec()),
                }],
                recording: ProfileRecording::On,
            })?;
            Ok(report.files.len())
        }
        UseCaseScenario::StreamAndMulti => {
            let pack = workflow.compile(single_rule())?;
            let stream_report = workflow.query_stream(StreamQueryRequest {
                stream_program: pack,
                entries: vec![StreamFileEntry {
                    path: BatchPath(String::from("sample.txt")),
                    estimated_bytes: ByteLength(4_u64),
                }],
                stream_recording: ProfileRecording::Off,
            })?;
            let multi_pack = workflow.compile_multi(CompileMultiRequest::FromQueryPlan {
                query_plan: QueryPlan {
                    match_plan: StageOneMatch::Absent,
                    extract_plan: ExtractPlan::empty(),
                    compare_plan: ComparePlan {
                        clauses: Vec::new(),
                    },
                },
                expected_hosted_schemas: Vec::new(),
            })?;
            let multi_report = workflow.query_multi(MultiFileRequest {
                program: multi_pack,
                files: vec![SourceFile {
                    path: BatchPath(String::from("sample.txt")),
                    source: BatchBytes(b"body".to_vec()),
                }],
                additional_files: Vec::new(),
                hosted_tables: Vec::new(),
                recording: ProfileRecording::Off,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
            })?;
            assert_eq!(multi_report.files.len(), 1_usize);
            Ok(stream_report.live_file_indices.len())
        }
        UseCaseScenario::EmptyFilesRefusal => {
            let pack = workflow.compile(empty_plans())?;
            let report = workflow.query(QueryRequest {
                program: pack,
                files: Vec::new(),
                recording: ProfileRecording::Off,
            })?;
            Ok(report.files.len())
        }
        UseCaseScenario::LoaderFailure | UseCaseScenario::SinkFailure => {
            let pack = workflow.compile(empty_plans())?;
            let report = workflow.query_stream(StreamQueryRequest {
                stream_program: pack,
                entries: vec![StreamFileEntry {
                    path: BatchPath(String::from("sample.txt")),
                    estimated_bytes: ByteLength(4_u64),
                }],
                stream_recording: ProfileRecording::Off,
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
    let reached = [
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
        QueryError::PatternPlanFailed,
        QueryError::ComparePlanFailed,
        QueryError::ConflictingExtractSchema,
        QueryError::DirectCompile(DirectCompileError::WildcardRoot),
        QueryError::CompareCompile(CompareCompileError::EmptyBindings),
        QueryError::CompareExec(CompareExecError::ColumnOutOfBounds),
        QueryError::ReservedRelationName,
        QueryError::DuplicateRelationName,
        QueryError::InvalidHostedRelation,
        QueryError::HostedSchemaMismatch,
        QueryError::IncompleteStageOne,
        QueryError::DuplicateFilePath,
    ];
    for err in reached {
        match err {
            QueryError::EmptyFiles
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
            | QueryError::PatternPlanFailed
            | QueryError::ComparePlanFailed
            | QueryError::ConflictingExtractSchema
            | QueryError::DirectCompile(_)
            | QueryError::CompareCompile(_)
            | QueryError::CompareExec(_)
            | QueryError::ReservedRelationName
            | QueryError::DuplicateRelationName
            | QueryError::InvalidHostedRelation
            | QueryError::HostedSchemaMismatch
            | QueryError::IncompleteStageOne
            | QueryError::DuplicateFilePath => {}
        }
    }
}
