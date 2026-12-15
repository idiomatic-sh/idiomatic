//! Shared unit-test helpers and local collaborator fixtures for `ryo_plan`.

use crate::lower::service::{LowerEnv, LowerParts, LowerService};
use crate::lower::types::{
    BaseAlias, BindingNumber, BindingSlice, GivenBase, PackPrograms, PackRule, RuleContext, RuleId,
    RuleRole, WorkerRule, WrittenText,
};
use crate::partition::service::PartitionService;
use crate::passes::service::PassesService;
use crate::typing::types::{ClosedWordSet, NativeEdges, TypedStep, TypingState};
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_operators::{
    CompareService, OperatorCall, OperatorCatalogService, RelationInput, RowsArguments,
    RuleOrdinal, StepScope,
};
use ryo_relations::description::types::ColumnDescription;
use ryo_relations::{
    CatalogService, DescriptionService, TermsService,
    catalog::interface::Catalog as _,
    catalog::types::{NameRef, RelationLookup, RowScope, TreeReading},
    description::interface::Description as _,
    description::types::{
        HostedRelation, KindVocabularies, KindVocabulary, KindWord, LanguageName, RelationName,
    },
    terms::interface::Terms as _,
    terms::types::Vocabulary,
};
use ryo_ryoql::check::service::observation_binding_name_text;
use ryo_ryoql::ryo_ql_syntax::service::{
    query_module_catalog_try_new, query_module_source_try_new, with_modules, written_literal_text,
    written_relation_text,
};
use ryo_ryoql::{
    ArgumentValue, BoundObservationInput, Check as _, CheckEnv, CheckService, CheckedQuery,
    Expression, Joining, NamedRelationSchema, Parse as _, ParseService, ParsedModules,
    QueryRequest, QuerySourceId, QueryText, QueryView, RuleProgram, RuleText, RyoQlSyntaxEnv,
    RyoQlSyntaxService, SourceReference,
};
use ryo_table::table::types::{ColumnName, Count};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Normalization point expected by callers of the canonical service.
pub(crate) const NORMALIZE_SELECT: &str =
    "ryo_plan::lower::concepts::canonical::service::normalize_select";

/// Standard test environment using real lower-layer services and `Off` instrumentation.
pub(crate) struct TestEnv {
    /// Source of relation descriptions.
    pub(crate) catalog: CatalogService,
    /// Operators available for logical merging.
    pub(crate) operators: OperatorCatalogService<Off>,
    /// Recorder for merge and normalization.
    pub(crate) instruments: Off,
}

impl LowerEnv for TestEnv {
    type Expand = FixtureExpansion<Off>;
    type KindCheck = crate::KindCheckService<CatalogService, CompareService<Off>, Off>;
    type Typing = crate::TypingService<
        CatalogService,
        DescriptionService,
        TermsService,
        crate::factory::QuerySessions<Off>,
    >;
    type Passes = PassesService<Off>;
    type Partition = PartitionService<Off>;
    type Instruments = Off;
}

impl crate::lower::interface::MergeSessionsServicePort for TestEnv {
    fn merge(&self) -> impl crate::lower::interface::MergeServicePort {
        let normalization = crate::factory::new(&self.instruments).canonical();
        crate::factory::new((
            &self.catalog,
            &self.operators,
            &self.instruments,
            normalization,
        ))
        .merge()
    }
}

/// Recording test environment wiring [`TestEventLog`] through `LowerService`, `PassesService`, and `PartitionService`.
pub(crate) struct RecordingEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<Off>,
    /// Recorder for merge and normalization.
    instruments: TestEventLog,
}

impl LowerEnv for RecordingEnv {
    type Expand = FixtureExpansion<TestEventLog>;
    type KindCheck = crate::KindCheckService<CatalogService, CompareService<Off>, TestEventLog>;
    type Typing = crate::TypingService<
        CatalogService,
        DescriptionService,
        TermsService,
        crate::factory::QuerySessions<TestEventLog>,
    >;
    type Passes = PassesService<TestEventLog>;
    type Partition = PartitionService<TestEventLog>;
    type Instruments = TestEventLog;
}

