//! Shared unit-test helpers and local collaborator fixtures for `ryo_plan`.

use crate::lower::types::{BaseAlias, BindingNumber, BindingSlice, GivenBase, WorkerRule};
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_operators::{
    OperatorCall, OperatorCatalogService, RelationInput, RowsArguments, RuleOrdinal,
};
use ryo_relations::{
    CatalogService,
    description::types::{
        HostedRelation, KindVocabularies, KindVocabulary, KindWord, LanguageName,
    },
};
use ryo_ryoql::ryo_ql_syntax::service::{
    query_module_catalog_try_new, query_module_source_try_new, with_modules,
};
use ryo_ryoql::{
    BoundObservationInput, Check as _, CheckEnv, CheckService, CheckedQuery, NamedRelationSchema,
    QueryRequest, RyoQlSyntaxEnv, RyoQlSyntaxService,
};
use ryo_table::table::types::Count;
use std::sync::{Arc, Mutex};

/// Normalization point expected by callers of the canonical service.
pub(crate) const NORMALIZE_SELECT: &str =
    "ryo_plan::lower::concepts::canonical::service::normalize_select";

/// Syntax environment for `ryo_ryoql::RyoQlSyntaxService` in unit tests.
pub(crate) struct TestSyntaxEnv;

impl RyoQlSyntaxEnv for TestSyntaxEnv {
    type Documents = ryo_ryoql::ProgramTextService<
        ryo_ryoql::ProgramLineService<
            ryo_ryoql::QuerySyntaxService<
                ryo_ryoql::QueryTokensService<Self::Instruments>,
                Self::Instruments,
            >,
            ryo_ryoql::QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ryo_ryoql::ProgramIdentityService<Self::Instruments>,
        Self::Instruments,
    >;
    type Instruments = Off;
}

/// Check environment for `ryo_ryoql::CheckService` in unit tests.
pub(crate) struct TestCheckEnv;

impl CheckEnv for TestCheckEnv {
    type Syntax = RyoQlSyntaxService<TestSyntaxEnv>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<Off>;
    type Instruments = Off;
    type Conditions = ryo_ryoql::ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ryo_ryoql::ObservationInputsService<Self::Instruments>;
    type Validation =
        ryo_ryoql::ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
}

/// Recorded instrumentation event for unit tests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LogEvent {
    /// Entered a measuring point.
    Enter(String),
    /// Left a measuring point with counts.
    Leave {
        /// Point name.
        point: String,
        /// Count entries.
        counts: Vec<(String, u64)>,
    },
    /// Emitted a decision outcome.
    Outcome {
        /// Point name.
        point: String,
        /// Outcome text.
        outcome: String,
    },
}

/// Local [`Instruments`] recorder for unit tests.
#[derive(Clone, Debug, Default)]
pub(crate) struct TestEventLog {
    /// Recorded events and token table.
    inner: Arc<Mutex<(Vec<LogEvent>, Vec<String>)>>,
}

// A recorder is identified by its event sink. Two fresh logs remain distinct
// even when both are empty, while a cloned handle denotes the same recorder.
impl PartialEq for TestEventLog {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }
}
impl Eq for TestEventLog {}

impl TestEventLog {
    /// Snapshot all recorded events.
    pub(crate) fn events(&self) -> Vec<LogEvent> {
        self.inner.lock().expect("lock").0.clone()
    }
}

impl Instruments for TestEventLog {
    type Start = usize;

    fn enter(&self, point: PointName) -> Self::Start {
        let mut guard = self.inner.lock().expect("lock");
        let name = <&'static str>::from(point).to_owned();
        let token = guard.1.len();
        guard.1.push(name.clone());
        guard.0.push(LogEvent::Enter(name));
        token
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        let mut guard = self.inner.lock().expect("lock");
        let point = guard.1[start].clone();
        let pairs = counts
            .iter()
            .map(|item| {
                (
                    <&'static str>::from(item.name).to_owned(),
                    u64::from(item.value),
                )
            })
            .collect();
        guard.0.push(LogEvent::Leave {
            point,
            counts: pairs,
        });
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        let mut guard = self.inner.lock().expect("lock");
        guard.0.push(LogEvent::Outcome {
            point: <&'static str>::from(point).to_owned(),
            outcome: <&'static str>::from(outcome).to_owned(),
        });
    }
}

