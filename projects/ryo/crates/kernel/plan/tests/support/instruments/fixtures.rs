//! Local collaborator fixtures for `ryo_plan` instrumentation contract tests.

use crate::recorder::EventLog;
use instrumentation::{Instruments, Off};
use ryo_operators::{CompareService, OperatorCatalogService, RuleOrdinal, StepNumber};
use ryo_plan::lower::service::LowerEnv;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{
    LowerParts, LowerService,
    lower::types::{
        BindingNumber, BindingSlice, PackPrograms, PackRule, RuleContext, RuleId, RuleRole,
        WorkerRule, WrittenText,
    },
};
use ryo_relations::{
    CatalogService, DescriptionService, TermsService,
    description::types::{KindVocabularies, KindVocabulary, KindWord, LanguageName},
};
use ryo_ryoql::parse::interface::ParseServicePort as _;
use ryo_ryoql::ryo_ql_syntax::service::{
    query_module_catalog_try_new, query_module_source_try_new, with_modules,
};
use ryo_ryoql::{
    Check as _, CheckEnv, CheckService, CheckedQuery, QueryRequest, QuerySourceId, QueryText,
    QueryView, RuleProgram, RuleText, RyoQlSyntaxEnv, RyoQlSyntaxService,
};
use ryo_table::table::types::Count;

/// Environment wiring real domain services with [`EventLog`] for contract verification.
pub(crate) struct PlanEnv<S>(S);

/// Selected by the external caller for this fixture's graph.
pub(crate) trait MergeSessions: Send + Sync {
    fn session(&self) -> impl ryo_plan::lower::interface::MergeServicePort;
}

/// Use the planner's standard services with caller-selected recorders.
pub(crate) struct StandardMerge<M, N> {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<Off>,
    /// Recorder for merge.
    instruments: M,
    /// Recorder for normalization.
    normalization: N,
}

impl<S: MergeSessions> LowerEnv for PlanEnv<S> {
    type Expand = FixtureExpansion<EventLog>;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<Off>, EventLog>;
    type Typing = ryo_plan::TypingService<
        CatalogService,
        DescriptionService,
        TermsService,
        ryo_plan::factory::QuerySessions<EventLog>,
    >;
    type Passes = PassesService<EventLog>;
    type Partition = PartitionService<EventLog>;
    type Instruments = EventLog;
}

impl<S: MergeSessions> ryo_plan::lower::interface::MergeSessionsServicePort for PlanEnv<S> {
    fn merge(&self) -> impl ryo_plan::lower::interface::MergeServicePort {
        self.0.session()
    }
}

impl<M: Instruments, N: Instruments> MergeSessions for StandardMerge<M, N> {
    fn session(&self) -> impl ryo_plan::lower::interface::MergeServicePort {
        let normalization = ryo_plan::factory::new(&self.normalization).canonical();
        ryo_plan::factory::new((
            &self.catalog,
            &self.operators,
            &self.instruments,
            normalization,
        ))
        .merge()
    }
}

/// Environment wiring `ryo_ryoql::RyoQlSyntaxService` for fixture parsing.
struct FixtureSyntaxEnv;

impl RyoQlSyntaxEnv for FixtureSyntaxEnv {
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

/// Environment wiring `ryo_ryoql::CheckService` for fixture checking.
struct RyoqlCheckEnv;

impl CheckEnv for RyoqlCheckEnv {
    type Syntax = RyoQlSyntaxService<FixtureSyntaxEnv>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<Off>;
    type Instruments = Off;
    type Conditions = ryo_ryoql::ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ryo_ryoql::ObservationInputsService<Self::Instruments>;
    type Validation =
        ryo_ryoql::ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
}

/// Bind the built-in graph to separate merge and normalization recorders.
pub(crate) fn standard_merge<M, N>(merge: M, normalization: N) -> StandardMerge<M, N>
where
    M: Instruments,
    N: Instruments,
{
    StandardMerge {
        catalog: CatalogService,
        operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
        instruments: merge,
        normalization,
    }
}

/// Construct a recording [`LowerService`] with the selected merge provider.
pub(crate) fn plan_service<S>(log: EventLog, sessions: S) -> LowerService<PlanEnv<S>>
where
    S: MergeSessions,
{
    ryo_plan::factory::new(LowerParts {
        sessions: PlanEnv(sessions),
        expand: expansion(
            CatalogService,
            OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            log.clone(),
        ),
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            log.clone(),
        ),
        typing: ryo_plan::factory::new((
            CatalogService,
            DescriptionService,
            TermsService,
            ryo_plan::factory::QuerySessions(log.clone()),
        ))
        .typing(),
        passes: PassesService::new(log.clone()),
        partition: PartitionService::new(log.clone()),
        instruments: log,
    })
    .lower()
}

