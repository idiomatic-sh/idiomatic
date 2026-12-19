//! Replacing the validator changes the outcome of the same command line.
use super::interface::{ValidateArguments, ValidateCommandServicePort as _};
use crate::cases::{Case, CaseName, Expect, Word};
use crate::outcome::Outcome;
use crate::output::progress::ProgressService;
use crate::output::render::adapters::quiet::adapter::RenderQuietAdapter;
use instrumentation::recording::{Recorder, RecordingError};
use ryo_operators::run::types::StepCount;
use ryo_ryoql::query_tokens::types::{Attribution, QuerySpan};
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::types::{ValidateReport, ValidateRequest};

/// The verdict chosen by the caller for one checked request.
struct Verdict(Result<ValidateReport, ValidateError>);

impl ValidateUseCase for Verdict {
    fn validate(&self, request: ValidateRequest) -> Result<ValidateReport, ValidateError> {
        assert_eq!(
            request,
            super::schemas::request(QUERY.to_owned()).expect("valid query")
        );
        self.0.clone()
    }
}

/// The same command line in both substitutions.
const QUERY: &str = "let f = select * from \"function\"; emit f subject file key(file);";

/// Every dependency supplied to the command.
struct Fixture {
    /// The only choice varied by the cases.
    operation: Verdict,
    /// Recorder passed to operator bindings.
    bindings_kit: Recorder,
    /// Recorder passed to the operator catalog.
    operators_kit: Recorder,
    /// Record command execution.
    kit: Recorder,
    /// Suppress standard output.
    output: RenderQuietAdapter<Recorder, ProgressService>,
    /// Unchanged arguments.
    arguments: ValidateArguments,
}

/// One command invocation with its supplied dependencies.
type Input = Fixture;
/// Exit outcome of the selected command.
type Value = Outcome;
/// The recorder rejects any unbalanced command execution.
type Failure = RecordingError;

/// Select the same operator set, renderer and arguments for both cases.
fn fixture(verdict: Result<ValidateReport, ValidateError>) -> Input {
    let kit = Recorder::default();
    Fixture {
        operation: Verdict(verdict),
        bindings_kit: kit.clone(),
        operators_kit: kit.clone(),
        output: RenderQuietAdapter::new(kit.clone(), ProgressService::default()),
        kit,
        arguments: ValidateArguments {
            text: QUERY.to_owned(),
        },
    }
}

/// The visible effect of substituting the supplied workflow.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the supplied workflow accepts the query"),
        word: Word::Succeeds,
        input: || {
            fixture(Ok(ValidateReport {
                steps: StepCount::from(1_u64),
                operators: Vec::new(),
                relations: Vec::new(),
            }))
        },
        expect: Expect::Value(Outcome::Success),
    },
    Case {
        name: CaseName("the replacement workflow rejects the same query"),
        word: Word::Succeeds,
        input: || {
            fixture(Err(ValidateError::UnknownKind {
                reason: "unsupported function".to_owned().into(),
                origin: Attribution::Unlocated,
                span: QuerySpan {
                    start: 23_usize.into(),
                    end: 31_usize.into(),
                },
            }))
        },
        expect: Expect::Value(Outcome::Error),
    },
];

/// Check the command through its executable contract.
fn subject(input: Input) -> Result<Value, Failure> {
    let log = input.kit.clone();
    let bindings = ryo_operators::operator_catalog::concepts::operator_bindings::factory::new(
        input.bindings_kit,
    );
    let operators = ryo_operators::operator_catalog::factory::new(bindings, input.operators_kit);
    let command = super::composition::build(input.operation, operators, input.kit, input.output);
    let outcome = command.run(input.arguments);
    let snapshot = log.snapshot()?;
    let worker = &snapshot.threads[&std::thread::current().id()];
    assert_eq!(worker.points["cli.query.validate"].calls, 1);
    Ok(outcome)
}

/// Both substitution cases return the selected outcome.
#[test]
fn succeeds() {
    crate::cases::run(CASES, Word::Succeeds, subject);
}
