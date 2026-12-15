//! Unit tests for `query::validate`, `query::validate_with`, `ValidateRequestSchema`, and
//! `query::operator_word`.

use super::super::operator_word;
use super::super::types::LanguageRegistrations;
use super::types::Validator;
use crate::cases::{Case, CaseName, Expect, Word, run};
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_operators::OperatorName;
use ryo_ryoql::{QueryText, RefusedKind, RyoQlQuery};
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::types::ValidateRequest;
use std::sync::{Arc, Mutex, PoisonError};

/// Local kit verifying `validate_with` and `&LanguageRegistrations<K, impl ryo_language::Dictionaries<Instruments = K>>` instrumentation forwarding.
#[derive(Clone, Default)]
struct ValidateKit {
    /// Completed point names.
    points: Arc<Mutex<Vec<String>>>,
}

impl Instruments for ValidateKit {
    type Start = PointName;

    fn enter(&self, point: PointName) -> Self::Start {
        point
    }

    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        self.points
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(String::from(<&str>::from(start)));
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Input for one `validate` unit test row.
#[derive(Clone, Copy, Debug)]
enum ValidateInput {
    /// Recorder coverage of the selected root and module grammars.
    Grammar,
    /// Validate a query string against an uninstrumented bundle.
    Query(&'static str),
    /// Validate a query string against an instrumented `LanguageRegistrations<ValidateKit>` via
    /// `validate_with`.
    InstrumentedQuery(&'static str),
    /// Check `operator_word` spelling for `OperatorName::Select`.
    OperatorWord,
    /// Build a bundled module query through the SDK's `query_module_*` / `with_modules` helpers.
    BundledModules,
}

/// Summary verdict compared in `CASES`.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ValidateVerdict {
    /// Recorder coverage of the selected root and module grammars.
    Grammar,
    /// Accepted with exact step count.
    Valid {
        /// Exact reported step count.
        steps: u64,
    },
    /// Accepted via `validate_with` over an instrumented bundle with recorded `validate` point.
    InstrumentedValid {
        /// Exact reported step count.
        steps: u64,
        /// Whether `validate` point was recorded on the caller's kit.
        recorded_validate_point: bool,
        /// Number of nested declaration resolutions observed by the SDK caller.
        declaration_calls: usize,
    },
    /// `operator_word(Select)` returned `"select"`.
    WordMatches(&'static str),
}

/// Refusal kind compared in `CASES`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ValidateFailure {
    /// Refused with a syntax or semantic error.
    Refused(RefusedKind),
}

/// Input type alias matching the `entry-test` template.
type Input = ValidateInput;
/// Output value type alias matching the `entry-test` template.
type Value = ValidateVerdict;
/// Failure type alias matching the `entry-test` template.
type Failure = ValidateFailure;

/// Rows proving `query::validate`, `query::validate_with`, and `query::operator_word`.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the_command_recorder_reaches_root_and_module_grammar_stages"),
        word: Word::Succeeds,
        input: || ValidateInput::Grammar,
        expect: Expect::Value(ValidateVerdict::Grammar),
    },
    Case {
        name: CaseName(
            "validates a query bundled via query_module_source_try_new and with_modules",
        ),
        word: Word::Succeeds,
        input: || ValidateInput::BundledModules,
        expect: Expect::Value(ValidateVerdict::Valid { steps: 2_u64 }),
    },
    Case {
        name: CaseName("validates a well-formed filesystem.file query"),
        word: Word::Succeeds,
        input: || {
            ValidateInput::Query(
                "let files = select path from \"filesystem.file\";\nemit files subject \"path\" key(\"path\");",
            )
        },
        expect: Expect::Value(ValidateVerdict::Valid { steps: 2_u64 }),
    },
    Case {
        name: CaseName(
            "validate_with accepts an instrumented LanguageRegistrations<K, impl ryo_language::Dictionaries<Instruments = K>> bundle",
        ),
        word: Word::Succeeds,
        input: || {
            ValidateInput::InstrumentedQuery(
                "let files = select path from \"filesystem.file\";\nemit files subject \"path\" key(\"path\");",
            )
        },
        expect: Expect::Value(ValidateVerdict::InstrumentedValid {
            steps: 2_u64,
            recorded_validate_point: true,
            declaration_calls: 1,
        }),
    },
    Case {
        name: CaseName("operator_word returns canonical catalog spelling"),
        word: Word::Succeeds,
        input: || ValidateInput::OperatorWord,
        expect: Expect::Value(ValidateVerdict::WordMatches("select")),
    },
    Case {
        name: CaseName("refuses a query naming an unknown relation"),
        word: Word::Refuses,
        input: || {
            ValidateInput::Query(
                "let rows = select path from \"no-such-relation\";\nemit rows subject \"path\" key(\"path\");",
            )
        },
        expect: Expect::Error(ValidateFailure::Refused(RefusedKind::UnknownRelation)),
    },
    Case {
        name: CaseName("refuses malformed RyoQL syntax"),
        word: Word::Refuses,
        input: || ValidateInput::Query("let broken = ;"),
        expect: Expect::Error(ValidateFailure::Refused(RefusedKind::Syntax)),
    },
];

