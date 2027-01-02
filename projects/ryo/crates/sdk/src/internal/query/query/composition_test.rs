//! Composition wiring tests proving `query` forwards caller-selected workflows.

use crate::cases::{Case, CaseName, Expect, Word};
use crate::public::query::client::{Client as _, Program};
use crate::public::query::errors::Error;
use crate::public::query::types::{
    ByteOffset, ByteSpan, CacheOutcome, FileBytes, FileCount, FilePath, Files, QueryResult, Report,
    Rule, RuleCount, RuleId, SourceFile, Span, Stats,
};
#[cfg(feature = "instrumentation")]
use crate::public::query::types::{DispatchCount, NodeCount};
use instrumentation::Off;
use ryo_engine::inbound::use_cases::query::errors::QueryError as CoreQueryError;
use ryo_engine::inbound::use_cases::query::interface::{
    LanguageSetServicePort, LanguageWorkersServicePort, QueryUseCase, StreamTransportServicePort,
    StreamingEnabledServicePort,
};
use ryo_engine::inbound::use_cases::query::types::{
    BatchExecutionStats, BatchFiles, BatchPath as CoreBatchPath, BatchReport, BatchRequest,
    BatchTransportService, CacheLoadOutcome as CoreCacheLoadOutcome,
    ComparisonCompleteness as CoreComparisonCompleteness, CompilePackRequest, CompiledPack,
    FileCount as CoreFileCount, FileFindings, FileIndex as CoreFileIndex, LanguageEvalInput,
    LanguageEvalOutput, LanguageSpecs, RecordedProfile as CoreRecordedProfile, StreamQueryReport,
    StreamQueryRequest, StreamStep,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::{Count, KindBits, Offset};
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};
use ryo_plan::query_builder::schema::MultiQuerySpec;
use ryo_plan::select::errors::ArenaLowerError;
use ryo_plan::select::interface::SelectServicePort;
use ryo_plan::select::types::{Query, Selector};
use std::marker::PhantomData;

struct StubWorkers;
impl LanguageWorkersServicePort for StubWorkers {
    fn eval_language(&mut self, _: LanguageEvalInput<'_>) -> Result<LanguageEvalOutput, WalkError> {
        Err(WalkError::Library)
    }
}

struct StubLanguagesService;
impl LanguageSetServicePort for StubLanguagesService {
    fn collect_specs(&self) -> LanguageSpecs {
        LanguageSpecs(Vec::new())
    }
    fn open_primary(&self) -> Result<impl DirectMatchServicePort + use<>, WalkError> {
        let provider = super::entry_test::stub_provider();
        let eval = || {
            ryo_operators::direct_match::concepts::evaluator::factory::new(
                ryo_operators::direct_match::concepts::flow_reachability::factory::new(Off),
                Off,
            )
        };
        let pass = ryo_operators::walk_runner::concepts::walk_pass::factory::new(
            ryo_operators::direct_match::concepts::screener::factory::new(eval(), Off),
            ryo_operators::direct_match::concepts::token_roots::factory::new(Off),
            Off,
        );
        let runner = ryo_operators::walk_runner::factory::new(
            pass,
            ryo_operators::direct_match::concepts::matcher::factory::new(Off),
            ryo_operators::direct_match::concepts::decision_dag::factory::new(Off),
            eval(),
        ryo_operators::lexical_scope::factory::new(Off),

        ryo_operators::flat_tree_validator::factory::new(Off),
            Off,);
        Ok(ryo_operators::factory::new(provider, runner, Off))
    }
    fn open_workers(&self) -> impl LanguageWorkersServicePort + use<> {
        StubWorkers
    }
}

#[derive(Clone, Copy)]
struct SyntheticSpanEnd(u32);

struct StubQueryWorkflow<T = BatchTransportService> {
    span_end: SyntheticSpanEnd,
    _transport: PhantomData<fn(T)>,
}

impl<T: StreamTransportServicePort> QueryUseCase for StubQueryWorkflow<T> {
    type Languages = StubLanguagesService;
    type Transport = T;

    fn compile(&self, request: CompilePackRequest) -> Result<CompiledPack, CoreQueryError> {
        match request {
            CompilePackRequest::FromBuilt { rules, .. } if rules.is_empty() => {
                Err(CoreQueryError::EmptyRulePack)
            }
            CompilePackRequest::FromBuilt { .. } | CompilePackRequest::FromPlans { .. } => {
                Ok(super::entry_test::compile_empty_pack())
            }
        }
    }

    fn query(&self, request: BatchRequest) -> Result<BatchReport, CoreQueryError> {
        let is_empty = match &request.files {
            BatchFiles::Memory(files) => files.is_empty(),
            BatchFiles::Disk {
                files, overrides, ..
            } => files.is_empty() && overrides.is_empty(),
        };
        if is_empty && request.additional_files.is_empty() {
            return Err(CoreQueryError::EmptyFiles);
        }
        Ok(BatchReport {
            files: vec![FileFindings {
                file_index: CoreFileIndex(0_usize),
                path: CoreBatchPath(String::from("sample.txt")),
                hits: vec![DirectHit {
                    rule: RuleOrdinal(0_usize),
                    id: NodeIdentity {
                        start: Offset::from(0_u32),
                        end: Offset::from(self.span_end.0),
                        kind: KindBits::from(0_u16),
                    },
                    start: Offset::from(0_u32),
                    end: Offset::from(self.span_end.0),
                }],
            }],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            live_file_indices: vec![CoreFileIndex(0_usize)],
            replayed_file_indices: Vec::new(),
            unreadable_file_indices: Vec::new(),
            compare_hits: Vec::new(),
            completeness: CoreComparisonCompleteness::Complete,
            stats: BatchExecutionStats {
                files_executed: CoreFileCount(1_usize),
                files_from_cache: CoreFileCount(0_usize),
                files_rejected: CoreFileCount(0_usize),
                files_rejected_live: CoreFileCount(0_usize),
            },
            cache_load: CoreCacheLoadOutcome::Disabled,
            profile: CoreRecordedProfile::Off,
        })
    }

