// Downstream compile probes of the domain/programs contract.
use ryo_programs::{bind::service as bound_program, load::service as loaded_program};
use instrumentation::{OutcomeName, PointName, MeasurementCount};
use ryo_operators::{OperatorFault, PlanNodeId, Prepare, PreparedProgram, RuleOrdinal, StepNumber};
use ryo_plan::{BindingNumber, BindingSlice, Lower, Plan, StepNodes};
use ryo_programs::bind::service::BindEnv;
use ryo_programs::load::service::LoadEnv;
use ryo_programs::{
    Bind, BindRequest, BindService, BoundPrograms, Load, LoadRequest, LoadService, Programs,
    RuleRefusal,
};
use ryo_symbols::{FrozenDictionary, Intern, TextBytes, TextId};
use std::marker::PhantomData;
use std::sync::{Arc, Mutex};

/// Findings 6,12,16 / M1.49: external composition can name both factory environments (check_session.rs:951–991).
struct Composition<P, L, K, T, C, I>(PhantomData<(P, L, K, T, C, I)>);

impl<P, L, K, T, C, I> LoadEnv for Composition<P, L, K, T, C, I>
where
    P: ryo_ryoql::Parse,
    C: ryo_relations::Catalog + Send + Sync,
    L: Lower,
    K: Prepare + Send + Sync,
    T: ryo_relations::Terms + Send + Sync,
    I: instrumentation::Instruments,
{
    type Parse = P;
    type Lower = L;
    type Prepare = K;
    type Terms = T;
    type Instruments = I;
}

impl<P, L, K, T, C, I> BindEnv for Composition<P, L, K, T, C, I>
where
    P: Send + Sync,
    C: ryo_relations::Catalog + Send + Sync,
    L: Lower,
    K: Prepare + Send + Sync,
    T: Send + Sync,
    I: instrumentation::Instruments,
{
    type Catalog = C;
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
fn compose<P, L, K, T, C, I, W: Intern>(
    parser: P,
    lower: L,
    prepare: K,
    terms: T,
    catalog: C,
    kit: I,
    load: LoadRequest<'_>,
    bind: BindRequest<'_>,
    seed: impl FnOnce(&FrozenDictionary) -> W,
) -> BoundPrograms
where
    P: ryo_ryoql::Parse,
    C: ryo_relations::Catalog + Send + Sync,
    L: Lower + Clone,
    K: Prepare + Clone + Send + Sync,
    T: ryo_relations::Terms + Send + Sync,
    I: instrumentation::Instruments,
{
    let loader = microbench_loader::<Composition<P, L, K, T, C, I>>(
        parser,
        lower.clone(),
        prepare.clone(),
        terms,
        kit.clone(),
    );
    let binder = BindService::<Composition<P, L, K, T, C, I>>::new(lower, prepare, catalog, kit);
    let programs = loader.load(load).programs;
    let mut dictionary = seed(loaded_program::symbols(&programs));
    binder.bind(&programs, bind, &mut dictionary)
}

/// Findings 1,7,14,25: use the successful bindings of a load ordinal to read the merged results (shared.rs:43–63).
fn bound_results(
    bound: &BoundPrograms,
    rule: RuleOrdinal,
    step: StepNumber,
) -> Vec<(PlanNodeId, PlanNodeId, usize, usize)> {
    bound_program::bindings(bound, rule)
        .iter()
        .map(|&binding| {
            let reads = bound_program::reads(bound, binding)
                .expect("only successful bindings are published");
            (
                bound_program::node(bound, binding, step),
                bound_program::emit(bound, binding).node,
                bound_program::crossings(bound, binding).len(),
                reads.filled.len(),
            )
        })
        .collect()
}

/// Findings 3,4 / M1.47–48,M2.94: borrow the active coverage and read the published sentinel (batch.rs:183,211).
fn coverage(
    p: &Programs,
    rule: RuleOrdinal,
    slice: BindingSlice,
) -> (&ryo_programs::RuleCoverage, TextId) {
    (loaded_program::coverage(p, rule, slice), loaded_program::absent_word(p))
}

/// W8: project reads every matching occurrence in order, retaining its own-plan node (check_session.rs:108–112).
fn matching_base_nodes(
    p: &Programs,
    rule: RuleOrdinal,
    name: &ryo_relations::RelationName,
) -> Vec<PlanNodeId> {
    let bases: &[ryo_programs::ProgramBase] = loaded_program::bases(p, rule);
    bases
        .iter()
        .filter(|base| &base.name == name)
        .map(|base| base.node)
        .collect()
}

/// Lend the own plan, emit and host declarations used by the closed runner (batch.rs:252–259,782).
fn closed_reads(
    p: &Programs,
    rule: RuleOrdinal,
) -> (
    &PreparedProgram,
    &ryo_plan::PlanEmit,
    &[ryo_operators::HostedNumber],
) {
    (loaded_program::plan(p, rule), loaded_program::emit(p, rule), loaded_program::hosted(p, rule))
}

/// Finding 19 / L27: a retained refusal supports Clone, Display and cross-thread Error (refusal.rs:43).
fn refusal_text(e: &RuleRefusal) -> String {
    fn owned<E: std::error::Error + Send + Sync + Clone + 'static>(e: &E) -> E {
        e.clone()
    }
    owned(e).to_string()
}

