//! Shared unit-test helpers and local collaborator fixtures for `ryo_plan`.
use crate::lower::types::BaseAlias;
use crate::lower::types::BindingNumber;
use crate::lower::types::BindingSlice;
use crate::lower::types::GivenBase;
use crate::lower::types::WorkerRule;
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::RowsArguments;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::RelationInput;
use ryo_ryoql::ryo_ql_syntax::{
    schema::{QueryBundle, QueryModuleCatalog, QueryModuleSource, RyoQlQuery},
    types::QueryModuleText,
};

use ryo_relations::description::types::HostedRelation;
use ryo_relations::description::types::KindVocabularies;
use ryo_relations::description::types::KindVocabulary;
use ryo_relations::description::types::KindWord;
use ryo_relations::description::types::LanguageName;
use ryo_ryoql::check::interface::CheckServicePort as _;
use ryo_ryoql::check::types::BoundObservationInput;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_ryoql::check::types::NamedRelationSchema;
use ryo_ryoql::check::types::QueryRequest;
use ryo_table::table::types::Count;
use std::sync::{Arc, Mutex};

/// Normalization point expected by callers of the canonical service.
pub(crate) const NORMALIZE_SELECT: &str =
    "ryo_plan::lower::concepts::canonical::service::normalize_select";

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
    let checker = crate::cases_test::graph::checker(Off);
    let catalog = QueryModuleCatalog::try_from(
        modules
            .iter()
            .map(|&(id, src)| {
                QueryModuleSource::try_from(QueryModuleText {
                    id: id.into(),
                    text: src.into(),
                })
                .expect("valid fixture module")
            })
            .collect::<Vec<_>>(),
    )
    .expect("distinct fixture module ids");
    checker
        .check(QueryRequest {
            text: RyoQlQuery::try_from(QueryBundle {
                id: "test-query".into(),
                text: source.into(),
                catalog: &catalog,
            })
            .expect("valid root"),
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
                Some(args.as_ref())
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
            grammar: Vec::new(),
            roots: Vec::new(),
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
            grammar: Vec::new(),
            roots: Vec::new(),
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
