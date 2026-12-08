//! Shared unit-test helpers and local collaborator fixtures for `ryo_plan`.

use crate::lower::service::{LowerEnv, LowerService};
use crate::lower::types::{
    BaseAlias, BindingNumber, BindingSlice, GivenBase, PackPrograms, PackRule, RuleContext, RuleId,
    RuleRole, WorkerRule, WrittenText,
};
use crate::partition::service::PartitionService;
use crate::passes::service::PassesService;
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_operators::{
    CompareService, OperatorCall, OperatorCatalogService, RelationInput, RowsArguments, RuleOrdinal,
};
use ryo_relations::{
    CatalogService, DescriptionService, HostedRelation, KindVocabularies, KindVocabulary, KindWord,
    LanguageName, TermsService,
};
use ryo_ryoql::syntax::service::{
    query_module_catalog_try_new, query_module_source_try_new, with_modules,
};
use ryo_ryoql::{
    BoundObservationInput, Check as _, CheckEnv, CheckService, CheckedQuery, NamedRelationSchema,
    Parse as _, ParseService, ParsedModules, QueryRequest, QuerySourceId, QueryText, QueryView,
    RuleProgram, RuleText, SyntaxEnv, SyntaxService,
};
use ryo_table::Count;
use std::sync::{Arc, Mutex};

/// Standard test environment using real lower-layer services and `Off` instrumentation.
pub(crate) struct TestEnv;

impl LowerEnv for TestEnv {
    type Compare = CompareService<Off>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<Off>;
    type Passes = PassesService<Off>;
    type Partition = PartitionService<Off>;
    type Instruments = Off;
}

/// Recording test environment wiring [`TestEventLog`] through `LowerService`, `PassesService`, and `PartitionService`.
pub(crate) struct RecordingEnv;

impl LowerEnv for RecordingEnv {
    type Compare = CompareService<Off>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<Off>;
    type Passes = PassesService<TestEventLog>;
    type Partition = PartitionService<TestEventLog>;
    type Instruments = TestEventLog;
}

/// Syntax environment for `ryo_ryoql::SyntaxService` in unit tests.
pub(crate) struct TestSyntaxEnv;

impl SyntaxEnv for TestSyntaxEnv {
    type Instruments = Off;
}

/// Check environment for `ryo_ryoql::CheckService` in unit tests.
pub(crate) struct TestCheckEnv;

impl CheckEnv for TestCheckEnv {
    type Syntax = SyntaxService<TestSyntaxEnv>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<Off>;
    type Instruments = Off;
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

/// Build a [`LowerService`] with real lower-layer services and `Off` instrumentation.
pub(crate) fn lower_service() -> LowerService<TestEnv> {
    LowerService::new(
        CompareService::new(Off),
        CatalogService,
        DescriptionService,
        TermsService,
        OperatorCatalogService::new(Off),
        PassesService::new(Off),
        PartitionService::new(Off),
        Off,
    )
}

/// Build a [`LowerService`] recording all plan events into `log`.
pub(crate) fn recording_lower_service(log: TestEventLog) -> LowerService<RecordingEnv> {
    LowerService::new(
        CompareService::new(Off),
        CatalogService,
        DescriptionService,
        TermsService,
        OperatorCatalogService::new(Off),
        PassesService::new(log.clone()),
        PartitionService::new(log.clone()),
        log,
    )
}

/// Parse one RyoQL rule document.
pub(crate) fn parse_rule(source: &str) -> RuleProgram {
    let parser = ParseService::new(SyntaxService::<TestSyntaxEnv>::new(Off), Off);
    let rule_text = RuleText::Written(QueryText::from(source.to_owned()));
    parser
        .rules(&[&rule_text])
        .into_iter()
        .next()
        .expect("one parsed rule")
}

/// Parse a slice of `(module_id, source)` fragment documents.
pub(crate) fn parse_modules(modules: &[(&str, &str)]) -> ParsedModules {
    let parser = ParseService::new(SyntaxService::<TestSyntaxEnv>::new(Off), Off);
    let catalog = query_module_catalog_try_new(modules.iter().map(|&(id, src)| {
        query_module_source_try_new(id.into(), src.into()).expect("valid fixture module")
    }))
    .expect("distinct fixture module ids");
    parser.modules(&catalog).expect("parsed fixture modules")
}

/// Build a `PackRule` with default context and `Emits` role.
pub(crate) fn pack_rule(ordinal: u32, id: &str, source: &str) -> PackRule {
    PackRule {
        rule: RuleId::try_from(WrittenText::from(id.to_owned())).expect("valid rule id"),
        source: QuerySourceId::from(QueryView::from(id)),
        program: parse_rule(source),
        role: RuleRole::Emits,
        ordinal: RuleOrdinal::from(ordinal),
        context: RuleContext::default(),
    }
}

/// Build a single-rule pack with no fragments.
pub(crate) fn single_pack(id: &str, source: &str) -> PackPrograms {
    PackPrograms {
        rules: vec![pack_rule(0, id, source)],
        fragments: parse_modules(&[]),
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
        SyntaxService::<TestSyntaxEnv>::new(Off),
        CatalogService,
        OperatorCatalogService::new(Off),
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
