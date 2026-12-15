//! Local collaborator fixtures for `ryo_plan` instrumentation contract tests.
use crate::recorder::EventLog;
use instrumentation::{Instruments, Off};
use ryo_operators::operator_catalog::service as operator_catalog;
use ryo_operators::{
    CompareService, FunctionItems, OperatorCall, OperatorCatalogService, OperatorItems, ProbeMark,
    RuleOrdinal, StepNumber,
};
use ryo_plan::KindCheckService;
use ryo_plan::arguments::interface::ArgumentsServicePort;
use ryo_plan::expansion::interface::ExpandRequest;
use ryo_plan::expansion::interface::ExpansionServicePort;
use ryo_plan::expansion::service as expansion_service;
use ryo_plan::expansion::types::Steps;
use ryo_plan::lower::interface::{LowerServicePort, MergeServicePort, MergeSessionsServicePort};
use ryo_plan::lower::types::{
    BindingNumber, BindingSlice, LowerParts, PackPrograms, PackRule, RuleContext, RuleId, RuleRole,
    WorkerRule, WrittenText,
};
use ryo_plan::operators::interface::OperatorsServicePort;
use ryo_plan::typing::interface::TypingServicePort;
use ryo_plan::typing_sessions::interface::TypingSessionsServicePort;
use ryo_relations::CatalogService;
use ryo_relations::description::types::{KindVocabularies, KindVocabulary, KindWord, LanguageName};
use ryo_ryoql::parse::interface::ParseServicePort as _;
use ryo_ryoql::ryo_ql_syntax::service as ryo_ql_syntax;
use ryo_ryoql::{
    Check as _, CheckEnv, CheckService, CheckedQuery, ConditionSitesService,
    ObservationInputsService, ProgramIdentityService, ProgramLineService, ProgramTextService,
    QueryRequest, QuerySourceId, QuerySyntaxService, QueryText, QueryTokensService, QueryView,
    RuleProgram, RuleText, RyoQlSyntaxEnv, RyoQlSyntaxService, ValidationService,
};
use ryo_table::table::types::Count;

/// Environment wiring real domain services with [`EventLog`] for contract verification.
pub(crate) struct PlanEnv<S>(S);

