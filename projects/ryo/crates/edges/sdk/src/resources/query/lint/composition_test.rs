//! The two supplied query implementations answer the same lint request differently.
use super::fixtures::request;
use super::interface::LintEntryServicePort as _;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use instrumentation::Off;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::{Message, QueryError, QueryReport, QueryRequest};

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
    fn query(&self, requests: Vec<QueryRequest>) -> Vec<Result<QueryReport, QueryError>> {
        assert_eq!(requests, [request()]);
        vec![match self.0 {
            Answer::Clean => Ok(QueryReport::default()),
            Answer::Refused => Err(QueryError::Execution {
                reason: Message::from("replacement"),
            }),
        }]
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
    let reports = entry.lint(input.requests);
    if reports.len() != 1 {
        return Err(reports.len());
    }
    Ok(Answer::from(reports))
}
#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
