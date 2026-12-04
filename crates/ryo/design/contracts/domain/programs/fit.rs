// Downstream compile probes of the domain/programs contract.
use ryo_operators::{OperatorFault, PlanNodeId, Prepare, PreparedProgram, RuleOrdinal, StepNumber};
use ryo_plan::{BindingNumber, BindingSlice, Lower, Plan, StepNodes, WorkerRule};
use ryo_programs::bind::service::BindEnv;
use ryo_programs::load::service::LoadEnv;
use ryo_programs::{
    Bind, BindRequest, BindService, BoundPrograms, Load, LoadRequest, LoadService, Programs, RuleRefusal,
};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern, TextBytes, TextId};
use std::marker::PhantomData;

/// Findings 6,12,16 / M1.49: external composition can name both factory environments (check_session.rs:951–991).
struct Composition<P, L, K, T, I>(PhantomData<(P, L, K, T, I)>);

impl<P, L, K, T, I> LoadEnv for Composition<P, L, K, T, I>
where
    P: ryo_ryoql::Parse,
    L: Lower,
    K: Prepare + Send + Sync,
    T: ryo_relations::Terms + Send + Sync,
    I: ryo_measure::Instruments,
{
    type Parse = P;
    type Lower = L;
    type Prepare = K;
    type Terms = T;
    type Instruments = I;
}

impl<P, L, K, T, I> BindEnv for Composition<P, L, K, T, I>
where
    P: Send + Sync,
    L: Lower,
    K: Prepare + Send + Sync,
    T: Send + Sync,
    I: ryo_measure::Instruments,
{
    type Lower = L;
    type Prepare = K;
    type Instruments = I;
}

/// M1.49: construct the microbench loader with its supplied terms before the kit (reader.rs:45–47).
fn microbench_loader<E: LoadEnv>(
    parse: E::Parse,
    lower: E::Lower,
    prepare: E::Prepare,
    terms: E::Terms,
    kit: E::Instruments,
) -> LoadService<E> {
    LoadService::<E>::new(parse, lower, prepare, terms, kit)
}

/// Findings 1,6,12,16,19: call both real public factories with their supplied dependencies and actual bindings.
/// Bind the load result into the dictionary seeded from it (check_session.rs:885–891,951–991).
fn compose<P, L, K, T, I>(
    parser: P,
    lower: L,
    prepare: K,
    terms: T,
    kit: I,
    load: LoadRequest<'_>,
    bind: BindRequest<'_>,
) -> BoundPrograms
where
    P: ryo_ryoql::Parse,
    L: Lower + Clone,
    K: Prepare + Clone + Send + Sync,
    T: ryo_relations::Terms + Send + Sync,
    I: ryo_measure::Instruments,
{
    let loader =
        microbench_loader::<Composition<P, L, K, T, I>>(parser, lower.clone(), prepare.clone(), terms, kit.clone());
    let binder = BindService::<Composition<P, L, K, T, I>>::new(lower, prepare, kit);
    let programs = loader.load(load).programs;
    let mut dictionary = Dictionary::seeded(programs.symbols());
    binder.bind(&programs, bind, &mut dictionary)
}

/// Findings 3,15 / L24,M1.38: prepare each own graph with the load dictionary and inspect both failure forms
/// before freezing the seed, as the closed runner needs a valid own plan (lower.rs:244; replay/batch.rs:782).
fn load_plans<L: Lower, P: Prepare>(
    lower: &L,
    prepare: &P,
    plan: &Plan,
    rules: &[RuleOrdinal],
) -> (Vec<Result<PreparedProgram, OperatorFault>>, FrozenDictionary) {
    let mut words = Dictionary::seeded(&FrozenDictionary::default());
    let plans = rules
        .iter()
        .map(|rule| {
            let binding = BindingNumber(ryo_table::Count::from(0usize));
            let single = WorkerRule {
                binding,
                rule: *rule,
                slice: BindingSlice::Ordinary,
                given: Vec::new(),
            };
            let own = lower.logical(plan, &[single], |logical, _| prepare.prepare(logical, &mut words))?;
            if let Some(failure) = own.refused().first() {
                return Err(failure.fault.clone());
            }
            Ok(own)
        })
        .collect();
    (plans, words.freeze())
}

/// Findings 1,7,19 / M1.38,M1.46,R1: move StepNodes out of the logical callback with the prepared graph, then
/// map an actual binding's local step after that callback returns (shared.rs:43–53, check_session.rs:979–990).
fn bind_chain<L: Lower, P: Prepare>(
    lower: &L,
    prepare: &P,
    plan: &Plan,
    request: BindRequest<'_>,
    words: &mut impl Intern,
    binding: BindingNumber,
    step: StepNumber,
) -> Result<(StepNodes, PreparedProgram, PlanNodeId), OperatorFault> {
    let (owned, graph) = lower.logical(plan, request.bindings, |logical, slots| {
        (slots, prepare.prepare(logical, words))
    });
    let mapped = owned.node(binding, step);
    Ok((owned, graph?, mapped))
}

