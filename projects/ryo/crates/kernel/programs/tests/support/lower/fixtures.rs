//! Construct the lowering graph for the crate’s unit tests.
use crate::cases::{
    MockLower, MockPrepare, ServiceEnv, TestEnv, base, grammar, load_pack, make_plan,
};

use crate::bind::interface::Bind as _;
use crate::bind::service::BindService;
use crate::bind::types::{BindLanguage, BindRequest, BoundPrograms};

use crate::load::types::{LinkedLanguage, LoadedRules, Programs};
use instrumentation::Off;
use ryo_operators::{
    CompareService, KernelsService, LogicalNode, OperatorCatalogService, PlanInput, PlanInputList,
    Prepare, PrepareService, PreparedProgram, RelationInput, RuleOrdinal, StepScope,
};
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_plan::{
    lower::interface::LowerServicePort,
    lower::types::LowerParts,
    lower::types::{Plan, PlanRelation, PlannedRule, WorkerRule},
};
use ryo_relations::{CatalogService, TermsService};
use ryo_ryoql::RyoQlSyntaxService;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::ColumnNumber;

/// Operator expansion selected at setup.
type FixtureExpansion = ryo_plan::ExpansionService<
    CatalogService,
    OperatorCatalogService<Off>,
    ArgumentsService<Off>,
    OperatorsService<
        ArgumentsService<Off>,
        ParsersService<ArgumentsService<Off>, Off>,
        TextOpsService<ArgumentsService<Off>, ParsersService<ArgumentsService<Off>, Off>, Off>,
        Off,
    >,
    Off,
>;

/// Merge sessions borrowing the catalog, operators and selected normalization service.
struct PlannerFixture<N> {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available to merge logical plans.
    operators: OperatorCatalogService<Off>,
    /// Recorder for merge operations.
    instruments: Off,
    /// Normalization selected before lowering starts.
    normalization: N,
}

impl<N> ryo_plan::lower::interface::MergeSessionsServicePort for PlannerFixture<N>
where
    N: ryo_plan::lower::interface::CanonicalServicePort + Clone + Send + Sync,
{
    fn merge(&self) -> impl ryo_plan::lower::interface::MergeServicePort {
        ryo_plan::factory::new((
            &self.catalog,
            &self.operators,
            &self.instruments,
            self.normalization.clone(),
        ))
        .merge()
    }
}

/// Bind expansion once for all tests that lower real programs.
fn expansion(operators: OperatorCatalogService<Off>, kit: Off) -> FixtureExpansion {
    let arguments = ArgumentsService::new(kit);
    let parsers = ParsersService::new(arguments.clone(), kit);
    let text = TextOpsService::new(arguments.clone(), parsers.clone(), kit);
    let calls = OperatorsService::new(arguments.clone(), parsers, text, kit);
    ryo_plan::ExpansionService::new(CatalogService, operators, arguments, calls, kit)
}
/// Build a [`Programs`] admitting every rule in `rules` via [`LoadServicePort`].
pub(crate) fn build_programs(relations: Vec<PlanRelation>, rules: Vec<PlannedRule>) -> Programs {
    let ords: Vec<RuleOrdinal> = rules.iter().map(|rule| rule.rule).collect();
    load_plan(make_plan(relations, rules, Vec::new()), &ords, &[]).programs
}

/// Bind a real planner for the duration of a test session.
pub(crate) fn real_lower() -> impl LowerServicePort {
    lower_with(ryo_plan::factory::new(&Off).canonical())
}

/// Bind the chosen normalizer to every merge session of the fixture.
pub(crate) fn lower_with(
    normalization: impl ryo_plan::lower::interface::CanonicalServicePort + Clone + Send + Sync,
) -> impl LowerServicePort {
    let operators = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    ryo_plan::factory::new(LowerParts {
        sessions: PlannerFixture {
            catalog: CatalogService,
            operators: operators.clone(),
            instruments: Off,
            normalization,
        },
        expand: expansion(operators, Off),
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            Off,
        ),
        typing: ryo_plan::factory::new((
            ryo_relations::factory::new(Off),
            ryo_plan::factory::new(Off).sessions(),
        ))
        .typing(),
        passes: ryo_plan::passes::service::PassesService::new(Off),
        partition: ryo_plan::partition::service::PartitionService::new(Off),
        instruments: Off,
    })
    .lower()
}
/// Use the chosen word service to prepare a real graph when the test supplies no scripted result.
pub(crate) fn scripted_prepare<D>(script: MockPrepare, dictionaries: D) -> impl Prepare + Send
where
    D: ryo_symbols::intern::interface::InternServicePort,
{
    let delegate = real_prepare(dictionaries.clone());
    script.bind(dictionaries, delegate)
}