/// M1.40: retain the complete located lowering error (batch.rs:174).
fn refusal(error: ryo_plan::PlanError) -> RuleRefusal {
    RuleRefusal::Plan(error)
}

/// Local instrumentation records the service calls and their units (batch.rs:223–236).
#[derive(Clone, Default)]
struct LocalEvents(Arc<Mutex<Vec<Event>>>);

/// Preserve the three Instruments operations so the test can distinguish entering, leaving and answering.
#[derive(PartialEq, Debug)]
enum Event {
    Enter(PointName),
    Leave(PointName, Vec<MeasurementCount>),
    Answer(PointName, OutcomeName),
}

impl instrumentation::Instruments for LocalEvents {
    type Start = PointName;
    fn enter(&self, point: PointName) -> PointName {
        self.0.lock().unwrap().push(Event::Enter(point));
        point
    }
    fn leave(&self, point: PointName, counts: &[MeasurementCount]) {
        self.0
            .lock()
            .unwrap()
            .push(Event::Leave(point, counts.to_vec()));
    }
    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.0.lock().unwrap().push(Event::Answer(point, outcome));
    }
}

/// Finding 23: check the actual mixed three-rule load and three-attempt bind using a shared local kit.
fn reports<P, L, K, T>(
    parser: P,
    lower: L,
    prepare: K,
    terms: T,
    catalog: LocalCatalog,
    load: LoadRequest<'_>,
    bind: BindRequest<'_>,
    seed: impl FnOnce(&FrozenDictionary) -> LocalWords,
) where
    P: ryo_ryoql::Parse,
    L: Lower + Clone,
    K: Prepare + Clone + Send + Sync,
    T: ryo_relations::Terms + Send + Sync,
{
    use ryo_programs::load::types::ProgramsPoint::*;
    let kit = LocalEvents::default();
    compose(
        parser,
        lower,
        prepare,
        terms,
        catalog,
        kit.clone(),
        load,
        bind,
        seed,
    );
    let events = kit.0.lock().unwrap();
    for (point, count) in [
        (Load, 1),
        (LoadParse, 1),
        (LoadLower, 1),
        (LoadAssemble, 1),
        (Bind, 1),
        (BindRule, 3),
    ] {
        let name = point.into();
        assert_eq!(
            events.iter().filter(|e| **e == Event::Enter(name)).count(),
            count
        );
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, Event::Leave(p, _) if *p == name))
                .count(),
            count
        );
    }
    assert!(events.contains(&Event::Leave(Load.into(), vec![
        MeasurementCount { name: instrumentation::count_literal(b"rows_in"), value: 3.into() },
        MeasurementCount { name: instrumentation::count_literal(b"rows_out"), value: 2.into() },
    ])));
    for (point, accepted, refused) in [(LoadAssemble, 2, 1), (BindRule, 1, 2)] {
        for (answer, count) in [
            (instrumentation::outcome_literal(b"accepted"), accepted),
            (instrumentation::outcome_literal(b"refused"), refused),
        ] {
            assert_eq!(
                events
                    .iter()
                    .filter(|e| **e == Event::Answer(point.into(), answer))
                    .count(),
                count
            );
        }
    }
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
        .filter_map(|input| match bound_program::input(bound, *input) {
            ryo_programs::InputSource::Hosted(number) => Some(number),
            ryo_programs::InputSource::Filled(_)
            | ryo_programs::InputSource::Project(_)
            | ryo_programs::InputSource::Named(_)
            | ryo_programs::InputSource::Absent => None,
        })
        .collect()
}