/// Runs one validation or operator-word case.
fn subject(input: ValidateInput) -> Result<ValidateVerdict, ValidateFailure> {
    match input {
        ValidateInput::Grammar => {
            crate::cases::check_grammar(super::composition::build_syntax);
            Ok(ValidateVerdict::Grammar)
        }
        ValidateInput::OperatorWord => {
            let word = operator_word(OperatorName::Select);
            Ok(ValidateVerdict::WordMatches(<&str>::from(word)))
        }
        ValidateInput::BundledModules => {
            let source = crate::resources::query::query_module_source_try_new(
                "helper/items".into(),
                "output relation<file: file, span: span>;\nlet x = select file, span from \"syntax-tree\";\nreturn x;"
                    .into(),
            )
            .map_err(|_err| ValidateFailure::Refused(RefusedKind::Invalid))?;
            let catalog = crate::resources::query::query_module_catalog_try_new([source])
                .map_err(|_err| ValidateFailure::Refused(RefusedKind::Invalid))?;
            let bundled = crate::resources::query::with_modules(
                "root".into(),
                "import helper from \"helper/items\";\nlet rows = helper();\nemit rows subject \"file\" key(\"span\");"
                    .into(),
                &catalog,
            )
            .map_err(|_err| ValidateFailure::Refused(RefusedKind::Invalid))?;
            let validator =
                Validator::new(LanguageRegistrations::instrumented(instrumentation::Off));
            validator
                .validate(ValidateRequest {
                    text: bundled,
                    hosted: Vec::new(),
                    observations: Vec::new(),
                    named: Vec::new(),
                })
                .map(|report| ValidateVerdict::Valid {
                    steps: u64::from(report.steps),
                })
                .map_err(|_err| ValidateFailure::Refused(RefusedKind::Invalid))
        }
        ValidateInput::Query(text) => {
            let languages = LanguageRegistrations::instrumented(instrumentation::Off);
            let query =
                RyoQlQuery::try_from(QueryText::from(String::from(text))).expect("non-blank query");
            let request = ValidateRequest {
                text: query,
                hosted: Vec::new(),
                observations: Vec::new(),
                named: Vec::new(),
            };
            let validator = Validator::new(languages);
            match validator.validate(request) {
                Ok(report) => Ok(ValidateVerdict::Valid {
                    steps: u64::from(report.steps),
                }),
                Err(ValidateError::Refused { error } | ValidateError::Uncompilable { error }) => {
                    Err(ValidateFailure::Refused(error.kind))
                }
                Err(ValidateError::UnknownKind { .. }) => {
                    Err(ValidateFailure::Refused(RefusedKind::Invalid))
                }
            }
        }
        ValidateInput::InstrumentedQuery(text) => {
            let kit = ValidateKit::default();
            let languages = LanguageRegistrations::instrumented(kit.clone());
            let query =
                RyoQlQuery::try_from(QueryText::from(String::from(text))).expect("non-blank query");
            let request = ValidateRequest {
                text: query,
                hosted: Vec::new(),
                observations: Vec::new(),
                named: Vec::new(),
            };
            let validator = Validator::instrumented(languages);
            match validator.validate(request) {
                Ok(report) => {
                    let points = kit.points.lock().unwrap_or_else(PoisonError::into_inner);
                    let recorded = points.iter().any(|point| point == "validate.validate");
                    let declaration_calls = points
                        .iter()
                        .filter(|point| *point == "validate.declarations")
                        .count();
                    Ok(ValidateVerdict::InstrumentedValid {
                        steps: u64::from(report.steps),
                        recorded_validate_point: recorded,
                        declaration_calls,
                    })
                }
                Err(ValidateError::Refused { error } | ValidateError::Uncompilable { error }) => {
                    Err(ValidateFailure::Refused(error.kind))
                }
                Err(ValidateError::UnknownKind { .. }) => {
                    Err(ValidateFailure::Refused(RefusedKind::Invalid))
                }
            }
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}