/// Bind one graph preparer to the caller's word store.
fn real_prepare<D>(dictionaries: D) -> impl Prepare + Send
where
    D: ryo_symbols::intern::interface::InternServicePort,
{
    PrepareService::new(
        KernelsService::new(
            &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            dictionaries.clone(),
            Off,
        ),
        dictionaries,
        Off,
    )
}

/// Build a [`PreparedProgram`] containing refused faults for every dense ordinal in `rules`.
pub(crate) fn prepared_with_refused_rules(rules: &[RuleOrdinal]) -> PreparedProgram {
    let mut graph = ryo_operators::prepare::service::logical_program();
    let (bad, bad_in) = (base(99), [PlanInput::Relation(RelationInput::from(99_u32))]);
    let nid = ryo_operators::prepare::service::node(
        &mut graph,
        LogicalNode {
            call: &bad,
            inputs: PlanInputList(&bad_in),
            scope: StepScope::PerFile,
        },
    );
    for &rule in rules {
        ryo_operators::prepare::service::emit(&mut graph, rule, nid, ColumnNumber::from(0_u32));
    }
    let dictionaries = ryo_symbols::factory::new(Off);
    let mut words = dictionaries.layer(&FrozenDictionary::default());
    let Ok(prepared) = real_prepare(dictionaries).prepare(&graph, &[], &mut words) else {
        panic!("prepared fault fixture");
    };
    prepared
}

/// Build a [`PreparedProgram`] containing one refused fault at dense ordinal `rule`.
pub(crate) fn prepared_with_refused_rule(rule: RuleOrdinal) -> PreparedProgram {
    prepared_with_refused_rules(&[rule])
}

/// Run a single-pack load with a fresh `LoadServicePort` returning `plan`.
pub(crate) fn load_plan(plan: Plan, ords: &[RuleOrdinal], langs: &[LinkedLanguage]) -> LoadedRules {
    let dictionaries = ryo_symbols::factory::new(Off);
    let svc = crate::factory::new(
        ryo_ryoql::factory::new(RyoQlSyntaxService::<TestEnv>::new(grammar(), Off), Off),
        MockLower::with_plan(real_lower(), plan),
        scripted_prepare(MockPrepare::default(), dictionaries.clone()),
        TermsService,
        CatalogService,
        dictionaries,
        Off,
    );
    load_pack(&svc, &vec!["r"; ords.len()], ords, langs)
}

/// Run `BindService::bind` with default mocks and an explicit `prepare` mock.
pub(crate) fn bind_with(
    loaded: &Programs,
    language: BindLanguage<'_>,
    bindings: &[WorkerRule],
    prepare: MockPrepare,
) -> BoundPrograms {
    let dictionaries = ryo_symbols::factory::new(Off);
    let mut words = dictionaries.layer(&FrozenDictionary::default());
    BindService::<ServiceEnv<_, _, _>>::new(
        MockLower::empty(real_lower()),
        scripted_prepare(prepare, dictionaries.clone()),
        CatalogService,
        dictionaries,
        Off,
    )
    .bind(
        loaded,
        BindRequest {
            language,
            bindings,
            kind_words: &[],
        },
        &mut words,
    )
}

/// A refusal fixture must reject just the requested rules, including nonzero ordinals.
#[test]
fn prepared_fixture_preserves_the_requested_refusals() {
    let plan = prepared_with_refused_rules(&[0.into(), 1.into()]);
    let refusals = ryo_operators::prepare::service::refused(&plan);
    let ordinals: Vec<_> = refusals.iter().map(|fault| u32::from(fault.rule)).collect();
    assert_eq!(ordinals, [0, 1]);
}
