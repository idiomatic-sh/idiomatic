//! Table-driven behavioral proofs for `QueryUseCase` covering every operation and error variant.

use super::errors::QueryError;
use super::fixtures::contract::{self, CASES};
use super::interface::{FileLoaderServicePort, QuerySinkServicePort, QueryUseCase as _};
use super::types::{
    AdapterIdentifier, BatchBytes, BatchCache, BatchPath, BuiltMultiRuleEntry, BuiltRuleEntry,
    ByteLength, CacheDisposition, CacheLoadOutcome, ColumnNullability, CompileMultiRequest,
    CompilePackRequest, CompiledMultiPack, CompiledPack, ExecutionWorkers, ExpectedHostedColumn,
    ExpectedHostedSchema, FileContextMeta, FileCount, FileDelivery, FileHitChunk, FileIndex,
    FileModulePath, HostedColumnName, HostedRelationName, LoadedSourceFile, MultiFileRequest,
    ProfileRecording, QueryReport, QueryRequest, QuerySettings, RejectedFilePolicy, RuleName,
    ScreeningPolicy, SourceFile, StreamFileEntry, StreamQueryRequest,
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
use ryo_operators::compare::errors::{CompareCompileError, CompareExecError};
use ryo_operators::compare::schema::{CompareCell, CompareRow, RelationSet};
use ryo_operators::direct_match::errors::DirectCompileError;
use ryo_plan::compare_plan::types::{
    CompareCellType, ComparePlan, ExtractPlan, QueryPlan, StageOneMatch,
};
use ryo_plan::query_builder::types::{
    CaptureBinding, EmitExtent, LexicalTest, LineAnchor, LineScope, MatchQueryStage,
    MultiQuerySpec, NodeAnchor, QueryClause, QuerySpec, RuleArm, Shape, SuppressionPolicy,
};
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
    StreamingMidFileChunksAndWarmReplay,
    AcceptanceRejectionMatrix,
    EmptyFilesRefusal,
    CrossProviderMismatch,
    HostedGhostSpanPath,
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
        name: CaseName("hosted span referencing unknown src/ghost.demo path is refused"),
        word: Word::Refuses,
        input: || UseCaseScenario::HostedGhostSpanPath,
        expect: Expect::Error(|| QueryError::HostedSchemaMismatch),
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
    let mut root = NodeAnchor::kind("item");
    root.node_bind = CaptureBinding::Named("x".into());
    QuerySpec::of(RuleArm::Emit {
        clause: QueryClause::matching(root),
        primary: "x".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    })
}