impl crate::lower::interface::MergeSessionsServicePort for RecordingEnv {
    fn merge(&self) -> impl crate::lower::interface::MergeServicePort {
        let normalization = crate::factory::new(&self.instruments).canonical();
        crate::factory::new((
            &self.catalog,
            &self.operators,
            &self.instruments,
            normalization,
        ))
        .merge()
    }
}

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
    crate::factory::new(LowerParts {
        sessions: TestEnv {
            catalog: CatalogService,
            operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            instruments: Off,
        },
        expand: expansion(
            CatalogService,
            OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            Off,
        ),
        kind_check: crate::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            Off,
        ),
        typing: crate::factory::new((
            CatalogService,
            DescriptionService,
            TermsService,
            crate::factory::QuerySessions(Off),
        ))
        .typing(),
        passes: PassesService::new(Off),
        partition: PartitionService::new(Off),
        instruments: Off,
    })
    .lower()
}

/// Build a [`LowerService`] recording all plan events into `log`.
pub(crate) fn recording_lower_service(log: TestEventLog) -> LowerService<RecordingEnv> {
    crate::factory::new(LowerParts {
        sessions: RecordingEnv {
            catalog: CatalogService,
            operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            instruments: log.clone(),
        },
        expand: expansion(
            CatalogService,
            OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            log.clone(),
        ),
        kind_check: crate::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            log.clone(),
        ),
        typing: crate::factory::new((
            CatalogService,
            DescriptionService,
            TermsService,
            crate::factory::QuerySessions(log.clone()),
        ))
        .typing(),
        passes: PassesService::new(log.clone()),
        partition: PartitionService::new(log.clone()),
        instruments: log,
    })
    .lower()
}

/// Collect every relation name referenced anywhere in `query`.
fn query_relation_names(query: &CheckedQuery) -> Vec<NameRef<'_>> {
    let mut names = Vec::new();
    for step in &query.linked.steps {
        match &step.expression {
            Expression::Select(select) => {
                if let SourceReference::Relation(rel) = &select.from.reference {
                    names.push(NameRef::from(<&str>::from(written_relation_text(rel))));
                }
                if let Joining::Joined(join) = &select.join
                    && let SourceReference::Relation(rel) = &join.source.reference
                {
                    names.push(NameRef::from(<&str>::from(written_relation_text(rel))));
                }
            }
            Expression::Call(call) => {
                for arg in &call.arguments {
                    if let ArgumentValue::Text(rel) = &arg.value {
                        names.push(NameRef::from(<&str>::from(written_literal_text(rel))));
                    }
                }
            }
        }
    }
    for contract in &query.linked.fragment_contracts {
        for input in &contract.inputs {
            if let ArgumentValue::Text(rel) = &input.value {
                names.push(NameRef::from(<&str>::from(written_literal_text(rel))));
            }
        }
    }
    for obs in &query.observations {
        names.push(NameRef::from(<&str>::from(observation_binding_name_text(
            &obs.name,
        ))));
    }
    names
}

