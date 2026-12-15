//! Substitute the validator without changing the SDK entry or the request.

use super::composition::QueryValidateParts;
use super::interface::ValidateEntryServicePort as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_operators::StepCount;
use ryo_ryoql::{QueryView, RyoQlQuery};
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::types::ValidateReport;
use ryo_validate::inbound::use_cases::validate::types::ValidateRequest;
use std::sync::{Arc, Mutex, PoisonError};

const QUERY: &str =
    "let f = select path from \"filesystem.file\";\nemit f subject \"path\" key(\"path\");";

struct ScriptedValidation(StepCount);

impl ValidateUseCase for ScriptedValidation {
    fn validate(&self, request: ValidateRequest) -> Result<ValidateReport, ValidateError> {
        assert_eq!(request.text, query());
        assert!(
            request.hosted.is_empty()
                && request.observations.is_empty()
                && request.named.is_empty()
        );
        Ok(ValidateReport {
            steps: self.0,
            relations: Vec::new(),
            operators: Vec::new(),
        })
    }
}

#[derive(Clone, Default)]
struct DispatchLog(Arc<Mutex<Vec<&'static str>>>);

impl Instruments for DispatchLog {
    type Start = PointName;
    fn enter(&self, point: PointName) -> PointName {
        point
    }
    fn leave(&self, start: PointName, _: &[MeasurementCount]) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(start.into());
    }
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

type Input = ScriptedValidation;
type Value = u64;
type Failure = ValidateError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the SDK uses the supplied validator"),
        word: Word::Succeeds,
        input: || ScriptedValidation(StepCount::from(3_u64)),
        expect: Expect::Value(3),
    },
    Case {
        name: CaseName("a replacement validator changes the same request's result"),
        word: Word::Succeeds,
        input: || ScriptedValidation(StepCount::from(7_u64)),
        expect: Expect::Value(7),
    },
];

fn query() -> RyoQlQuery {
    RyoQlQuery::try_from(QueryView::from(QUERY)).expect("valid test query")
}

fn subject(input: Input) -> Result<Value, Failure> {
    let log = DispatchLog::default();
    let parts = QueryValidateParts {
        workflow: input,
        instruments: log.clone(),
    };
    let entry = super::composition::compose(parts, super::factory::new);
    let report = entry.validate(ValidateRequest {
        text: query(),
        hosted: Vec::new(),
        observations: Vec::new(),
        named: Vec::new(),
    })?;
    assert_eq!(
        *log.0.lock().unwrap_or_else(PoisonError::into_inner),
        ["sdk.validate.dispatch"]
    );
    Ok(u64::from(report.steps))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