/// Findings 1,7,14,25: use the successful bindings of a load ordinal to read the merged results (shared.rs:43–63).
fn bound_results(bound: &BoundPrograms, rule: RuleOrdinal, step: StepNumber) -> Vec<PlanNodeId> {
    bound
        .bindings(rule)
        .iter()
        .map(|&binding| {
            let _ = (bound.emit(binding), bound.crossings(binding), bound.reads(binding));
            bound.node(binding, step)
        })
        .collect()
}

/// M1.45: use each actual table alias as a supplied address (shared.rs:21), independently of declaration number.
fn supplied(request: BindRequest<'_>) -> Option<Vec<ryo_operators::PlanInput<'_>>> {
    request
        .bindings
        .iter()
        .flat_map(|binding| &binding.given)
        .map(|base| {
            let address = ryo_operators::InputNumber::from(usize::try_from(u32::from(base.alias)).ok()?);
            Some(ryo_operators::PlanInput::Supplied(address))
        })
        .collect()
}

/// Findings 4,12,13 / M1.48: seed regular terms through the injected service and retain a distinct NULL handle
/// (reader.rs:31–36,45; check_session.rs:886–891).
fn seed_terms(words: &mut Dictionary, terms: &impl ryo_relations::Terms) -> (TextId, TextId) {
    let empty = words.intern(TextBytes::from(&b""[..]));
    let absent = words.reserve(TextBytes::from(&b""[..]));
    for term in terms.declared_terms() {
        let text: &str = term.text.into();
        words.intern(TextBytes::from(text.as_bytes()));
    }
    (empty, absent)
}

/// M1.48, M2.52: use the load sentinel and give each selected reason a distinct identity (reader.rs:29–48).
fn execution_words(p: &Programs, reasons: &[ryo_relations::UnknownName], kind: TextBytes<'_>) {
    let mut words = Dictionary::seeded(p.symbols());
    let absent = p.absent_word();
    assert_ne!(absent, words.intern(TextBytes::from(&b""[..])));
    for reason in reasons {
        let spelling: &str = reason.text.into();
        let display = format!("unknown: {spelling}");
        let bytes = TextBytes::from(display.as_bytes());
        let reserved = words.reserve(bytes);
        assert_ne!(reserved, absent);
        assert_ne!(reserved, words.intern(bytes));
    }
    let ordinary = words.intern(kind);
    assert_eq!(ordinary, words.intern(kind));
}

/// Findings 3,4 / M1.47–48,M2.94: borrow the active coverage and read the published sentinel (batch.rs:183,211).
fn coverage(p: &Programs, rule: RuleOrdinal, slice: BindingSlice) -> (&ryo_programs::RuleCoverage, TextId) {
    (p.coverage(rule, slice), p.absent_word())
}

/// W8: assemble a named own-plan base from a lowered step (check_session.rs:108–112).
fn program_base(
    plan: &Plan,
    relation: ryo_operators::RelationInput,
    nodes: &StepNodes,
    binding: BindingNumber,
    step: StepNumber,
) -> Option<ryo_programs::ProgramBase> {
    let index = usize::try_from(u32::from(relation)).ok()?;
    Some(ryo_programs::ProgramBase {
        name: plan.relations.get(index)?.name.clone(),
        node: nodes.node(binding, step),
    })
}

/// W8: project reads every matching occurrence in order, retaining its own-plan node (check_session.rs:108–112).
fn matching_base_nodes(p: &Programs, rule: RuleOrdinal, name: &ryo_relations::RelationName) -> Vec<PlanNodeId> {
    let bases: &[ryo_programs::ProgramBase] = p.bases(rule);
    bases.iter().filter(|base| &base.name == name).map(|base| base.node).collect()
}

/// L24, M1.39: lend the own plan and emit and read host declarations and frontier shape (batch.rs:252–259,782).
fn closed_reads<'a>(
    p: &'a Programs,
    rule: RuleOrdinal,
    crossing: &'a ryo_plan::Crossing,
) -> (
    &'a PreparedProgram,
    &'a ryo_plan::PlanEmit,
    &'a [ryo_operators::HostedNumber],
    &'a ryo_table::Shape,
) {
    (p.plan(rule), p.emit(rule), p.hosted(rule), &crossing.shape)
}

