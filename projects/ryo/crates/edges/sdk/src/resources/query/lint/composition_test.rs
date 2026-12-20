//! The two supplied query implementations answer the same lint request differently.
use super::errors::LintError as QueryError;
use super::fixtures::request;
use super::interface::LintEntryServicePort as _;
use super::types::{Message, QueryReport, QueryRequest, QueryRequests};
use crate::cases::{Case, CaseName, Expect, Word};
use instrumentation::Off;
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_query::inbound::use_cases::query::errors::QueryError as CoreQueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, QueryBatchReport, QueryBuildIdentity, QueryCacheKeepOutcome,
    QueryCacheSnapshot, QueryReport as CoreQueryReport, QueryRoundTally,
    RunReport as CoreRunReport, RunRequest as CoreRunRequest, SessionReportOutput,
};

#[derive(Debug, PartialEq, Eq)]
enum Answer {
    Clean,
    Refused,
}
impl From<Vec<Result<QueryReport, QueryError>>> for Answer {
    fn from(reports: Vec<Result<QueryReport, QueryError>>) -> Self {
        match reports.as_slice() {
            [Ok(report)] if *report == QueryReport::default() => Self::Clean,
            [Err(QueryError::Execution { reason })] if *reason == Message::from("replacement") => {
                Self::Refused
            }
            _ => panic!("unexpected replies {reports:?}"),
        }
    }
}

struct ScriptedQuery(Answer);
impl QueryUseCase for ScriptedQuery {
    fn query(&self, _request: BatchQueryRequest) -> Result<CoreQueryReport, CoreQueryError> {
        panic!("LintEntryService dispatches through query_batch")
    }

    fn query_batch(
        &self,
        requests: ryo_query::inbound::use_cases::query::types::BatchQueryRequests,
    ) -> ryo_query::inbound::use_cases::query::types::BatchQueryOutcomes {
        assert_eq!(requests.0, [BatchQueryRequest::from(request())]);
        ryo_query::inbound::use_cases::query::types::BatchQueryOutcomes(vec![match self.0 {
            Answer::Clean => Ok(CoreQueryReport::default()),
            Answer::Refused => Err(CoreQueryError::Execution {
                reason: String::from("replacement"),
            }),
        }])
    }

    fn query_batch_with_tally(
        &self,
        requests: ryo_query::inbound::use_cases::query::types::BatchQueryRequests,
    ) -> QueryBatchReport<CoreQueryError> {
        QueryBatchReport {
            results: self.query_batch(requests).0,
            round_tally: QueryRoundTally::default(),
        }
    }

    fn rows(&self, _request: CoreRunRequest) -> Result<CoreRunReport, CoreQueryError> {
        panic!("rows unused by lint composition test")
    }

    fn check_budget(&self) -> Result<BudgetCheck, CoreQueryError> {
        panic!("check_budget unused by lint composition test")
    }

    fn session_report(&self) -> SessionReportOutput {
        SessionReportOutput::Absent
    }

    fn cache_read(&self) -> Result<QueryCacheSnapshot, CoreQueryError> {
        panic!("cache_read unused by lint composition test")
    }

    fn cache_keep(
        &self,
        _: ryo_query::inbound::use_cases::query::types::QueryKeptScopes,
    ) -> Result<QueryCacheKeepOutcome, CoreQueryError> {
        panic!("cache_keep unused by lint composition test")
    }

    fn cache_build_identity(&self) -> Result<QueryBuildIdentity, CoreQueryError> {
        panic!("cache_build_identity unused by lint composition test")
    }

    fn verify_scheduler(&self) -> Result<(), CoreQueryError> {
        panic!("verify_scheduler unused by lint composition test")
    }
}
struct Fixture<W> {
    workflow: W,
    instruments: Off,
    requests: Vec<QueryRequest>,
}
type Input = Fixture<ScriptedQuery>;
type Value = Answer;
type Failure = usize;

fn fixture(answer: Answer) -> Input {
    Fixture {
        workflow: ScriptedQuery(answer),
        instruments: Off,
        requests: vec![request()],
    }
}
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the selected workflow answers with a clean report"),
        word: Word::Succeeds,
        input: || fixture(Answer::Clean),
        expect: Expect::Value(Answer::Clean),
    },
    Case {
        name: CaseName("the replacement returns its exact per-slot refusal"),
        word: Word::Succeeds,
        input: || fixture(Answer::Refused),
        expect: Expect::Value(Answer::Refused),
    },
];
fn subject(input: Input) -> Result<Value, Failure> {
    let entry = super::composition::build(input.workflow, input.instruments);
    let reports = entry.lint(QueryRequests(input.requests)).0;
    if reports.len() != 1 {
        return Err(reports.len());
    }
    Ok(Answer::from(reports))
}
#[test]
fn succeeds() {
    crate::cases::run(CASES, Word::Succeeds, subject);
}