/// Two successful bindings of the same split rule select distinct screen roots (batch.rs:442).
fn screen_roots(bound: &BoundPrograms, rule: RuleOrdinal) {
    let [ordinary, layout] = bound_program::bindings(bound, rule) else {
        panic!("expected two bindings")
    };
    assert!(matches!(bound_program::cut(bound, *ordinary), ryo_plan::RuleCut::Split(_)));
    assert!(!bound_program::crossings(bound, *ordinary).is_empty());
    assert!(matches!(bound_program::cut(bound, *layout), ryo_plan::RuleCut::FileLocal));
    assert!(bound_program::crossings(bound, *layout).is_empty());
    let _layout_root = bound_program::emit(bound, *layout).node;
}

/// Forward language declarations to lowering without converting the named schema.
fn declarations(linked: &ryo_programs::LinkedLanguage) -> &[ryo_plan::DeclaredShape] {
    &linked.declares
}

/// Local binding implementation chooses the emit and refusal for two actual attempts.
struct FakeBind(Mutex<Vec<PreparedProgram>>);

impl Bind for FakeBind {
    fn bind(&self, _: &Programs, req: BindRequest<'_>, _: &mut impl Intern) -> BoundPrograms {
        let [ok, bad] = req.bindings else {
            panic!("two attempts required")
        };
        let node = PlanNodeId::from(0u32);
        let rule = ryo_programs::BoundRule {
            cut: ryo_plan::RuleCut::FileLocal,
            reads: ryo_programs::RuleReads {
                filled: Box::new([]),
                declared: Box::new([]),
                tree: Box::new([ryo_programs::TreeNeed::Render]),
                hosted: Box::new([]),
            },
            emit: ryo_programs::BoundEmit {
                node,
                subject: 0u32.into(),
                key: Box::new([]),
            },
            crossings: Box::new([]),
        };
        let entries = vec![
            ryo_programs::BindEntry {
                binding: ok.binding,
                rule: ok.rule,
                result: Ok(rule),
            },
            ryo_programs::BindEntry {
                binding: bad.binding,
                rule: bad.rule,
                result: Err(RuleRefusal::NoEngineSchema),
            },
        ];
        let nodes = ryo_plan::lower::service::step_nodes([(ok.binding, vec![node])].into());
        bound_program::bound_programs(
            self.0.lock().unwrap().pop().unwrap(),
            nodes,
            vec![],
            entries,
        )
    }
}

/// Local dictionary keeps ordinary byte keys distinct from reserved identities (reader.rs:29–48).
#[derive(Default)]
struct LocalWords {
    text: Vec<Vec<u8>>,
    ordinary: std::collections::BTreeMap<Vec<u8>, TextId>,
}

impl ryo_symbols::Lookup for LocalWords {
    fn count(&self) -> ryo_symbols::TextCount {
        u64::try_from(self.text.len()).unwrap().into()
    }
    fn text(&self, id: TextId) -> TextBytes<'_> {
        self.text[usize::try_from(u32::from(id)).unwrap()]
            .as_slice()
            .into()
    }
    fn find(&self, key: TextBytes<'_>) -> ryo_symbols::TextLookup {
        let bytes: &[u8] = key.into();
        match self.ordinary.get(bytes) {
            Some(id) => ryo_symbols::TextLookup::Found(*id),
            None => ryo_symbols::TextLookup::Missing,
        }
    }
}

impl Intern for LocalWords {
    fn reserve(&mut self, key: TextBytes<'_>) -> TextId {
        let id = u32::try_from(self.text.len()).unwrap().into();
        let bytes: &[u8] = key.into();
        self.text.push(bytes.to_vec());
        id
    }
    fn intern(&mut self, key: TextBytes<'_>) -> TextId {
        let bytes: &[u8] = key.into();
        if let Some(id) = self.ordinary.get(bytes) {
            return *id;
        }
        let id = self.reserve(key);
        self.ordinary.insert(bytes.to_vec(), id);
        id
    }
    fn intern_all<B: AsRef<[u8]>, E>(
        &mut self,
        rows: impl IntoIterator<Item = Result<B, E>>,
        mut emit: impl FnMut(TextId),
    ) -> Result<(), E> {
        for item in rows {
            emit(self.intern(item?.as_ref().into()));
        }
        Ok(())
    }
}