/// Run `ryo_ryoql::CheckService::check` over a query string with optional modules, named, hosted, and observation bindings.
pub(crate) fn check_query_with(
    source: &str,
    modules: &[(&str, &str)],
    named: Vec<NamedRelationSchema>,
    hosted: Vec<HostedRelation>,
    observations: Vec<BoundObservationInput>,
) -> CheckedQuery {
    let checker = CheckService::<TestCheckEnv>::new(
        RyoQlSyntaxService::<TestSyntaxEnv>::new(grammar(), Off),
        CatalogService,
        OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
        ryo_ryoql::ConditionSitesService::new(Off),
        ryo_ryoql::ObservationInputsService::new(Off),
        ryo_ryoql::ValidationService::new(
            CatalogService,
            OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            Off,
        ),
        Off,
    );
    let catalog = query_module_catalog_try_new(modules.iter().map(|&(id, src)| {
        query_module_source_try_new(id.into(), src.into()).expect("valid fixture module")
    }))
    .expect("distinct fixture module ids");
    checker
        .check(QueryRequest {
            text: with_modules("test-query".into(), source.into(), &catalog).expect("valid root"),
            named,
            hosted,
            observations,
        })
        .expect("query passes front-end check")
}

/// Run `ryo_ryoql::CheckService::check` with empty modules and context.
pub(crate) fn check_query(source: &str) -> CheckedQuery {
    check_query_with(source, &[], Vec::new(), Vec::new(), Vec::new())
}

/// Standard single-step test query selecting `alpha-root` nodes from `syntax-tree`.
pub(crate) const ALPHA_ROOT_QUERY: &str = "let n = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";\nemit n subject \"file\" key(\"span\");";

/// Compare two observed event sequences against an independent oracle.
pub(crate) fn check_events(actual: &[LogEvent], expected: &[LogEvent]) {
    assert_eq!(actual, expected);
}

/// Count how many times `point` was entered in `events`.
pub(crate) fn count_enters(events: &[LogEvent], point: &str) -> usize {
    events
        .iter()
        .filter(|event| matches!(event, LogEvent::Enter(name) if name == point))
        .count()
}

/// Count how many times `point` was left in `events`.
pub(crate) fn count_leaves(events: &[LogEvent], point: &str) -> usize {
    events
        .iter()
        .filter(|event| matches!(event, LogEvent::Leave { point: name, .. } if name == point))
        .count()
}

/// Build a [`WorkerRule`] for unit tests.
pub(crate) fn worker_rule(
    binding: usize,
    rule: u32,
    given: Option<(RelationInput, u32)>,
    slice: BindingSlice,
) -> WorkerRule {
    WorkerRule {
        binding: BindingNumber(Count::from(binding)),
        rule: RuleOrdinal::from(rule),
        given: given
            .map(|(relation, alias)| GivenBase {
                relation,
                alias: BaseAlias::from(alias),
            })
            .into_iter()
            .collect(),
        slice,
    }
}

/// Borrow the first [`RowsArguments`] call in `steps`.
pub(crate) fn find_rows(steps: &[OperatorCall]) -> &RowsArguments {
    steps
        .iter()
        .find_map(|call| {
            if let OperatorCall::Rows(args) = call {
                Some(ryo_operators::operator_catalog::service::arguments(args))
            } else {
                None
            }
        })
        .expect("rows")
}

/// Build neutral two-language kind vocabularies (`alpha` and `beta`) with zero real language names.
pub(crate) fn sample_kinds() -> KindVocabularies {
    KindVocabularies(vec![
        KindVocabulary {
            language: LanguageName::from(String::from("alpha")),
            kinds: vec![
                KindWord::from(String::from("alpha-root")),
                KindWord::from(String::from("alpha-item")),
                KindWord::from(String::from("alpha-call")),
                KindWord::from(String::from("item-def")),
            ],
            fields: Vec::new(),
            fixed: Vec::new(),
        },
        KindVocabulary {
            language: LanguageName::from(String::from("beta")),
            kinds: vec![
                KindWord::from(String::from("beta-root")),
                KindWord::from(String::from("beta-row")),
                KindWord::from(String::from("beta-call")),
            ],
            fields: Vec::new(),
            fixed: Vec::new(),
        },
    ])
}

/// Wire the grammar for this fixture.
pub(crate) const fn grammar() -> <TestSyntaxEnv as RyoQlSyntaxEnv>::Documents {
    ryo_ryoql::ProgramTextService::new(
        ryo_ryoql::ProgramLineService::new(
            ryo_ryoql::QuerySyntaxService::new(ryo_ryoql::QueryTokensService::new(Off), Off),
            ryo_ryoql::QueryTokensService::new(Off),
            Off,
        ),
        ryo_ryoql::ProgramIdentityService::new(Off),
        Off,
    )
}