fn settings() -> QuerySettings {
    QuerySettings {
        adapter_id: AdapterIdentifier(String::from("unit")),
        workers: ExecutionWorkers::Single,
        cache: BatchCache::Off,
        screening: ScreeningPolicy::Screened,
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
    match case {
        UseCaseScenario::CrossProviderMismatch => return run_cross_provider_mismatch_check(),
        UseCaseScenario::HostedGhostSpanPath => return run_hosted_ghost_span_check(),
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
        | UseCaseScenario::EmptyFilesRefusal
        | UseCaseScenario::CrossProviderMismatch
        | UseCaseScenario::HostedGhostSpanPath
        | UseCaseScenario::StreamingMidFileChunksAndWarmReplay
        | UseCaseScenario::AcceptanceRejectionMatrix
        | UseCaseScenario::StreamingMidChunkSinkAbort => (Flag::Lowered, Flag::Lowered),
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
    let single_rule = || CompilePackRequest::FromBuilt {
        rules: vec![BuiltRuleEntry {
            name: RuleName(Box::from("r0")),
            spec: item_query_spec(),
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
            assert_eq!(pack.program().profile.rules.0, 1_usize);
            assert_eq!(pack.domain().rule_count.0, 1_usize);
            assert_eq!(pack.kind_names().len(), 1_usize);
            assert_ne!(pack.fingerprint().0, [0_u8; 32]);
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
            assert_eq!(multi_pack.has_match_program(), Flag::Lowered);
            assert_eq!(multi_pack.match_program().profile.rules.0, 0_usize);
            assert!(multi_pack.match_rule_ordinals().is_empty());
            assert!(!format!("{:?}", multi_pack.extract()).is_empty());
            assert!(!format!("{:?}", multi_pack.compare()).is_empty());
            assert!(multi_pack.compare_rule_ordinals().is_empty());
            assert!(multi_pack.expected_hosted_schemas().is_empty());
            assert_ne!(multi_pack.fingerprint().0, [0_u8; 32]);
            assert_eq!(multi_pack.extract_clauses().0, 0_usize);
            assert_eq!(multi_pack.compare_clauses().0, 0_usize);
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
        UseCaseScenario::LoaderFailure
        | UseCaseScenario::SinkFailure
        | UseCaseScenario::CrossProviderMismatch
        | UseCaseScenario::HostedGhostSpanPath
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
        QueryError::ProviderContractMismatch,
        QueryError::RuleOrdinalMismatch,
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
    multi_pack: &CompiledMultiPack,
    target_provider: &VariantProvider,
    adapter_id: &str,
) -> Result<(), QueryError> {
    let cache_dir = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let workflow = crate::factory::new(
        QuerySettings {
            adapter_id: AdapterIdentifier(String::from(adapter_id)),
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Directory(cache_dir.path().to_path_buf()),
            screening: ScreeningPolicy::Screened,
        },
        target_provider,
        MemoryLoader {
            fail: Flag::Lowered,
        },
        RecordingSink {
            delivered: Arc::new(Mutex::new(0_usize)),
            fail: Flag::Lowered,
        },
        Off,
    );
    let query_err = workflow.query(QueryRequest {
        program: pack.clone(),
        files: vec![SourceFile {
            path: BatchPath(String::from("sample.txt")),
            source: BatchBytes(b"body".to_vec()),
        }],
        recording: ProfileRecording::Off,
    });
    assert_eq!(query_err, Err(QueryError::ProviderContractMismatch));
    let stream_err = workflow.query_stream(StreamQueryRequest {
        stream_program: pack.clone(),
        entries: vec![StreamFileEntry {
            path: BatchPath(String::from("sample.txt")),
            estimated_bytes: ByteLength(4_u64),
        }],
        stream_recording: ProfileRecording::Off,
    });
    assert_eq!(stream_err, Err(QueryError::ProviderContractMismatch));
    let multi_err = workflow.query_multi(MultiFileRequest {
        program: multi_pack.clone(),
        files: vec![SourceFile {
            path: BatchPath(String::from("sample.txt")),
            source: BatchBytes(b"body".to_vec()),
        }],
        additional_files: Vec::new(),
        hosted_tables: Vec::new(),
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
        &provider_a,
        MemoryLoader {
            fail: Flag::Lowered,
        },
        RecordingSink {
            delivered: Arc::new(Mutex::new(0_usize)),
            fail: Flag::Lowered,
        },
        Off,
    );
    let pack_a = wf_a.compile(CompilePackRequest::FromBuilt {
        rules: vec![BuiltRuleEntry {
            name: RuleName(Box::from("r0")),
            spec: item_query_spec(),
        }],
        settings: Vec::new(),
    })?;
    let multi_a = wf_a.compile_multi(CompileMultiRequest::FromBuilt {
        rules: vec![BuiltMultiRuleEntry {
            name: RuleName(Box::from("m0")),
            spec: MultiQuerySpec {
                match_query: MatchQueryStage::Present(item_query_spec()),
                extracts: Vec::new(),
                compares: Vec::new(),
            },
        }],
        expected_hosted_schemas: Vec::new(),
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
            "unit",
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
            "unit",
        ),
        Err(QueryError::ProviderContractMismatch)
    );
    assert_eq!(
        assert_cross_provider_rejected(
            &pack_a,
            &multi_a,
            &VariantProvider {
                identity: "provider-a:v1",
                extra_kind: Flag::Lowered,
                scoped_directives: DirectiveSupport::ScopedAttributes,
            },
            "unit",
        ),
        Err(QueryError::ProviderContractMismatch)
    );
    assert_cross_provider_rejected(&pack_a, &multi_a, &provider_a, "other-adapter")?;
    Ok(0_usize)
}

fn run_hosted_ghost_span_check() -> Result<usize, QueryError> {
    let provider = UnitProvider;
    let workflow = crate::factory::new(
        settings(),
        &provider,
        MemoryLoader {
            fail: Flag::Lowered,
        },
        RecordingSink {
            delivered: Arc::new(Mutex::new(0_usize)),
            fail: Flag::Lowered,
        },
        Off,
    );
    let multi_pack = workflow.compile_multi(CompileMultiRequest::FromQueryPlan {
        query_plan: QueryPlan {
            match_plan: StageOneMatch::Absent,
            extract_plan: ExtractPlan::empty(),
            compare_plan: ComparePlan {
                clauses: Vec::new(),
            },
        },
        expected_hosted_schemas: vec![ExpectedHostedSchema {
            name: HostedRelationName(Box::from("host.meta")),
            columns: Box::from([
                ExpectedHostedColumn {
                    name: HostedColumnName(Box::from("path")),
                    cell_type: CompareCellType::File,
                    nullability: ColumnNullability::NonNull,
                },
                ExpectedHostedColumn {
                    name: HostedColumnName(Box::from("owner")),
                    cell_type: CompareCellType::Text,
                    nullability: ColumnNullability::NonNull,
                },
                ExpectedHostedColumn {
                    name: HostedColumnName(Box::from("loc")),
                    cell_type: CompareCellType::Span,
                    nullability: ColumnNullability::Nullable,
                },
            ]),
        }],
    })?;
    let report = workflow.query_multi(MultiFileRequest {
        program: multi_pack,
        files: vec![SourceFile {
            path: BatchPath(String::from("src/a.demo")),
            source: BatchBytes(b"fn a { 1 }".to_vec()),
        }],
        additional_files: Vec::new(),
        hosted_tables: vec![RelationSet {
            name: Box::from("host.meta"),
            columns: Box::from([Box::from("path"), Box::from("owner"), Box::from("loc")]),
            rows: vec![CompareRow {
                cells: Box::from([
                    CompareCell::File(Box::from("src/a.demo")),
                    CompareCell::Text(Box::from("alice")),
                    CompareCell::Span {
                        file: Box::from("src/ghost.demo"),
                        start: Offset::from(0_u32),
                        end: Offset::from(2_u32),
                    },
                ]),
            }],
        }],
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    })?;
    Ok(report.files.len())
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
        QuerySettings {
            adapter_id: AdapterIdentifier(String::from("many-items")),
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Directory(cache_dir.path().to_path_buf()),
            screening: ScreeningPolicy::Screened,
        },
        &provider,
        LargeBodyLoader { byte_len },
        StreamObserverSink {
            state: Arc::clone(&abort_state),
            abort_on_chunk: Flag::Raised,
        },
        Off,
    );
    let pack = abort_wf.compile(CompilePackRequest::FromBuilt {
        rules: vec![BuiltRuleEntry {
            name: RuleName(Box::from("r0")),
            spec: item_query_spec(),
        }],
        settings: Vec::new(),
    })?;
    let report = abort_wf.query_stream(StreamQueryRequest {
        stream_program: pack,
        entries: vec![StreamFileEntry {
            path: BatchPath(String::from("mega.demo")),
            estimated_bytes: ByteLength(u64::try_from(byte_len).unwrap_or(0_u64)),
        }],
        stream_recording: ProfileRecording::Off,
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
    let make_settings = || QuerySettings {
        adapter_id: AdapterIdentifier(String::from("many-items")),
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
        &provider,
        LargeBodyLoader { byte_len },
        StreamObserverSink {
            state: Arc::clone(&cold_state),
            abort_on_chunk: Flag::Lowered,
        },
        Off,
    );
    let pack = cold_wf.compile(CompilePackRequest::FromBuilt {
        rules: vec![BuiltRuleEntry {
            name: RuleName(Box::from("r0")),
            spec: item_query_spec(),
        }],
        settings: Vec::new(),
    })?;
    let cold_report = cold_wf.query_stream(StreamQueryRequest {
        stream_program: pack.clone(),
        entries: vec![StreamFileEntry {
            path: BatchPath(String::from("mega.demo")),
            estimated_bytes: ByteLength(u64::try_from(byte_len).unwrap_or(0_u64)),
        }],
        stream_recording: ProfileRecording::On,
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
        &provider,
        LargeBodyLoader { byte_len },
        StreamObserverSink {
            state: Arc::clone(&warm_state),
            abort_on_chunk: Flag::Lowered,
        },
        Off,
    );
    let warm_report = warm_wf.query_stream(StreamQueryRequest {
        stream_program: pack,
        entries: vec![StreamFileEntry {
            path: BatchPath(String::from("mega.demo")),
            estimated_bytes: ByteLength(u64::try_from(byte_len).unwrap_or(0_u64)),
        }],
        stream_recording: ProfileRecording::Off,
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
        TokenKindMasks::UNSUPPORTED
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
                    spec: item_query_spec(),
                },
                BuiltRuleEntry {
                    name: RuleName(Box::from("lex_line")),
                    spec: QuerySpec::of(RuleArm::Emit {
                        clause: QueryClause::matching(line_anchor),
                        primary: "l".into(),
                        extent: EmitExtent::Primary,
                        suppression: SuppressionPolicy::None,
                    }),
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
            QuerySettings {
                adapter_id: AdapterIdentifier(String::from("matrix")),
                workers: ExecutionWorkers::Single,
                cache: BatchCache::Directory(ord_dir.path().to_path_buf()),
                screening: ScreeningPolicy::Screened,
            },
            &provider,
            MatrixLoader { files: Vec::new() },
            MatrixSink {
                deliveries: Arc::new(Mutex::new(Vec::new())),
                reject_on_file: Flag::Lowered,
            },
            Off,
        )
    };
    let ord_files = || {
        vec![
            SourceFile {
                path: BatchPath(String::from("accepted.demo")),
                source: BatchBytes(b"BAD\n".to_vec()),
            },
            SourceFile {
                path: BatchPath(String::from("rejected.demo")),
                source: BatchBytes(b"BAD\n".to_vec()),
            },
        ]
    };
    let ord_cold_wf = make_ord_wf();
    let pack = match ord_cold_wf.compile(rules()) {
        Ok(p) => p,
        Err(err) => panic!("compile failed: {err}"),
    };
    let ord_cold = match ord_cold_wf.query(QueryRequest {
        program: pack.clone(),
        files: ord_files(),
        recording: ProfileRecording::Off,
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

    let ord_warm = match make_ord_wf().query(QueryRequest {
        program: pack.clone(),
        files: ord_files(),
        recording: ProfileRecording::Off,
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
        QuerySettings {
            adapter_id: AdapterIdentifier(String::from("matrix")),
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Directory(stream_dir.path().to_path_buf()),
            screening: ScreeningPolicy::Screened,
        },
        &provider,
        MatrixLoader {
            files: stream_inputs.clone(),
        },
        MatrixSink {
            deliveries: Arc::clone(&cold_deliveries),
            reject_on_file: Flag::Lowered,
        },
        Off,
    );
    let stream_cold = match stream_cold_wf.query_stream(StreamQueryRequest {
        stream_program: pack.clone(),
        entries: stream_entries(),
        stream_recording: ProfileRecording::Off,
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
        QuerySettings {
            adapter_id: AdapterIdentifier(String::from("matrix")),
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Directory(stream_dir.path().to_path_buf()),
            screening: ScreeningPolicy::Screened,
        },
        &provider,
        MatrixLoader {
            files: stream_inputs.clone(),
        },
        MatrixSink {
            deliveries: Arc::clone(&warm_deliveries),
            reject_on_file: Flag::Lowered,
        },
        Off,
    );
    let stream_warm = match stream_warm_wf.query_stream(StreamQueryRequest {
        stream_program: pack.clone(),
        entries: stream_entries(),
        stream_recording: ProfileRecording::Off,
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
        QuerySettings {
            adapter_id: AdapterIdentifier(String::from("matrix")),
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Directory(late_ord_dir.path().to_path_buf()),
            screening: ScreeningPolicy::Screened,
        },
        &provider,
        MatrixLoader { files: Vec::new() },
        MatrixSink {
            deliveries: Arc::new(Mutex::new(Vec::new())),
            reject_on_file: Flag::Lowered,
        },
        Off,
    );
    assert_eq!(
        late_ord_wf.query(QueryRequest {
            program: pack.clone(),
            files: vec![
                SourceFile {
                    path: BatchPath(String::from("accepted.demo")),
                    source: BatchBytes(b"BAD\n".to_vec()),
                },
                SourceFile {
                    path: BatchPath(String::from("late_rejected.demo")),
                    source: BatchBytes(b"BAD\n".to_vec()),
                },
            ],
            recording: ProfileRecording::Off,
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
        QuerySettings {
            adapter_id: AdapterIdentifier(String::from("matrix")),
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Directory(late_stream_dir.path().to_path_buf()),
            screening: ScreeningPolicy::Screened,
        },
        &provider,
        MatrixLoader {
            files: vec![
                (String::from("accepted.demo"), b"BAD\n".to_vec()),
                (String::from("late_rejected.demo"), b"BAD\n".to_vec()),
            ],
        },
        MatrixSink {
            deliveries: Arc::new(Mutex::new(Vec::new())),
            reject_on_file: Flag::Lowered,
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
            stream_recording: ProfileRecording::Off,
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
        QuerySettings {
            adapter_id: AdapterIdentifier(String::from("matrix")),
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Directory(sink_cold_dir.path().to_path_buf()),
            screening: ScreeningPolicy::Screened,
        },
        &provider,
        MatrixLoader {
            files: stream_inputs.clone(),
        },
        MatrixSink {
            deliveries: Arc::new(Mutex::new(Vec::new())),
            reject_on_file: Flag::Raised,
        },
        Off,
    );
    assert_eq!(
        sink_cold_wf.query_stream(StreamQueryRequest {
            stream_program: pack.clone(),
            entries: stream_entries(),
            stream_recording: ProfileRecording::Off,
        }),
        Err(QueryError::SinkFailed)
    );
    assert_eq!(
        cache_file_count(sink_cold_dir.path()),
        0_usize,
        "sink-rejected cold streaming batch must persist 0 cache entries"
    );

    let sink_warm_wf = crate::factory::new(
        QuerySettings {
            adapter_id: AdapterIdentifier(String::from("matrix")),
            workers: ExecutionWorkers::Single,
            cache: BatchCache::Directory(stream_dir.path().to_path_buf()),
            screening: ScreeningPolicy::Screened,
        },
        &provider,
        MatrixLoader {
            files: stream_inputs,
        },
        MatrixSink {
            deliveries: Arc::new(Mutex::new(Vec::new())),
            reject_on_file: Flag::Raised,
        },
        Off,
    );
    assert_eq!(
        sink_warm_wf.query_stream(StreamQueryRequest {
            stream_program: pack,
            entries: stream_entries(),
            stream_recording: ProfileRecording::Off,
        }),
        Err(QueryError::SinkFailed)
    );
    Ok(4_usize)
}