/// A local preparer can deliver either an owned graph or an operator refusal.
struct LocalPrepare(Mutex<std::collections::VecDeque<Result<PreparedProgram, OperatorFault>>>);

impl Prepare for LocalPrepare {
    fn prepare(
        &self,
        _: &ryo_operators::LogicalProgram<'_>,
        _: &[ryo_table::CellWord],
        _: &mut impl Intern,
    ) -> Result<PreparedProgram, OperatorFault> {
        self.0.lock().unwrap().pop_front().unwrap()
    }
}

/// A local Lower supplies one mapped leaf per attempted binding (shared.rs:43–53).
struct LocalLower;

impl Lower for LocalLower {
    fn judge(
        &self,
        _: &ryo_ryoql::CheckedQuery,
        _: &ryo_relations::KindVocabularies,
    ) -> Result<ryo_plan::JudgedQuery, ryo_plan::PlanError> {
        unreachable!("the bind probe uses logical")
    }
    fn lower(&self, _: ryo_plan::LowerRequest<'_>) -> Plan {
        unreachable!("the bind probe supplies its lowered plan")
    }
    fn logical<T>(
        &self,
        plan: &Plan,
        rules: &[ryo_plan::WorkerRule],
        then: impl FnOnce(&ryo_operators::LogicalProgram<'_>, StepNodes) -> T,
    ) -> T {
        let mut graph = ryo_operators::prepare::service::logical_program();
        let mut mappings = std::collections::BTreeMap::new();
        for attempt in rules {
            let rule = &plan.rules[usize::from(plan.indices[&attempt.rule])];
            let node = ryo_operators::prepare::service::node(&mut graph, ryo_operators::LogicalNode {
                call: &rule.steps[0],
                scope: rule.scopes[0],
                inputs: ryo_operators::PlanInputList(&[]),
            });
            mappings.insert(attempt.binding, vec![node]);
        }
        then(&graph, ryo_plan::lower::service::step_nodes(mappings))
    }
}

/// Source attribution and the original fault remain accessible after lowering on zero files.
fn located(
    refusal: &RuleRefusal,
) -> Option<(
    &ryo_ryoql::Attribution,
    &ryo_ryoql::QuerySpan,
    &OperatorFault,
)> {
    match refusal {
        RuleRefusal::Plan(ryo_plan::PlanError::Admission {
            origin,
            span,
            fault,
            ..
        }) => Some((origin, span, fault)),
        _ => None,
    }
}

/// A local Bind mock preserves the chosen result, including its exact emit, cut and reads.
fn fake_answer(
    graph: PreparedProgram,
    programs: &Programs,
    request: BindRequest<'_>,
    words: &mut impl Intern,
) {
    let attempt = request.bindings[0].binding;
    let rule = request.bindings[0].rule;
    let failed = request.bindings[1].binding;
    let fake = FakeBind(Mutex::new(vec![graph]));
    let bound = fake.bind(programs, request, words);
    assert_eq!(bound_program::bindings(&bound, rule), &[attempt]);
    assert!(matches!(
        bound_program::reads(&bound, failed),
        Err(RuleRefusal::NoEngineSchema)
    ));
    assert!(matches!(
        &*bound_program::reads(&bound, attempt).unwrap().tree,
        [ryo_programs::TreeNeed::Render]
    ));
    assert_eq!(
        bound_program::node(&bound, attempt, StepNumber::from(0usize)),
        bound_program::emit(&bound, attempt).node
    );
    assert!(bound_program::reads(&bound, attempt).unwrap().filled.is_empty());
    assert_eq!(bound_program::emit(&bound, attempt).node, PlanNodeId::from(0u32));
    assert!(matches!(bound_program::cut(&bound, attempt), ryo_plan::RuleCut::FileLocal));
}

/// Emit the actual result once at each decision point, independently of input/output row counts.
fn record_attempt(
    kit: &impl instrumentation::Instruments,
    binding: BindingNumber,
    bound: &BoundPrograms,
) {
    const ACCEPTED: instrumentation::OutcomeName = instrumentation::outcome_literal(b"accepted");
    const REFUSED: instrumentation::OutcomeName = instrumentation::outcome_literal(b"refused");
    let outcome = match bound_program::reads(bound, binding) {
        Ok(_) => ACCEPTED,
        Err(_) => REFUSED,
    };
    kit.outcome(
        ryo_programs::load::types::ProgramsPoint::BindRule.into(),
        outcome,
    );
}

/// Runtime faults retain the operator message and located fragment refusals retain their source.
fn retained_faults(fragment: ryo_ryoql::UnreadFragment) -> (String, ryo_ryoql::QuerySourceId) {
    let op = RuleRefusal::Operator(OperatorFault::LiteralRowWidth);
    assert_eq!(op.to_string(), "literal row width");
    let RuleRefusal::Module(located) = RuleRefusal::Module(fragment.clone()) else {
        unreachable!()
    };
    (op.to_string(), located.id)
}

/// Bind a crossing in the owner dictionary directly from its borrowed key bytes (check_session.rs:665).
fn crossing_key(key: &ryo_plan::CrossingKey, words: &mut impl Intern) -> ryo_programs::BoundKey {
    ryo_programs::BoundKey {
        column: key.column,
        word: words.intern(ryo_plan::partition::service::bytes(&key.text)),
    }
}

/// A local loader constructs the answer from a selected lowered catalog and owned rule data.
struct LocalLoad(Mutex<Vec<(Plan, ryo_programs::AdmittedRule, FrozenDictionary, TextId)>>);

impl Load for LocalLoad {
    fn load(&self, req: LoadRequest<'_>) -> ryo_programs::LoadedRules {
        let [ok, bad] = req.packs[0].rules else {
            panic!("two rule sources required")
        };
        let (catalog, admitted, seed, absent) = self.0.lock().unwrap().pop().unwrap();
        let entries = vec![
            ryo_programs::LoadEntry {
                rule: ok.ordinal,
                result: Ok(admitted),
            },
            ryo_programs::LoadEntry {
                rule: bad.ordinal,
                result: Err(RuleRefusal::NoEngineSchema),
            },
        ];
        ryo_programs::LoadedRules {
            programs: loaded_program::programs(seed, absent, vec![catalog], entries),
            refused: vec![ryo_programs::RefusedRule {
                rule: bad.ordinal,
                refusal: RuleRefusal::NoEngineSchema,
            }],
        }
    }
}

/// An external Load can select a base node and a different refused ordinal without a LoadService.
fn local_answers(
    load: LoadRequest<'_>,
    catalog: Plan,
    plan: PreparedProgram,
    seed: FrozenDictionary,
    absent: TextId,
    base: ryo_programs::ProgramBase,
    admission: ryo_programs::Admission,
    ordinary: ryo_programs::RuleCoverage,
) {
    let node = base.node;
    let ok = load.packs[0].rules[0].ordinal;
    let bad = load.packs[0].rules[1].ordinal;
    let entry = ryo_programs::AdmittedRule {
        plan,
        bases: Box::new([base]),
        hosted: Box::new([]),
        admission,
        coverage: vec![(BindingSlice::Ordinary, ordinary)],
    };
    let loaded = LocalLoad(Mutex::new(vec![(catalog, entry, seed, absent)])).load(load);
    assert_eq!(loaded_program::bases(&loaded.programs, ok)[0].node, node);
    assert_eq!(*loaded_program::admission(&loaded.programs, ok), admission);
    assert_eq!(loaded_program::absent_word(&loaded.programs), absent);
    assert_eq!(loaded.refused.len(), 1);
    assert_eq!(loaded.refused[0].rule, bad);
    assert!(matches!(
        loaded.refused[0].refusal,
        RuleRefusal::NoEngineSchema
    ));
}

/// Bind receives the locally selected relation scope (check_session.rs:642).
#[derive(Clone, Copy)]
struct LocalCatalog(ryo_relations::Relation, ryo_relations::RowScope);

impl ryo_relations::Catalog for LocalCatalog {
    fn all(&self) -> &'static [ryo_relations::Relation] {
        unreachable!("unexpected catalog query: all")
    }
    fn column_name(&self, _: ryo_relations::Column) -> ryo_relations::NameRef<'static> {
        unreachable!("unexpected catalog query: column_name")
    }
    fn column_named(
        &self,
        _: ryo_relations::Relation,
        _: ryo_relations::NameRef<'_>,
    ) -> ryo_relations::ColumnLookup {
        unreachable!("unexpected catalog query: column_named")
    }
    fn columns(&self, _: ryo_relations::Relation) -> &'static [ryo_relations::Column] {
        unreachable!("unexpected catalog query: columns")
    }
    fn covers_own_tree_for(
        &self,
        _: ryo_relations::Relation,
        _: ryo_relations::Expansions,
    ) -> ryo_relations::TreeCoverage {
        unreachable!("unexpected catalog query: covers_own_tree_for")
    }
    fn effective_extent(
        &self,
        _: ryo_relations::NodeExtent,
        _: ryo_relations::Expansions,
    ) -> ryo_relations::NodeExtent {
        unreachable!("unexpected catalog query: effective_extent")
    }
    fn fact_form(&self, _: ryo_relations::Relation) -> ryo_relations::FactForm {
        unreachable!("unexpected catalog query: fact_form")
    }
    fn host_cell_kind(&self, _: ryo_relations::HostKind) -> ryo_table::CellKind {
        unreachable!("unexpected catalog query: host_cell_kind")
    }
    fn is_key(&self, _: ryo_relations::Column) -> ryo_relations::ColumnKeyness {
        unreachable!("unexpected catalog query: is_key")
    }
    fn key_columns(&self, _: ryo_relations::Relation) -> &'static [ryo_relations::Column] {
        unreachable!("unexpected catalog query: key_columns")
    }
    fn kind(&self, _: ryo_relations::Column) -> ryo_table::CellKind {
        unreachable!("unexpected catalog query: kind")
    }
    fn kinds(&self, _: ryo_relations::Relation) -> &'static [ryo_table::CellKind] {
        unreachable!("unexpected catalog query: kinds")
    }
    fn name(&self, _: ryo_relations::Relation) -> ryo_relations::NameRef<'static> {
        unreachable!("unexpected catalog query: name")
    }
    fn number_of(&self, _: ryo_relations::Relation) -> ryo_table::Count {
        unreachable!("unexpected catalog query: number_of")
    }
    fn relation_named(&self, _: ryo_relations::NameRef<'_>) -> ryo_relations::RelationLookup {
        unreachable!("unexpected catalog query: relation_named")
    }
    fn relation_of(&self, _: ryo_relations::Column) -> ryo_relations::Relation {
        unreachable!("unexpected catalog query: relation_of")
    }
    fn scope_of(&self, relation: ryo_relations::Relation) -> ryo_relations::RowScope {
        assert_eq!(relation, self.0);
        self.1
    }
    fn tree_reading(&self, _: ryo_relations::Relation) -> ryo_relations::TreeReading {
        unreachable!("unexpected catalog query: tree_reading")
    }
}

