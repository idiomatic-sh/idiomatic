//! Public dispatch bypasses an empty round and maps every workflow error variant.
use super::errors::LintError;
use super::types::{Linter, QueryReport, QueryRequest, RuleId, RuleIdSchema};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use instrumentation::Off;
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_plan::lower::schema::RuleId as CoreRuleId;
use ryo_query::inbound::use_cases::query::errors::QueryError as CoreQueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, FailedPort, QueryReport as CoreQueryReport, RunReport as CoreRunReport,
    RunRequest as CoreRunRequest, SessionReportOutput,
};
use ryo_relations::description::types::{HostColumnName, HostKind, HostRelationName, LanguageName};
use ryo_ryoql::check::types::{RefusedKind, RefusedQuery};
use ryo_ryoql::query_tokens::types::{Attribution, ByteOffset, QuerySpan, RefusalMessage};
use ryo_table::table::types::Count;
use std::path::PathBuf;

struct NoDispatch;
impl QueryUseCase for NoDispatch {
    fn query(&self, _: BatchQueryRequest) -> Result<CoreQueryReport, CoreQueryError> {
        panic!("an empty batch should never reach the workflow")
    }

    fn query_batch(
        &self,
        _: Vec<BatchQueryRequest>,
    ) -> Vec<Result<CoreQueryReport, CoreQueryError>> {
        panic!("an empty batch should never reach the workflow")
    }

    fn rows(&self, _: CoreRunRequest) -> Result<CoreRunReport, CoreQueryError> {
        panic!("rows unused by lint entry test")
    }

    fn check_budget(&self) -> Result<BudgetCheck, CoreQueryError> {
        panic!("check_budget unused by lint entry test")
    }

    fn session_report(&self) -> SessionReportOutput {
        SessionReportOutput::Absent
    }
}

/// Verifies every `LintError` variant is preserved by `From<CoreQueryError>`.
fn verify_error_mapping() {
    type ErrorCheck = fn(&LintError) -> bool;
    let rule =
        CoreRuleId::from(RuleId::try_from(RuleIdSchema::from("rule-one")).expect("valid rule id"));
    let refused = RefusedQuery {
        kind: RefusedKind::Syntax,
        message: RefusalMessage::from(String::from("bad")),
        span: QuerySpan {
            start: ByteOffset::from(0_usize),
            end: ByteOffset::from(1_usize),
        },
        origin: Attribution::Unlocated,
    };
    let pairs: [(CoreQueryError, ErrorCheck); 11] = [
        (
            CoreQueryError::DuplicateHostRelation {
                name: HostRelationName::from(String::from("dup")),
            },
            |err| matches!(err, LintError::DuplicateHostRelation { .. }),
        ),
        (
            CoreQueryError::Execution {
                reason: String::from("boom"),
            },
            |err| matches!(err, LintError::Execution { .. }),
        ),
        (
            CoreQueryError::HostCellKind {
                relation: HostRelationName::from(String::from("host")),
                row: 0_usize,
                column: HostColumnName::from(String::from("col")),
                expected: HostKind::Text,
            },
            |err| matches!(err, LintError::HostCellKind { .. }),
        ),
        (
            CoreQueryError::HostRowWidth {
                relation: HostRelationName::from(String::from("host")),
                row: 0_usize,
                expected: Count::from(2_usize),
                given: Count::from(1_usize),
            },
            |err| matches!(err, LintError::HostRowWidth { .. }),
        ),
        (
            CoreQueryError::Io {
                what: FailedPort::Corpus,
                reason: String::from("read failed"),
            },
            |err| matches!(err, LintError::Io { .. }),
        ),
        (
            CoreQueryError::MissingParameter { id: rule.clone() },
            |err| matches!(err, LintError::MissingParameter { .. }),
        ),
        (
            CoreQueryError::ObservationBindings {
                reason: String::from("bad binding"),
            },
            |err| matches!(err, LintError::ObservationBindings { .. }),
        ),
        (
            CoreQueryError::PathNotText {
                path: PathBuf::from("non-utf8"),
            },
            |err| matches!(err, LintError::PathNotText { .. }),
        ),
        (
            CoreQueryError::Rule {
                id: rule.clone(),
                error: refused,
            },
            |err| matches!(err, LintError::Rule { .. }),
        ),
        (
            CoreQueryError::SourceLanguage {
                name: LanguageName::from(String::from("unknown")),
            },
            |err| matches!(err, LintError::SourceLanguage { .. }),
        ),
        (
            CoreQueryError::Unrunnable {
                id: rule,
                reason: String::from("cannot run"),
            },
            |err| matches!(err, LintError::Unrunnable { .. }),
        ),
    ];
    for (core_err, check) in pairs {
        let mapped = LintError::from(core_err);
        assert!(check(&mapped), "unexpected mapped LintError: {mapped:?}");
    }
}

type Input = Vec<QueryRequest>;
type Value = Vec<Result<QueryReport, LintError>>;
type Failure = LintError;
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("empty batches produce no reports or workflow calls"),
    word: Word::Succeeds,
    input: Vec::new,
    expect: Expect::Value(Vec::new()),
}];
fn subject(input: Input) -> Result<Value, Failure> {
    verify_error_mapping();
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
