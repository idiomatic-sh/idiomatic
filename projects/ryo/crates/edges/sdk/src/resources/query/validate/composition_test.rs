//! Substitute the validator without changing the SDK entry or the request.
use super::errors::ValidateError;
use super::interface::ValidateEntryServicePort as _;
use super::types::ValidateRequest;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::query::types::RyoQlQuery;
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_operators::run::types::StepCount;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery as CoreRyoQlQuery;
use ryo_validate::inbound::use_cases::validate::errors::ValidateError as CoreValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::types::{
    ValidateReport as CoreValidateReport, ValidateRequest as CoreValidateRequest,
};
use std::sync::{Arc, Mutex, PoisonError};

const QUERY: &str =
    "let f = select path from \"filesystem.file\";\nemit f subject \"path\" key(\"path\");";

struct ScriptedValidation(StepCount);

impl ValidateUseCase for ScriptedValidation {
    fn validate(
        &self,
        request: CoreValidateRequest,
    ) -> Result<CoreValidateReport, CoreValidateError> {
        assert_eq!(request.text, CoreRyoQlQuery::from(query()));
        assert!(
            request.hosted.is_empty()
                && request.observations.is_empty()
                && request.named.is_empty()
        );
        Ok(CoreValidateReport {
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

struct Fixture<W> {
    workflow: W,
    instruments: DispatchLog,
    request: ValidateRequest,
}

type Input = Fixture<ScriptedValidation>;
type Value = u64;
type Failure = ValidateError;

fn fixture(steps: StepCount) -> Input {
    Input {
        workflow: ScriptedValidation(steps),
        instruments: DispatchLog::default(),
        request: ValidateRequest {
            text: query(),
            hosted: Vec::new(),
            observations: Vec::new(),
            named: Vec::new(),
        },
    }
}

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the SDK uses the supplied validator"),
        word: Word::Succeeds,
        input: || fixture(StepCount::from(3_u64)),
        expect: Expect::Value(3),
    },
    Case {
        name: CaseName("a replacement validator changes the same request's result"),
        word: Word::Succeeds,
        input: || fixture(StepCount::from(7_u64)),
        expect: Expect::Value(7),
    },
];

fn query() -> RyoQlQuery {
    RyoQlQuery::try_from(QUERY).expect("valid test query")
}

fn subject(input: Input) -> Result<Value, Failure> {
    let log = input.instruments.clone();
    let entry = super::composition::build(input.workflow, input.instruments);
    let report = entry.validate(input.request)?;
    assert_eq!(
        *log.0.lock().unwrap_or_else(PoisonError::into_inner),
        ["sdk.validate.dispatch"]
    );
    Ok(u64::from(report.steps))
}

#[test]
fn succeeds() {
    crate::cases::run(CASES, Word::Succeeds, subject);
}