/// BindService accepts caller-local collaborators and publishes a project-base refusal at the attempted binding.
struct TestBindEnv;
impl BindEnv for TestBindEnv {
    type Lower = LocalLower;
    type Prepare = LocalPrepare;
    type Catalog = LocalCatalog;
    type Instruments = LocalEvents;
}

/// Exercise the programs entry point on an unclaimed file with a reached project-only base.
fn project_base_refusal(
    programs: &Programs,
    request: BindRequest<'_>,
    relation: ryo_relations::Relation,
) {
    let binding = request.bindings[0].binding;
    let rule = request.bindings[0].rule;
    let service = BindService::<TestBindEnv>::new(
        LocalLower,
        LocalPrepare(Mutex::new([Ok(PreparedProgram::default())].into())),
        LocalCatalog(relation, ryo_relations::RowScope::Project),
        LocalEvents::default(),
    );
    let bound = service.bind(programs, request, &mut LocalWords::default());
    assert!(matches!(
        bound_program::reads(&bound, binding),
        Err(RuleRefusal::ProjectFacts { .. })
    ));
    assert!(!bound_program::bindings(&bound, rule).contains(&binding));
}

/// A module refusal preserves its source identity for the caller of Load.
fn fragment_refusal(failed: ryo_ryoql::UnreadFragment) {
    let source = failed.id.clone();
    let RuleRefusal::Module(error) = RuleRefusal::Module(failed) else {
        unreachable!()
    };
    assert_eq!(error.id, source);
}

/// Lend the open emit for an admitted binding and the closed descriptor of its own load rule.
fn publication_inputs<'a>(
    p: &'a Programs,
    bound: &'a BoundPrograms,
    rule: RuleOrdinal,
    binding: BindingNumber,
) -> Result<(&'a ryo_programs::BoundEmit, &'a ryo_plan::PlanEmit), &'a RuleRefusal> {
    bound_program::reads(bound, binding)?;
    assert!(bound_program::bindings(bound, rule).contains(&binding));
    Ok((bound_program::emit(bound, binding), loaded_program::emit(p, rule)))
}
