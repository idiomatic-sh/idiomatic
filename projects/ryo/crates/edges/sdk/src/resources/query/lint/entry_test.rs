//! Public dispatch bypasses an empty round.
use super::types::Linter;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use instrumentation::Off;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::{QueryError, QueryReport, QueryRequest};

struct NoDispatch;
impl QueryUseCase for NoDispatch {
    fn query(&self, _: Vec<QueryRequest>) -> Vec<Result<QueryReport, QueryError>> {
        panic!("an empty batch should never reach the workflow")
    }
}
type Input = Vec<QueryRequest>;
type Value = Vec<Result<QueryReport, QueryError>>;
type Failure = QueryError;
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("empty batches produce no reports or workflow calls"),
    word: Word::Succeeds,
    input: Vec::new,
    expect: Expect::Value(Vec::new()),
}];
fn subject(input: Input) -> Result<Value, Failure> {
    let linter = Linter {
        inner: super::composition::build(NoDispatch, Off),
    };
    let reports = linter.lint(input);
    for result in &reports {
        let _report = result.as_ref().map_err(Clone::clone)?;
    }
    Ok(reports)
}
#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
