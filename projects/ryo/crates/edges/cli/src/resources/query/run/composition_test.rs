//! One production command, with only the supplied rows workflow changed.
use super::interface::{RunArguments, RunCommandServicePort as _, RunInput};
use crate::cases::{Case, CaseName, Expect, Word};
use crate::outcome::Outcome;
use crate::output::RowWriter;
use crate::output::progress::ProgressService;
use crate::output::render::adapters::markdown::adapter::RenderMarkdownAdapter;
use crate::output::render::interface::RenderOutboundPort as _;
use crate::output::render::types::{DestinationService, Document, Held};
use instrumentation::recording::{Recorder, RecordingError};
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_language::author::types::RootPath;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::BatchQueryOutcomes;
use ryo_query::inbound::use_cases::query::types::BatchQueryRequests;
use ryo_query::inbound::use_cases::query::types::QueryKeptScopes;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, QueryBatchReport, QueryBuildIdentity, QueryCacheKeepOutcome,
    QueryCacheSnapshot, QueryReport, QueryRoundTally, RunReport, RunRequest, SessionReportOutput,
};

/// A selected answer for the same checked request.
struct SelectedRows(Result<RunReport, QueryError>);

impl QueryUseCase for SelectedRows {
    fn query(&self, _request: BatchQueryRequest) -> Result<QueryReport, QueryError> {
        Err(QueryError::Execution {
            reason: "selected rows double handles rows() only".to_owned(),
        })
    }

    fn query_batch(&self, requests: BatchQueryRequests) -> BatchQueryOutcomes<QueryError> {
        BatchQueryOutcomes(
            requests
                .0
                .into_iter()
                .map(|request| self.query(request))
                .collect(),
        )
    }

    fn rows(&self, request: RunRequest) -> Result<RunReport, QueryError> {
        assert_eq!(request.root, std::path::Path::new("project"));
        self.0.clone()
    }

    fn check_budget(&self) -> Result<BudgetCheck, QueryError> {
        Ok(BudgetCheck::Fits)
    }

    fn session_report(&self) -> SessionReportOutput {
        SessionReportOutput::Absent
    }

    fn query_batch_with_tally(&self, requests: BatchQueryRequests) -> QueryBatchReport<QueryError> {
        QueryBatchReport {
            results: self.query_batch(requests).0,
            round_tally: QueryRoundTally::default(),
        }
    }

    fn cache_read(&self) -> Result<QueryCacheSnapshot, QueryError> {
        Err(QueryError::Execution {
            reason: "selected rows double handles rows() only".to_owned(),
        })
    }

    fn cache_keep(&self, _scopes: QueryKeptScopes) -> Result<QueryCacheKeepOutcome, QueryError> {
        Err(QueryError::Execution {
            reason: "selected rows double handles rows() only".to_owned(),
        })
    }

    fn cache_build_identity(&self) -> Result<QueryBuildIdentity, QueryError> {
        Err(QueryError::Execution {
            reason: "selected rows double handles rows() only".to_owned(),
        })
    }

    fn verify_scheduler(&self) -> Result<(), QueryError> {
        Ok(())
    }
}

/// Inputs supplied by the caller for one execution.
struct Fixture {
    /// The only input replaced between cases.
    operation: SelectedRows,
    /// Document framing matched to the render adapter.
    document: Document,
    /// Recorder passed to the cell codec.
    cells_kit: Recorder,
    /// Recorder passed to the report writer.
    writer_kit: Recorder,
    /// The same captured destination for each answer.
    render: RenderMarkdownAdapter<Recorder, ProgressService, DestinationService>,
    /// The selected writer records a successful delivery only.
    kit: Recorder,
    /// Root selected by the caller.
    start: RootPath,
    /// Runtime input.
    request: RunInput,
}

/// Supply the same request, encoding and destination to both workflows.
fn fixture(answer: Result<RunReport, QueryError>) -> Fixture {
    let kit = Recorder::default();
    let render = RenderMarkdownAdapter::new(
        kit.clone(),
        ProgressService::default(),
        DestinationService::Captured(Held::default()),
    );
    let document = render.document();
    Fixture {
        operation: SelectedRows(answer),
        document,
        cells_kit: kit.clone(),
        writer_kit: kit.clone(),
        render,
        kit,
        start: RootPath::from("project".to_owned()),
        request: RunArguments {
            text: vec![
                r#"let f = select file from "function"; emit f subject "file" key("file");"#
                    .to_owned(),
            ],
            limit: super::schemas::default_limit(),
            memory_budget: 0,
        }
        .select()
        .input,
    }
}

/// Arguments for the real command builder.
type Input = Fixture;
/// Observed exit status.
type Value = Outcome;
/// The command represents refusal as an outcome.
type Failure = RecordingError;

/// Both use cases must control the status delivered by the command.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("uses the supplied workflow"),
        word: Word::Succeeds,
        input: || fixture(Ok(RunReport::default())),
        expect: Expect::Value(Outcome::Success),
    },
    Case {
        name: CaseName("the replacement workflow refuses the same query"),
        word: Word::Succeeds,
        input: || {
            fixture(Err(QueryError::Query {
                reason: "refused".to_owned(),
            }))
        },
        expect: Expect::Value(Outcome::Error),
    },
];

/// Call the same build and command as production.
fn subject(input: Input) -> Result<Value, Failure> {
    let observer = input.kit.clone();
    let cell_codec = ryo_relations::cells::factory::new(input.cells_kit);
    let writer = RowWriter::new(cell_codec, input.document, input.writer_kit);
    let command = super::composition::build(
        input.operation,
        writer,
        input.render,
        input.start,
        input.kit,
    );
    let outcome = command.run(input.request);
    let snapshot = observer.snapshot()?;
    let calls = snapshot
        .threads
        .values()
        .filter_map(|thread| thread.points.get("cli.query.run"))
        .map(|point| point.calls)
        .sum::<u64>();
    assert_eq!(calls, 1);
    let row_writes = snapshot
        .threads
        .values()
        .filter_map(|thread| thread.points.get("cli.render.rows"))
        .map(|point| point.calls)
        .sum::<u64>();
    assert_eq!(row_writes, u64::from(outcome == Outcome::Success));
    Ok(outcome)
}

#[test]
fn succeeds() {
    crate::cases::run(CASES, Word::Succeeds, subject);
}