    fn query_stream(&self, request: StreamQueryRequest) -> Result<StreamQueryReport, CoreQueryError>
    where
        Self::Transport: StreamingEnabledServicePort,
    {
        if request.entries.is_empty() && request.additional_files.is_empty() {
            return Err(CoreQueryError::EmptyFiles);
        }
        Ok(StreamQueryReport {
            live_file_indices: vec![CoreFileIndex(0_usize)],
            replayed_file_indices: Vec::new(),
            unreadable_file_indices: Vec::new(),
            compare_hits: Vec::new(),
            completeness: CoreComparisonCompleteness::Complete,
            stats: BatchExecutionStats {
                files_executed: CoreFileCount(1_usize),
                files_from_cache: CoreFileCount(0_usize),
                files_rejected: CoreFileCount(0_usize),
                files_rejected_live: CoreFileCount(0_usize),
            },
            cache_load: CoreCacheLoadOutcome::Disabled,
            profile: CoreRecordedProfile::Off,
        })
    }

    fn open_stream(
        &self,
        _request: BatchRequest,
    ) -> Result<impl Iterator<Item = Result<StreamStep, CoreQueryError>> + '_, CoreQueryError> {
        Ok(std::iter::empty())
    }
}

struct StubSelectService;
impl SelectServicePort for StubSelectService {
    fn lower(&self, query: impl Into<Query>) -> Result<MultiQuerySpec, ArenaLowerError> {
        let lowerer = ryo_plan::select::factory::new(
            ryo_plan::select::concepts::lower::factory::new(Off),
            Off,
        );
        lowerer.lower(query)
    }

    fn lower_rule(
        &self,
        query: impl Into<Query>,
        rule_ordinal: Count,
    ) -> Result<MultiQuerySpec, ArenaLowerError> {
        let lowerer = ryo_plan::select::factory::new(
            ryo_plan::select::concepts::lower::factory::new(Off),
            Off,
        );
        lowerer.lower_rule(query, rule_ordinal)
    }
}

struct CompositionFixture {
    operation: StubQueryWorkflow,
    select: StubSelectService,
    instruments: Off,
}

type Input = CompositionFixture;
type Value = Report;
type Failure = Error;

struct QueryOutcome(Result<Report, Error>);

impl<P: Program> From<P> for QueryOutcome {
    fn from(program: P) -> Self {
        Self(program.query(Files::Memory(vec![SourceFile::from((
            FilePath::from("sample.txt"),
            FileBytes(b"body".to_vec()),
        ))])))
    }
}

fn expected_report(end: SyntheticSpanEnd) -> Report {
    Report {
        results: vec![QueryResult {
            rule: RuleId::from("r0"),
            file: FilePath::from("sample.txt"),
            span: Span::Range(ByteSpan {
                start: ByteOffset(0_u32),
                end: ByteOffset(end.0),
            }),
            fields: Vec::new(),
        }],
        rejected_files: Vec::new(),
        diagnostics: Vec::new(),
        stats: Stats {
            files_evaluated: FileCount(1_usize),
            files_replayed: FileCount(0_usize),
            evaluated_files: vec![FilePath::from("sample.txt")],
            replayed_files: Vec::new(),
            unreadable_files: Vec::new(),
            cache: CacheOutcome::Disabled,
            rules_compiled: RuleCount(0_usize),
            #[cfg(feature = "instrumentation")]
            nodes_visited: NodeCount(0_usize),
            #[cfg(feature = "instrumentation")]
            anchor_dispatches: DispatchCount(0_usize),
        },
    }
}

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("baseline_workflow"),
        word: Word::Succeeds,
        input: || CompositionFixture {
            operation: StubQueryWorkflow {
                span_end: SyntheticSpanEnd(4_u32),
                _transport: PhantomData,
            },
            select: StubSelectService,
            instruments: Off,
        },
        expect: Expect::Value(|| expected_report(SyntheticSpanEnd(4_u32))),
    },
    Case {
        name: CaseName("replacement_workflow"),
        word: Word::Succeeds,
        input: || CompositionFixture {
            operation: StubQueryWorkflow {
                span_end: SyntheticSpanEnd(8_u32),
                _transport: PhantomData,
            },
            select: StubSelectService,
            instruments: Off,
        },
        expect: Expect::Value(|| expected_report(SyntheticSpanEnd(8_u32))),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    let client = super::composition::build(input.operation, input.select, input.instruments);
    let program = client.compile(vec![Rule {
        id: RuleId::from("r0"),
        query: Query::from(Selector::ast("item")),
    }])?;
    QueryOutcome::from(program).0
}

#[test]
fn succeeds() {
    crate::cases::run(CASES, Word::Succeeds, subject);
}