/// Build a pre-resolved [`TypingState`] backed by the built-in catalog, descriptions, and terms.
pub(crate) fn typing_state(query: &CheckedQuery) -> TypingState<'_> {
    let mut steps = Vec::with_capacity(query.hosted.len() + query.linked.steps.len());
    for host in &query.hosted {
        let fields = host
            .columns
            .iter()
            .map(|col| ColumnDescription {
                name: ColumnName::from(col.name.as_ref().to_owned()),
                kind: CatalogService.host_cell_kind(col.kind),
                words: Vocabulary::Open,
            })
            .collect();
        steps.push(TypedStep {
            name: None,
            fields,
            scope: StepScope::CrossFile,
            native_edges: NativeEdges::Other,
        });
    }
    let mut catalog_steps = HashMap::new();
    let mut closed_words = HashMap::new();
    for name in query_relation_names(query) {
        let key = RelationName::from(<&str>::from(name).to_owned());
        if catalog_steps.contains_key(&key) {
            continue;
        }
        let RelationLookup::Found(rel) = CatalogService.relation_named(name) else {
            continue;
        };
        let fields: Vec<ColumnDescription> = CatalogService
            .columns(rel)
            .iter()
            .map(|&col| {
                let col_name: &str = CatalogService.column_name(col).into();
                let words = DescriptionService.vocabulary_of(col);
                if let Vocabulary::Closed(block) = words {
                    let _entry = closed_words.entry(block).or_insert_with(|| ClosedWordSet {
                        owner: TermsService.owner_of(block),
                        words: TermsService.words_of(block),
                    });
                }
                ColumnDescription {
                    name: ColumnName::from(col_name.to_owned()),
                    kind: CatalogService.kind(col),
                    words,
                }
            })
            .collect();
        let scope = match CatalogService.scope_of(rel) {
            RowScope::File => StepScope::PerFile,
            RowScope::Project => StepScope::CrossFile,
        };
        let native_edges = if CatalogService.tree_reading(rel) == TreeReading::Edges {
            NativeEdges::Native
        } else {
            NativeEdges::Other
        };
        let _prev = catalog_steps.insert(
            key,
            TypedStep {
                name: None,
                fields,
                scope,
                native_edges,
            },
        );
    }
    TypingState {
        query,
        catalog_steps,
        closed_words,
        steps,
        span: query.linked.emit.span,
    }
}

/// Parse one RyoQL rule document.
pub(crate) fn parse_rule(source: &str) -> RuleProgram {
    let parser = ParseService::new(
        RyoQlSyntaxService::<TestSyntaxEnv>::new(grammar(), Off),
        Off,
    );
    let rule_text = RuleText::Written(QueryText::from(source.to_owned()));
    parser
        .rules(&[&rule_text])
        .into_iter()
        .next()
        .expect("one parsed rule")
}

/// Parse a slice of `(module_id, source)` fragment documents.
pub(crate) fn parse_modules(modules: &[(&str, &str)]) -> ParsedModules {
    let parser = ParseService::new(
        RyoQlSyntaxService::<TestSyntaxEnv>::new(grammar(), Off),
        Off,
    );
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

// Unit tests, contracts and replays mirror this wiring so each target selects its recorder.
/// Structured argument parser selected for these fixtures.
type FixtureParsers<I> = crate::ParsersService<crate::ArgumentsService<I>, I>;

/// Operator builders sharing the fixture's recorder.
type FixtureCalls<I> = crate::OperatorsService<
    crate::ArgumentsService<I>,
    FixtureParsers<I>,
    crate::TextOpsService<crate::ArgumentsService<I>, FixtureParsers<I>, I>,
    I,
>;

/// Plan expansion selected for these fixtures.
type FixtureExpansion<I> = crate::ExpansionService<
    CatalogService,
    OperatorCatalogService<Off>,
    crate::ArgumentsService<I>,
    FixtureCalls<I>,
    I,
>;

/// Wire the row parser and text builder to the same argument policy.
pub(crate) fn operator_calls<I>(arguments: crate::ArgumentsService<I>, kit: I) -> FixtureCalls<I>
where
    I: Instruments,
{
    let parsers = crate::ParsersService::new(arguments.clone(), kit.clone());
    let text = crate::TextOpsService::new(arguments.clone(), parsers.clone(), kit.clone());
    crate::OperatorsService::new(arguments, parsers, text, kit)
}

/// Build the fixture expander with the selected instruments.
pub(crate) fn expansion<I>(
    catalog: CatalogService,
    operators: OperatorCatalogService<Off>,
    kit: I,
) -> FixtureExpansion<I>
where
    I: Instruments,
{
    let arguments = crate::ArgumentsService::new(kit.clone());
    let calls = operator_calls(arguments.clone(), kit.clone());
    crate::ExpansionService::new(catalog, operators, arguments, calls, kit)
}