/// Build neutral syntax kind vocabularies containing `alpha_node`.
pub(crate) fn alpha_kinds() -> KindVocabularies {
    KindVocabularies(vec![KindVocabulary {
        language: LanguageName::from(String::from("alpha")),
        kinds: vec![KindWord::from(String::from("alpha_node"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    }])
}

/// Build a two-rule pack containing one accepted rule and one unknown-kind refused rule.
pub(crate) fn mixed_pack(valid_rule: &str, bad_kind_rule: &str) -> PackPrograms {
    let fragment = query_module_source_try_new(
        "shared/filter".into(),
        "input nodes: relation<id: node, kind: symbol, file: file, span: span>;
param wanted: string;
output relation<id: node, file: file, span: span>;
let hits = select d.id, d.file, d.span from nodes as d where d.kind = $wanted;
return hits;
"
        .into(),
    )
    .expect("filter module");
    let catalog = query_module_catalog_try_new([fragment]).expect("filter catalog");
    let modules = ryo_ryoql::factory::new(
        RyoQlSyntaxService::<FixtureSyntaxEnv>::new(grammar(), Off),
        Off,
    )
    .modules(&catalog)
    .expect("parsed filter module");
    PackPrograms {
        rules: vec![
            PackRule {
                rule: RuleId::try_from(WrittenText::from(String::from("rule-ok")))
                    .expect("rule id"),
                source: QuerySourceId::from(QueryView::from("rule-ok")),
                program: parse_rule(valid_rule),
                role: RuleRole::Emits,
                ordinal: RuleOrdinal::from(0_u32),
                context: RuleContext::default(),
            },
            PackRule {
                rule: RuleId::try_from(WrittenText::from(String::from("rule-bad")))
                    .expect("rule id"),
                source: QuerySourceId::from(QueryView::from("rule-bad")),
                program: parse_rule(bad_kind_rule),
                role: RuleRole::Emits,
                ordinal: RuleOrdinal::from(1_u32),
                context: RuleContext::default(),
            },
        ],
        fragments: modules,
    }
}

/// Build a single ordinary [`WorkerRule`] binding for rule ordinal 0.
pub(crate) fn first_worker_rule() -> Vec<WorkerRule> {
    vec![WorkerRule {
        binding: BindingNumber(Count::from(0_usize)),
        rule: RuleOrdinal::from(0_u32),
        given: Vec::new(),
        slice: BindingSlice::Ordinary,
    }]
}

/// Return binding 0 and step 0 coordinates for slot lookup verification.
pub(crate) fn first_binding_and_step() -> (BindingNumber, StepNumber) {
    (
        BindingNumber(Count::from(0_usize)),
        StepNumber::from(0_usize),
    )
}

/// Parse one rule string through `ryo_ryoql::factory::new`.
fn parse_rule(source: &str) -> RuleProgram {
    let parser = ryo_ryoql::factory::new(
        RyoQlSyntaxService::<FixtureSyntaxEnv>::new(grammar(), Off),
        Off,
    );
    let rule_text = RuleText::Written(QueryText::from(source.to_owned()));
    parser
        .rules(&[&rule_text])
        .into_iter()
        .next()
        .expect("one parsed rule")
}

/// Front-end check one query string through `ryo_ryoql::CheckService`.
pub(crate) fn check_query(source: &str) -> CheckedQuery {
    let checker = CheckService::<RyoqlCheckEnv>::new(
        RyoQlSyntaxService::<FixtureSyntaxEnv>::new(grammar(), Off),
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
    let modules = query_module_catalog_try_new([]).expect("empty module catalog");
    checker
        .check(QueryRequest {
            text: with_modules("contract".into(), source.into(), &modules).expect("query text"),
            named: Vec::new(),
            hosted: Vec::new(),
            observations: Vec::new(),
        })
        .expect("contract query checks")
}

/// Wire the grammar for this fixture.
const fn grammar() -> <FixtureSyntaxEnv as RyoQlSyntaxEnv>::Documents {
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
type FixtureParsers<I> = ryo_plan::ParsersService<ryo_plan::ArgumentsService<I>, I>;

/// Operator builders sharing the fixture's recorder.
type FixtureCalls<I> = ryo_plan::OperatorsService<
    ryo_plan::ArgumentsService<I>,
    FixtureParsers<I>,
    ryo_plan::TextOpsService<ryo_plan::ArgumentsService<I>, FixtureParsers<I>, I>,
    I,
>;

/// Plan expansion selected for these fixtures.
type FixtureExpansion<I> = ryo_plan::ExpansionService<
    CatalogService,
    OperatorCatalogService<Off>,
    ryo_plan::ArgumentsService<I>,
    FixtureCalls<I>,
    I,
>;

/// Wire the row parser and text builder to the same argument policy.
fn operator_calls<I>(arguments: ryo_plan::ArgumentsService<I>, kit: I) -> FixtureCalls<I>
where
    I: Instruments,
{
    let parsers = ryo_plan::ParsersService::new(arguments.clone(), kit.clone());
    let text = ryo_plan::TextOpsService::new(arguments.clone(), parsers.clone(), kit.clone());
    ryo_plan::OperatorsService::new(arguments, parsers, text, kit)
}

/// Build the fixture expander with the selected instruments.
fn expansion<I>(
    catalog: CatalogService,
    operators: OperatorCatalogService<Off>,
    kit: I,
) -> FixtureExpansion<I>
where
    I: Instruments,
{
    let arguments = ryo_plan::ArgumentsService::new(kit.clone());
    let calls = operator_calls(arguments.clone(), kit.clone());
    ryo_plan::ExpansionService::new(catalog, operators, arguments, calls, kit)
}
