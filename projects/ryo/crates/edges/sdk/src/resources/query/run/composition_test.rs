//! Verify that the selected rows workflow receives the checked request.

use super::interface::RunEntryServicePort as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase;
use ryo_query::{RowLimit, RowsError, RunReport, RunRequest};
use ryo_ryoql::{QueryView, RyoQlQuery};
use std::path::PathBuf;

fn sample_request() -> RunRequest {
    RunRequest {
        root: PathBuf::from("repository"),
        queries: vec![
            RyoQlQuery::try_from(QueryView::from(
                "let f = source(); emit f subject file key(file);",
            ))
            .expect("valid query"),
        ],
        limit: RowLimit::default(),
    }
}

struct CountRows(usize);

impl RowsUseCase for CountRows {
    fn rows(&self, request: RunRequest) -> Result<RunReport, RowsError> {
        assert_eq!(request, sample_request());
        let mut answer = RunReport::default();
        answer.total = self.0.into();
        Ok(answer)
    }
}

struct Fixture<W> {
    workflow: W,
    instruments: instrumentation::recording::Recorder,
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
            instruments: instrumentation::recording::Recorder::default(),
        },
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("a replacement counts seven for the same request"),
        word: Word::Succeeds,
        input: || Fixture {
            workflow: CountRows(7),
            request: sample_request(),
            instruments: instrumentation::recording::Recorder::default(),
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
    run(CASES, Word::Succeeds, subject);
}