/// L63,L72: read all four copyable admission flags and request a default empty prepared plan (batch.rs:205–213).
fn flags(p: &Programs, rule: RuleOrdinal) -> (ryo_programs::Admission, PreparedProgram) {
    let ryo_programs::Admission {
        file_cells,
        sliced_host,
        file_inventory,
        layout,
    } = *p.admission(rule);
    (
        ryo_programs::Admission {
            file_cells,
            sliced_host,
            file_inventory,
            layout,
        },
        PreparedProgram::default(),
    )
}

/// Finding 19 / L27: a retained refusal supports Clone, Display and cross-thread Error (refusal.rs:43).
fn refusal_text(e: &RuleRefusal) -> String {
    fn owned<E: std::error::Error + Send + Sync + Clone + 'static>(e: &E) -> E {
        e.clone()
    }
    owned(e).to_string()
}

/// M1.40: preserve the lowerer's admission fault as Operator (batch.rs:174).
fn refusal(error: ryo_plan::PlanError) -> RuleRefusal {
    match error {
        ryo_plan::PlanError::Admission(fault) => RuleRefusal::Operator(fault),
        other => RuleRefusal::Plan(other),
    }
}

/// Finding 8 / M1.74: a supplied kernel preparer can power owner preparation (89d13a19ee worker_schemas.rs:136–158).
fn preparer<K: ryo_operators::KernelPrepare, I: ryo_measure::Instruments>(kernels: K, kit: I) -> impl Prepare {
    ryo_operators::prepare::service::PrepareService::new(kernels, kit)
}

/// M1.41: compose the supplied lower with both relation dependencies (lower.rs:141).
fn lower_service<E: ryo_plan::lower::service::LowerEnv>(
    compare: E::Compare,
    catalog: E::Catalog,
    description: E::Description,
    terms: E::Terms,
    operators: E::Operators,
    passes: E::Passes,
    partition: E::Partition,
    kit: E::Instruments,
) -> impl Lower {
    ryo_plan::LowerService::<E>::new(compare, catalog, description, terms, operators, passes, partition, kit)
}

/// M1.53–54: a test parser can supply owned results and format a located syntax refusal (lower.rs:27).
fn parse_products(
    fragments: std::collections::BTreeMap<ryo_ryoql::QuerySourceId, ryo_ryoql::FragmentProgram>,
    program: ryo_ryoql::WrittenProgram,
    error: ryo_ryoql::SyntaxError,
) -> (ryo_ryoql::ParsedModules, ryo_ryoql::SharedProgram, String) {
    (fragments.into(), program.into(), error.to_string())
}

/// M1.54: check the standalone query conversion used to preserve a parse origin (lower.rs:27).
fn query(text: &str) -> Result<ryo_ryoql::RyoQlQuery, ryo_ryoql::QueryBundleError> {
    ryo_ryoql::RyoQlQuery::try_from(ryo_ryoql::QueryView::from(text))
}

/// Finding 23 / M1.3,5: compile the fixture check with a named point (batch.rs:223–236).
fn reports(kit: &ryo_measure::instruments::fixtures::recording_instruments::service::RecordingInstruments) {
    const fn load_point() -> ryo_measure::PointName {
        ryo_measure::PointName::literal(b"programs.load")
    }
    ryo_measure::reports_every_point(
        &kit.events(),
        &[load_point(), ryo_programs::load::types::ProgramsPoint::Bind.into()],
    );
}

/// M1.6–8: use the named scalar conversions at the bound-key and merged-node reads (check_session.rs:665–667).
fn numbers(raw: u32) -> (ryo_table::Half, ryo_programs::BoundKey, PlanNodeId) {
    let key = ryo_programs::BoundKey {
        column: raw.into(),
        word: raw.into(),
    };
    (ryo_table::Half::from(raw), key, PlanNodeId::from(raw))
}

/// Finding 19, upgrade 4: both immutable plans may cross worker threads (89d13a19ee finisher/worker.rs:96–158).
fn shared() {
    fn share<T: Send + Sync>() {}
    fn clone_handle<T: Clone>() {}
    share::<Programs>();
    share::<BoundPrograms>();
    clone_handle::<Programs>();
}

/// Findings 1,2,19 / L63: an ordinary input can be classified separately from the supplied address path
/// (check_session.rs:616–643). The result borrows no reader data.
fn ordinary_inputs(
    bound: &BoundPrograms,
    inputs: &[ryo_operators::RelationInput],
) -> Vec<ryo_operators::HostedNumber> {
    inputs
        .iter()
        .filter_map(|input| match bound.input(*input) {
            ryo_programs::InputSource::Hosted(number) => Some(number),
            ryo_programs::InputSource::Filled(_)
            | ryo_programs::InputSource::Project(_)
            | ryo_programs::InputSource::Named(_)
            | ryo_programs::InputSource::Absent => None,
        })
        .collect()
}
