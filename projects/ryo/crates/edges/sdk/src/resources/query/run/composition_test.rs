//! Verify that the selected rows workflow receives the checked request.
use super::errors::RunError as RowsError;
use super::interface::RunEntryServicePort as _;
use super::types::{RowLimit, RunRequest};
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::query::types::RyoQlQuery;
use instrumentation::recording::Recorder;
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_query::inbound::use_cases::query::errors::QueryError as CoreQueryError;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::BatchQueryOutcomes;
use ryo_query::inbound::use_cases::query::types::BatchQueryRequests;
use ryo_query::inbound::use_cases::query::types::QueryKeptScopes;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, QueryBatchReport, QueryBuildIdentity, QueryCacheKeepOutcome,
    QueryCacheSnapshot, QueryReport as CoreQueryReport, RunReport as CoreRunReport,
    RunRequest as CoreRunRequest, SessionReportOutput,
};
use std::path::PathBuf;

fn sample_request() -> RunRequest {
    RunRequest {
        root: PathBuf::from("repository"),
        queries: vec![
            RyoQlQuery::try_from("let f = source(); emit f subject file key(file);")
                .expect("valid query"),
        ],
        limit: RowLimit::default(),
    }
}

struct CountRows(usize);

impl QueryUseCase for CountRows {
    fn query(&self, _: BatchQueryRequest) -> Result<CoreQueryReport, CoreQueryError> {
        panic!("query unused by run composition test")
    }

    fn query_batch(&self, _: BatchQueryRequests) -> BatchQueryOutcomes<QueryError> {
        panic!("query_batch unused by run composition test")
    }

    fn query_batch_with_tally(&self, _: BatchQueryRequests) -> QueryBatchReport<CoreQueryError> {
        panic!("query_batch_with_tally unused by run composition test")
    }

    fn rows(&self, request: CoreRunRequest) -> Result<CoreRunReport, CoreQueryError> {
        assert_eq!(request, CoreRunRequest::from(sample_request()));
        Ok(CoreRunReport {
            total: self.0.into(),
            ..CoreRunReport::default()
        })
    }

    fn check_budget(&self) -> Result<BudgetCheck, CoreQueryError> {
        panic!("check_budget unused by run composition test")
    }

    fn session_report(&self) -> SessionReportOutput {
        SessionReportOutput::Absent
    }

    fn cache_read(&self) -> Result<QueryCacheSnapshot, CoreQueryError> {
        panic!("cache_read unused by run composition test")
    }

    fn cache_keep(&self, _: QueryKeptScopes) -> Result<QueryCacheKeepOutcome, CoreQueryError> {
        panic!("cache_keep unused by run composition test")
    }

    fn cache_build_identity(&self) -> Result<QueryBuildIdentity, CoreQueryError> {
        panic!("cache_build_identity unused by run composition test")
    }

    fn verify_scheduler(&self) -> Result<(), CoreQueryError> {
        panic!("verify_scheduler unused by run composition test")
    }
}

struct Fixture<W> {
    workflow: W,
    instruments: Recorder,
    request: RunRequest,
}
type Input = Fixture<CountRows>;
type Value = usize;
type Failure = RowsError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the supplied operation counts two rows"),
        word: Word::Succeeds,
        input: || Fixture {
            workflow: CountRows(2),
            request: sample_request(),
            instruments: Recorder::default(),
        },
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("a replacement counts seven for the same request"),
        word: Word::Succeeds,
        input: || Fixture {
            workflow: CountRows(7),
            request: sample_request(),
            instruments: Recorder::default(),
        },
        expect: Expect::Value(7),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    let log = input.instruments.clone();
    let entry = super::composition::build(input.workflow, input.instruments);
    let report = entry.run(input.request)?;
    let snapshot = log.snapshot().expect("balanced dispatch");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["sdk.run.dispatch"].calls, 1);
    Ok(usize::from(report.total))
}

#[test]
fn succeeds() {
    crate::cases::run(CASES, Word::Succeeds, subject);
}