/// Selected by the external caller for this fixture's graph.
pub(crate) trait MergeSessions: Send + Sync {
    fn session(&self) -> impl MergeServicePort;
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

impl<S: MergeSessions> MergeSessionsServicePort for PlanEnv<S> {
    fn merge(&self) -> impl MergeServicePort {
        self.0.session()
    }
}

impl<M: Instruments, N: Instruments> MergeSessions for StandardMerge<M, N> {
    fn session(&self) -> impl MergeServicePort {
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
    type Documents = ProgramTextService<
        ProgramLineService<
            QuerySyntaxService<QueryTokensService<Self::Instruments>, Self::Instruments>,
            QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ProgramIdentityService<Self::Instruments>,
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
    type Conditions = ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ObservationInputsService<Self::Instruments>;
    type Validation = ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
}

/// Bind the built-in graph to separate merge and normalization recorders.
pub(crate) fn standard_merge<M, N>(merge: M, normalization: N) -> StandardMerge<M, N>
where
    M: Instruments,
    N: Instruments,
{
    StandardMerge {
        catalog: CatalogService,
        operators: OperatorCatalogService::new(OperatorItems::all(), Off),
        instruments: merge,
        normalization,
    }
}

/// Construct a recording lowerer with the selected merge provider.
pub(crate) fn plan_service<S>(log: EventLog, sessions: S) -> impl LowerServicePort
where
    S: MergeSessions,
{
    ryo_plan::factory::new(LowerParts {
        sessions: PlanEnv(sessions),
        expand: expansion(
            CatalogService,
            OperatorCatalogService::new(OperatorItems::all(), Off),
            log.clone(),
        ),
        kind_check: KindCheckService::new(
            CatalogService,
            CompareService::new(FunctionItems::all(), Off),
            log.clone(),
        ),
        typing: typing_checker(ryo_plan::factory::new(log.clone()).sessions()),
        passes: ryo_plan::factory::new(log.clone()).passes(),
        partition: ryo_plan::factory::new(log.clone()).partition(),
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
    let fragment = ryo_ql_syntax::query_module_source_try_new(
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
    let catalog = ryo_ql_syntax::query_module_catalog_try_new([fragment]).expect("filter catalog");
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
        OperatorCatalogService::new(OperatorItems::all(), Off),
        ConditionSitesService::new(Off),
        ObservationInputsService::new(Off),
        ValidationService::new(
            CatalogService,
            OperatorCatalogService::new(OperatorItems::all(), Off),
            Off,
        ),
        Off,
    );
    let modules = ryo_ql_syntax::query_module_catalog_try_new([]).expect("empty module catalog");
    checker
        .check(QueryRequest {
            text: ryo_ql_syntax::with_modules("contract".into(), source.into(), &modules)
                .expect("query text"),
            named: Vec::new(),
            hosted: Vec::new(),
            observations: Vec::new(),
        })
        .expect("contract query checks")
}

/// Wire the grammar for this fixture.
const fn grammar() -> <FixtureSyntaxEnv as RyoQlSyntaxEnv>::Documents {
    ProgramTextService::new(
        ProgramLineService::new(
            QuerySyntaxService::new(QueryTokensService::new(Off), Off),
            QueryTokensService::new(Off),
            Off,
        ),
        ProgramIdentityService::new(Off),
        Off,
    )
}

// Unit tests, contracts and replays mirror this wiring so each target selects its recorder.

/// Wire the row parser and text builder to the same argument policy.
fn operator_calls<I>(
    arguments: impl ArgumentsServicePort + Clone,
    kit: I,
) -> impl OperatorsServicePort
where
    I: Instruments,
{
    let parsers = ryo_plan::factory::new((arguments.clone(), kit.clone())).parsers();
    let text = ryo_plan::factory::new((arguments.clone(), parsers.clone(), kit.clone())).text_ops();
    ryo_plan::factory::new((arguments, parsers, text, kit)).operator_calls()
}

/// Build the fixture expander with the selected instruments.
fn expansion<I>(
    catalog: CatalogService,
    operators: OperatorCatalogService<Off>,
    kit: I,
) -> impl ExpansionServicePort
where
    I: Instruments,
{
    let arguments = ryo_plan::factory::new(kit.clone()).arguments();
    let calls = operator_calls(arguments.clone(), kit.clone());
    ryo_plan::factory::new((catalog, operators, arguments, calls, kit)).expansion()
}

/// Attach the selected session owner to the standard query catalog.
pub(crate) fn typing_checker(sessions: impl TypingSessionsServicePort) -> impl TypingServicePort {
    ryo_plan::factory::new((
        ryo_relations::factory::new(sessions.instruments().clone()),
        sessions,
    ))
    .typing()
}

/// Collect all probe ordinals in step order.
pub(crate) fn probe_sides(steps: &Steps) -> Vec<usize> {
    expansion_service::calls(steps)
        .iter()
        .filter_map(|call| {
            if let OperatorCall::Select(select) = call
                && let ProbeMark::Probed(side) = select.probe
            {
                Some(usize::from(side))
            } else {
                None
            }
        })
        .collect()
}

/// Expand both queries without first running any marking passes.
pub(crate) fn unmarked_steps(pack: &PackPrograms) -> Steps {
    let ops = OperatorCatalogService::new(OperatorItems::all(), Off);
    expansion(CatalogService, ops, Off)
        .expand(ExpandRequest {
            pack,
            hosted: &[],
            declared: &[],
            bound_observations: &[],
        })
        .steps
}

/// Build the real expansion graph with the supplied recorder.
pub(crate) fn pack_expander(log: EventLog) -> impl ExpansionServicePort {
    expansion(
        CatalogService,
        OperatorCatalogService::new(OperatorItems::all(), Off),
        log,
    )
}

/// Inspect the projected columns of the first projection in an expanded pack.
pub(crate) fn projected(steps: &Steps) -> Vec<&str> {
    expansion_service::calls(steps)
        .iter()
        .find_map(|call| {
            if let OperatorCall::Project(project) = call {
                Some(project.columns.iter().map(AsRef::as_ref).collect())
            } else {
                None
            }
        })
        .expect("project")
}

/// Inspect the literal cells of the first rows step in output order.
pub(crate) fn row_cells(steps: &Steps) -> Vec<Vec<&str>> {
    expansion_service::calls(steps)
        .iter()
        .find_map(|call| {
            if let OperatorCall::Rows(rows) = call {
                let arguments = operator_catalog::arguments(rows);
                Some(
                    arguments
                        .rows
                        .iter()
                        .map(|row| row.cells.iter().map(AsRef::as_ref).collect())
                        .collect(),
                )
            } else {
                None
            }
        })
        .expect("rows")
}

/// Inspect the input and output names of a span-bounds call.
pub(crate) fn bounds(steps: &Steps) -> [&str; 3] {
    expansion_service::calls(steps)
        .iter()
        .find_map(|call| {
            if let OperatorCall::SpanBounds(bounds) = call {
                Some([
                    bounds.span.as_ref(),
                    bounds.start_output.as_ref(),
                    bounds.end_output.as_ref(),
                ])
            } else {
                None
            }
        })
        .expect("span-bounds")
}
