//! Public dispatch bypasses an empty round and maps every workflow error variant.
use super::errors::LintError;
use super::types::{Linter, QueryReport, QueryRequest, RuleId, RuleIdSchema};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::query::{
    CacheAdapter, CatalogText, FieldRequirement, FilePath, LanguageBundle as _,
    LanguageRegistrations, LinterCache, LinterPool, MemoryBudget, OperatorLookup, Recognition,
    RelationLookup, RelationName, RelationReading, RyoQlQuery, ValidateRequest, WorkerPool,
    Workers,
};
use core::num::NonZeroUsize;
use instrumentation::Off;
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_plan::lower::schema::RuleId as CoreRuleId;
use ryo_query::inbound::use_cases::query::errors::QueryError as CoreQueryError;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::BatchQueryOutcomes;
use ryo_query::inbound::use_cases::query::types::BatchQueryRequests;
use ryo_query::inbound::use_cases::query::types::QueryKeptScopes;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, FailedPort, QueryBatchReport, QueryBuildIdentity, QueryCacheKeepOutcome,
    QueryCacheSnapshot, QueryReport as CoreQueryReport, RunReport as CoreRunReport,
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

    fn query_batch(&self, _: BatchQueryRequests) -> BatchQueryOutcomes<QueryError> {
        panic!("an empty batch should never reach the workflow")
    }

    fn query_batch_with_tally(&self, _: BatchQueryRequests) -> QueryBatchReport<CoreQueryError> {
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

    fn cache_read(&self) -> Result<QueryCacheSnapshot, CoreQueryError> {
        panic!("cache_read unused by lint entry test")
    }

    fn cache_keep(&self, _: QueryKeptScopes) -> Result<QueryCacheKeepOutcome, CoreQueryError> {
        panic!("cache_keep unused by lint entry test")
    }

    fn cache_build_identity(&self) -> Result<QueryBuildIdentity, CoreQueryError> {
        panic!("cache_build_identity unused by lint entry test")
    }

    fn verify_scheduler(&self) -> Result<(), CoreQueryError> {
        panic!("verify_scheduler unused by lint entry test")
    }
}

/// Expected `CoreQueryError` -> `LintError` mapping assertion pair.
type LintErrorPair = (CoreQueryError, fn(&LintError) -> bool);

/// Runs `(CoreQueryError, predicate)` mapping assertions for `LintError::from`.
fn assert_lint_error_pairs(pairs: Vec<LintErrorPair>) {
    for (core_err, check) in pairs {
        let mapped = LintError::from(core_err);
        assert!(check(&mapped), "unexpected mapped LintError: {mapped:?}");
    }
}

/// Verifies rule, query, observation, and unrunnable `LintError` variants.
fn verify_error_mapping_tail(rule: CoreRuleId) {
    let refused = RefusedQuery {
        kind: RefusedKind::Syntax,
        message: RefusalMessage::from(String::from("bad")),
        span: QuerySpan {
            start: ByteOffset::from(0_usize),
            end: ByteOffset::from(1_usize),
        },
        origin: Attribution::Unlocated,
    };
    assert_lint_error_pairs(vec![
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
            CoreQueryError::Query {
                reason: String::from("bad query"),
            },
            |err| matches!(err, LintError::Query { .. }),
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
    ]);
}

/// Verifies every `LintError` variant is preserved by `From<CoreQueryError>`.
fn verify_error_mapping() {
    let rule =
        CoreRuleId::from(RuleId::try_from(RuleIdSchema::from("rule-one")).expect("valid rule id"));
    assert_lint_error_pairs(vec![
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
            CoreQueryError::Language {
                reason: String::from("bad lang"),
            },
            |err| matches!(err, LintError::Language { .. }),
        ),
        (
            CoreQueryError::MemoryBudgetExceeded {
                used: 100_u64,
                budget: 50_u64,
                plans: vec![rule.clone()],
            },
            |err| {
                matches!(
                    err,
                    LintError::MemoryBudgetExceeded {
                        used: 100_u64,
                        budget: 50_u64,
                        plans
                    } if plans.len() == 1_usize
                )
            },
        ),
    ]);
    verify_error_mapping_tail(rule);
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
    verify_language_bundle_and_catalog();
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

fn verify_language_bundle_and_catalog() {
    let raw_regs = LanguageRegistrations::new();
    let regs = raw_regs.clone().into_bundle();
    assert!(regs.skipped().0.is_empty(), "empty bundle skips nothing");
    assert!(
        regs.languages().0.is_empty(),
        "empty bundle links no language"
    );
    assert_eq!(
        regs.reads(&FilePath::from(String::from("sample.rs"))),
        Recognition::Declines
    );

    let relations = regs.list_relations().0;
    assert!(!relations.is_empty(), "catalog lists built-in relations");
    let func_name = RelationName::from(String::from("function"));
    let RelationLookup::Found(described_rel) = regs.describe_relation(&func_name) else {
        panic!("function relation exists");
    };
    assert_eq!(described_rel.name, func_name);
    assert!(!described_rel.columns.is_empty(), "function has columns");
    assert!(
        described_rel.languages.is_empty(),
        "no linked languages registered"
    );
    assert_eq!(
        regs.describe_relation(&RelationName::from(String::from("no-such-relation"))),
        RelationLookup::Unknown,
        "unknown relation returns Unknown"
    );

    let operators = regs.list_operators().0;
    assert!(!operators.is_empty(), "catalog lists query operators");
    let OperatorLookup::Found(select_op) = regs.describe_operator(&CatalogText::from("select"))
    else {
        panic!("select operator exists");
    };
    assert_eq!(select_op.name.as_ref(), "select");
    assert!(
        select_op
            .fields
            .iter()
            .any(|field| field.requirement == FieldRequirement::Required),
        "select has required fields"
    );
    assert_eq!(
        regs.describe_operator(&CatalogText::from("no-such-op")),
        OperatorLookup::Unknown,
        "unknown operator returns Unknown"
    );

    let productions = regs.grammar().0;
    assert!(!productions.is_empty(), "grammar has productions");
    assert_eq!(productions[0].name.as_ref(), "program");

    let validator = regs.build_validator();
    let query = RyoQlQuery::try_from(
        "let f = select path from \"filesystem.file\";\nemit f subject \"path\" key(\"path\");",
    )
    .expect("valid RyoQL");
    let report = validator
        .validate(ValidateRequest {
            observations: Vec::new(),
            text: query,
            hosted: Vec::new(),
            named: Vec::new(),
        })
        .expect("query validates");
    assert!(u64::from(report.steps) >= 1_u64);

    let direct_linter = Linter::with_memory(
        raw_regs,
        WorkerPool::current_thread(Off),
        MemoryBudget::Machine,
        CacheAdapter::off(),
    );
    assert_eq!(direct_linter.lint(Vec::new()), Vec::new());

    let bundle_linter = regs.build_linter(
        LinterPool::CurrentThread,
        MemoryBudget::Machine,
        LinterCache::Off,
    );
    assert_eq!(bundle_linter.lint(Vec::new()), Vec::new());

    let _pool_variants = (
        LinterPool::Workers(Workers(NonZeroUsize::MIN)),
        LinterPool::Host,
        LinterPool::Unavailable(CatalogText::from("unavailable")),
    );
    let _cache_variants = (
        LinterCache::Memory,
        LinterCache::At(PathBuf::from("cache").into()),
    );
    let _reading_variants = (
        RelationReading::Reads,
        RelationReading::DoesNotRead {
            reason: CatalogText::from("not-applicable"),
        },
    );
}
