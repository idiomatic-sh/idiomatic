//! Construct the lowering graph for the crate’s unit tests.
use crate::bind::interface::BindServicePort as _;
use crate::bind::types::BindLanguage;
use crate::bind::types::BindRequest;
use crate::bind::types::BoundPrograms;
use crate::cases;
use crate::cases::MockLower;
use crate::cases::MockPrepare;
use crate::composition::BindParts;
use crate::composition::LoadParts;
use crate::load::types::LinkedLanguage;
use crate::load::types::LoadedRules;
use crate::load::types::Programs;
use crate::selection::interface::SelectionServicePort as _;
use instrumentation::Off;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::interface::PrepareServicePort as Prepare;
use ryo_operators::prepare::types::LogicalNode;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::PlanInputList;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::steps::types::RelationInput;

use ryo_plan::expansion::types::PlanRelation;
use ryo_plan::lower::concepts::canonical::interface::CanonicalServicePort;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::types::Plan;
use ryo_plan::lower::types::PlannedRule;
use ryo_plan::lower::types::WorkerRule;

use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::ColumnNumber;

/// Build a [`Programs`] admitting every rule in `rules` via [`LoadServicePort`].
pub(crate) fn build_programs(relations: Vec<PlanRelation>, rules: Vec<PlannedRule>) -> Programs {
    let ords: Vec<RuleOrdinal> = rules.iter().map(|rule| rule.rule).collect();
    load_plan(cases::make_plan(relations, rules, Vec::new()), &ords, &[]).programs
}

/// Bind a real planner for the duration of a test session.
pub(crate) fn real_lower() -> impl LowerServicePort {
    lower_with(ryo_plan::lower::concepts::canonical::factory::new(Off))
}

/// Bind the chosen normalizer to every merge session of the fixture.
pub(crate) fn lower_with(
    normalization: impl CanonicalServicePort + Clone + Send + Sync,
) -> impl LowerServicePort {
    crate::graph::lower_with(
        Off,
        normalization,
        crate::graph::passes(Off),
        crate::graph::partition(Off),
    )
}
/// Use the chosen word service to prepare a real graph when the test supplies no scripted result.
pub(crate) fn scripted_prepare<D>(script: MockPrepare, dictionaries: D) -> impl Prepare + Send
where
    D: InternServicePort,
{
    let delegate = real_prepare(dictionaries.clone());
    script.bind(dictionaries, delegate)
}

/// Bind one graph preparer to the caller's word store.
fn real_prepare<D>(dictionaries: D) -> impl Prepare + Send
where
    D: InternServicePort,
{
    crate::prepare::preparation(dictionaries, Off)
}

/// Build a [`PreparedProgram`] containing refused faults for every dense ordinal in `rules`.
pub(crate) fn prepared_with_refused_rules(rules: &[RuleOrdinal]) -> PreparedProgram {
    let mut graph = LogicalProgram::default();
    let (bad, bad_in) = (
        cases::base(99),
        [PlanInput::Relation(RelationInput::from(99_u32))],
    );
    let nid = ryo_operators::prepare::concepts::logical_program::factory::new(Off).node(
        &mut graph,
        LogicalNode {
            call: &bad,
            inputs: PlanInputList(&bad_in),
            scope: StepScope::PerFile,
        },
    );
    for &rule in rules {
        ryo_operators::prepare::concepts::logical_program::factory::new(Off).emit(
            &mut graph,
            rule,
            nid,
            ColumnNumber::from(0_u32),
        );
    }
    let dictionaries = crate::composition::symbols(Off);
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
    let dictionaries = crate::composition::symbols(Off);
    let svc = crate::composition::load(LoadParts {
        parse: ryo_ryoql::factory::new(crate::graph::reader(Off), Off),
        lower: MockLower::with_plan(real_lower(), plan),
        prepare: scripted_prepare(MockPrepare::default(), dictionaries.clone()),
        terms: crate::graph::terms(Off),
        catalog: crate::graph::relations(Off),
        dictionaries,
        instruments: Off,
    })
    .loader();
    cases::load_pack(&svc, &vec!["r"; ords.len()], ords, langs)
}

/// Run `BindServicePort::bind` with default mocks and an explicit `prepare` mock.
pub(crate) fn bind_with(
    loaded: &Programs,
    language: BindLanguage<'_>,
    bindings: &[WorkerRule],
    prepare: MockPrepare,
) -> BoundPrograms {
    let dictionaries = crate::composition::symbols(Off);
    let mut words = dictionaries.layer(&FrozenDictionary::default());
    crate::composition::bind(BindParts {
        lower: MockLower::empty(real_lower()),
        prepare: scripted_prepare(prepare, dictionaries.clone()),
        catalog: crate::graph::relations(Off),
        dictionaries,
        instruments: Off,
    })
    .binder()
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
