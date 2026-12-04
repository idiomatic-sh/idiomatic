// Compile probes of domain/programs: its listed interface used the way the moved code uses it.
use ryo_operators::{HostedNumber, OperatorFault, PlanNodeId, Prepare, PreparedProgram, RuleOrdinal, StepNumber};
use ryo_plan::{GivenBase, Lower, Plan, WorkerRule};
use ryo_programs::{
    Admission, BoundPrograms, HostFiles, HostSlicing, InputSource, InventoryNeed, LayoutUse, Programs, RuleRefusal,
};
use ryo_relations::{Terms, TermsService};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern, TextBytes};

/// Finding 1 and ledger L24 (proof): the cross-file run reads a rule's own load-time plan and the host relations it
/// names from `Programs` alone (mirrors `let plan = &self.schedule.programs[rule].as_ref().unwrap().plan;`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:782).
fn r(p: &Programs, o: RuleOrdinal) -> usize {
    p.plan(o).demands().len() + p.hosted(o).len()
}

/// Ledger L24: load prepares each rule's own plan alone, with no base given (build 139 aliases nothing at load),
/// lending its own load dictionary to `Prepare::prepare` inside `Lower::logical`, then freezes that dictionary into the
/// seed every worker copies (mirrors
/// `let executor_plan = super::finish::from_typed(plan.clone());` @2a207464c:crates/ryo/crates/executor/src/lower.rs:244).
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
            let alone = [WorkerRule { rule: *rule, given: Vec::new() }];
            lower.logical(plan, &alone, |logical, _nodes| prepare.prepare(logical, &mut words))
        })
        .collect();
    (plans, words.freeze())
}

/// Ledger L63 and L60: load seeds the frozen words with relations' declared terms through the stateless unit service,
/// named where called (mirrors `for (raw, text) in ryo_relations::domain::terms::service::declared_terms() {`
/// @2a207464c:crates/ryo/crates/executor/src/reader.rs:44).
fn seed_terms(words: &mut Dictionary) -> usize {
    TermsService::default()
        .declared_terms()
        .map(|term| words.intern(TextBytes(term.text.0.as_bytes())))
        .count()
}

/// Finding 7 and PM ruling R1: `Bind::bind` gives each rule its host and layout bases (one alias each, build 139's
/// `ReaderPlan::add`) and lends the worker's dictionary on to `Prepare::prepare` within its own call, through
/// `Lower::logical`'s continuation, keeping nothing (mirrors `let mut b = bind(&mut registry, program, parser,
/// &mut run, tables,` @2a207464c:crates/ryo/crates/executor/src/check_session.rs:979).
fn bind_chain<L: Lower, P: Prepare>(
    lower: &L,
    prepare: &P,
    plan: &Plan,
    rules: Vec<(RuleOrdinal, Vec<GivenBase>)>,
    words: &mut impl Intern,
) -> Result<PreparedProgram, OperatorFault> {
    let bound: Vec<WorkerRule> = rules.into_iter().map(|(rule, given)| WorkerRule { rule, given }).collect();
    lower.logical(plan, &bound, |logical, _nodes| prepare.prepare(logical, words))
}

/// Finding 5 and ledger L27 (proof): a refusal prints build 139's sentence, clones out of `Programs` into a worker's
/// `BoundPrograms`, and is an error that crosses threads (mirrors `Self::UnknownRelation { name } => write!(f, "no
/// reader declares file relation {name}"),` @2a207464c:crates/ryo/crates/executor/src/check_session/refusal.rs:43).
fn s(e: &RuleRefusal) -> String {
    fn error<E: std::error::Error + Clone + Send + Sync + 'static>(e: &E) -> E {
        e.clone()
    }
    error(e).to_string()
}

/// Finding 8 and ledger L63: lint's admission reads the flags `load` computed, by rule, to choose closed or per-file
/// work and to refuse (mirrors `if class.sliced_host {` @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:274).
fn admission_work(p: &Programs, o: RuleOrdinal) -> usize {
    let Admission { file_cells, sliced_host, file_inventory, layout } = *p.admission(o);
    let keyed = match file_cells {
        HostFiles::Keyed => 8,
        HostFiles::Unkeyed => 0,
    };
    let settled = match sliced_host {
        HostSlicing::Sliced => 1,
        HostSlicing::Unsliced => 0,
    };
    let inventory = match file_inventory {
        InventoryNeed::Needed => 2,
        InventoryNeed::Unneeded => 0,
    };
    let sliced = match layout {
        LayoutUse::Proved => 4,
        LayoutUse::Unproved => 0,
    };
    settled + inventory + sliced + keyed
}

/// Ledger L72 (proof): lint's inventory fallback reads `file_cells` (mirrors `(!class.file_cells && (!req.files.is_empty()
/// || !class.file_inventory)).then(|| {` @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:319).
fn a(x: &Admission) -> HostFiles {
    x.file_cells
}

/// Finding 3 and ledger L63: the worker reads where each input comes from; a host relation is filled by its number and
/// a project-scope relation by its name, with no host table or layout handed to `bind` (mirrors
/// `let tables = host(binding, &mut run)?;` @2a207464c:crates/ryo/crates/executor/src/check_session.rs:957).
fn input_numbers(bound: &BoundPrograms, inputs: &[ryo_operators::RelationInput]) -> Vec<HostedNumber> {
    inputs
        .iter()
        .filter_map(|input| match bound.input(*input) {
            InputSource::Hosted(number) => Some(number),
            InputSource::Filled(_) | InputSource::Named(_) | InputSource::Project(_) | InputSource::Absent => None,
        })
        .collect()
}

/// Ledger L47: the screen maps a cut step of a rule's own plan to the worker's merged node (mirrors
/// `let (plan, supplied) = merged.finish();` @2a207464c:crates/ryo/crates/executor/src/check_session.rs:989).
fn step_node(bound: &BoundPrograms, rule: RuleOrdinal, step: StepNumber) -> PlanNodeId {
    bound.node(rule, step)
}

/// `Programs` is shared by every worker and the cross-file run (its listing's compile-time assertion; mirrors
/// `pub struct Program {` @2a207464c:crates/ryo/crates/executor/src/check_session.rs:56).
fn shared() {
    fn assert_shared<T: Send + Sync + Clone>() {}
    assert_shared::<Programs>();
}

/// Finding 6, ledger L63 and L72 (proof): when the merged program faults, bind holds a prepared program of no node, made
/// by operators' `Default`, and every rule of the binding answers the fault (mirrors `let mut exec = Exec::new(&plan);`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:990).
fn failed_prepare(fault: OperatorFault, rules: &[RuleOrdinal]) -> (PreparedProgram, Vec<(RuleOrdinal, RuleRefusal)>) {
    let refused = rules.iter().map(|rule| (*rule, RuleRefusal::Operator(fault.clone()))).collect();
    (PreparedProgram::default(), refused)
}

/// Ledger L76 (b) (proof): `Bind::bind` hands plan the worker's rules as `WorkerRule`s, each with its given bases (one
/// alias per distinct host table and per layout part; mirrors `let alias = self.hosts.entry(Rc::clone(table)).or_insert_with(|| {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/shared.rs:20).
fn w(r: &[WorkerRule]) -> usize {
    r.iter().map(|rule| rule.given.len()).sum::<usize>() + r.len()
}
