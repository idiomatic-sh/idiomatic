// Compile probes of domain/operators: its listed interface used the way the moved code uses it.
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use ryo_operators::{
    compare::service::{self as comparisons, CompareService},
    kernels::service::KernelsService,
    operator_catalog::service as catalog,
    prepare::service::{self as planning, PrepareService},
    run::service::{self as running, RunService},
    stops::service::StopsService,
    BoundObservationPlace, CapturePath, Demand, FactRows, FileBuffers, FrontierPlace, HeldRows, HostedNumber,
    KernelPrepare, OpenFileBytes, OperatorFault, ParameterName, PlanInputs, PlanNodeId,
    PreparedProgram, PreparedStep, RelationInput, RenderOutcome, RenderRequest, RenderRows, Resources, Run, RunPhase,
    WithheldInput,
};
use ryo_symbols::{Dictionary, Intern, Lookup, TextBytes, TextId};
use ryo_table::{CellWord, ColumnNumber, Position, Shape, StoredRead, TableRead, TableWrite, Tables};
use ryo_tree::{KindBits, TreeRead};

/// Finding 24 and L22: the driver obtains a context-dependent node recipe at first ask, once per
/// worker for a context-dependent recipe, through the kernel set it holds, with the input shapes the plan gives and the worker's dictionary from
/// `Resources::symbols`, and keeps it for the next file (mirrors
/// `pub fn sel(&mut self, run: &mut Run, node: usize) -> R<Rc<SelPlan>> {` @2a207464c:crates/ryo/crates/executor/src/finish.rs:1587,
/// whose `if let Some(sp) = &self.sels[node]` returns the kept form): a second ask binds nothing.
fn bound_at_first_ask<K: KernelPrepare, R: Resources>(
    kernels: &K,
    plan: &PreparedProgram,
    node: PlanNodeId,
    resources: &mut R,
    kind_words: &[CellWord],
    input_shapes: &[&Shape],
    kept: &mut HashMap<PlanNodeId, PreparedStep>,
) -> Result<(), OperatorFault> {
    if kept.contains_key(&node) {
        return Ok(());
    }
    let step = kernels.prepare(plan, node, input_shapes, kind_words, resources.symbols())?;
    kept.insert(node, step);
    Ok(())
}

/// Finding 24, M1.74 (kernel injection): the edge builds the kernel set over the comparisons and
/// hands it to the run, which is `Run<S>` for any store and `Sync` for every worker (mirrors
/// `let mut exec = Exec::new(&plan);` @2a207464c:crates/ryo/crates/executor/src/check_session.rs:990, whose `sel`
/// binds through the worker's `Run`, finish.rs:386-408).
fn composed_run<S: Tables>() -> impl Run<S> + Send {
    let kernels = KernelsService::new(CompareService::new(LocalOff), LocalOff);
    RunService::new(kernels.clone(), StopsService::new(LocalOff), LocalOff)
}

/// Review finding 2 and ledger L23: the driver turns the tree's kind codes into words through `PlanInputs` and makes
/// the reverse word-to-codes set once, at first ask (mirrors
/// `pub fn kind_codes(run: &Run) -> &FxHashMap<u32, Box<[u16]>> {` @2a207464c:crates/ryo/crates/executor/src/finish.rs:3507).
fn kind_codes<S: Tables, P: PlanInputs<S>>(inputs: &P, codes: &mut HashMap<CellWord, Vec<KindBits>>) -> usize {
    if codes.is_empty() {
        for (code, word) in inputs.kind_words().iter().enumerate() {
            let kind = KindBits::from(u16::try_from(code).unwrap_or(u16::MAX));
            codes.entry(*word).or_default().push(kind);
        }
    }
    let tree = inputs.tree();
    let root = tree.kind_of(Position::from(0));
    let word = inputs.kind_words().get(usize::from(u16::from(root))).copied().unwrap_or_default();
    codes.get(&word).map_or(0, Vec::len) + match inputs.field_words() {
        ryo_operators::FieldWords::Fixed(words) | ryo_operators::FieldWords::File(words) => words.len(),
    }
}

/// Findings 6–7, ledger L25: after a rule's fault in a file the file's frame is dropped and the request
/// released, and the cross-file run releases each request (mirrors
/// `if value.is_err() { frame = None; exec.release_request(); }` @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1579):
/// `run` answers the fault, then `request_ended`.
fn after_a_fault<S: Tables, X: Run<S>, P: PlanInputs<S>, R: Resources>(
    run: &X,
    plan: &PreparedProgram,
    emits: &[PlanNodeId],
    buffers: &mut FileBuffers<S>,
    inputs: &mut P,
    resources: &mut R,
) -> usize {
    let mut faults = 0;
    for node in emits {
        if run.run(plan, *node, buffers, inputs, resources).is_err() {
            faults += 1;
            running::ended(buffers);
            running::request_ended(buffers);
            assert!(matches!(running::table(buffers, *node), ryo_operators::NodeTable::Absent));
        }
    }
    faults
}

/// Ledger L7 (consumed): a file's population share is read with the step's prepared shape (mirrors
/// `if !input.agrees(&sc.names,&sc.tys) {` @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:78).
fn population_share<S: Tables>(
    buffers: &mut FileBuffers<S>,
    shape: &Shape,
    packed: &[&S::Packed],
) -> Result<S::Table, ryo_table::TableError> {
    let prepared = running::prepare(buffers, shape);
    running::population(buffers, &prepared, packed)
}

/// Private word slots for tests that receive the lookup and intern traits.
#[derive(Default)]
struct LocalWords {
    /// Ordinary and reserved spellings in lookup order.
    slots: Vec<Vec<u8>>,
    /// Only ordinary insertions participate in find.
    ordinary: HashMap<Vec<u8>, TextId>,
}

impl Lookup for LocalWords {
    fn count(&self) -> ryo_symbols::TextCount { (self.slots.len() as u64).into() }
    fn find(&self, bytes: TextBytes<'_>) -> ryo_symbols::TextLookup {
        match self.ordinary.get(<&[u8]>::from(bytes)) {
            Some(&id) => ryo_symbols::TextLookup::Found(id),
            None => ryo_symbols::TextLookup::Missing,
        }
    }
    fn text(&self, id: TextId) -> TextBytes<'_> {
        self.slots[u32::from(id) as usize].as_slice().into()
    }
}

impl Intern for LocalWords {
    fn reserve(&mut self, bytes: TextBytes<'_>) -> TextId {
        let id = TextId::from(u32::try_from(self.slots.len()).expect("word id"));
        self.slots.push(<&[u8]>::from(bytes).to_vec());
        id
    }
    fn intern(&mut self, bytes: TextBytes<'_>) -> TextId {
        if let ryo_symbols::TextLookup::Found(id) = self.find(bytes) { return id; }
        let id = self.reserve(bytes);
        self.ordinary.insert(<&[u8]>::from(bytes).to_vec(), id);
        id
    }
    fn intern_all<B: AsRef<[u8]>, E>(&mut self, input: impl IntoIterator<Item = Result<B, E>>,
        mut emit: impl FnMut(TextId)) -> Result<(), E> {
        for word in input { emit(self.intern(word?.as_ref().into())); }
        Ok(())
    }
}

/// Ledger L26 (owned): plan keys a rule's parameters in a `BTreeMap` by `ParameterName` (mirrors
/// `parameters: BTreeMap::new(),` @2a207464c:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/schemas.rs:85).
fn ordered_parameters() -> usize {
    let mut parameters = BTreeMap::new();
    let name = ParameterName::from(String::from("limit"));
    parameters.insert(name.clone(), 7_usize);
    parameters[&name]
}

/// Findings 9,23, M1.32: `PlanInputs<S>` is implemented by application/execute and application/project: an implementer with a shared word
/// table (`Arc`), a per-file fact map (`HashMap`) and a lock on the host rows (`Mutex`) writes it in safe Rust (mirrors
/// `pub fn load_fact(&mut self, f: &mut File<'_>, run: &mut Run, p: &mut dyn Provider, nat: Native) -> R<()> {`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:2438).
struct FileInputs<S: Tables> {
    /// The file's tree, read in place.
    tree: LocalTree,
    /// The declared single-word fact shape.
    shape: Shape,
    /// The binding’s supplied tables, independent of host declarations.
    supplied: Vec<S::Table>,
    /// The relations filled in this file, by input number.
    facts: HashMap<RelationInput, S::Table>,
    /// The host rows of the request, shared with the cross-file run.
    hosted: Arc<Mutex<HashMap<HostedNumber, S::Table>>>,
    /// The bound language's kind words, shared by the worker's files.
    kinds: Arc<Vec<CellWord>>,
    /// The bound language's field words.
    fields: Vec<CellWord>,
    /// Pending provider refusals allow the stop caller and the ordinary retry to see different results.
    refusals: std::collections::VecDeque<OperatorFault>,
    /// Count provider attempts to prove successful slots are reused.
    attempts: usize,
    /// The open file's File cell.
    file: CellWord,
}

impl<S: Tables> PlanInputs<S> for FileInputs<S> {
    type Tree = LocalTree;
    fn facts(&self, relation: RelationInput) -> FactRows<S::Table> {
        self.facts.get(&relation).map_or_else(
            || FactRows::Refused(OperatorFault::Fill(ryo_operators::FillMessage::from(String::from("missing fact")))),
            |table| FactRows::Lent(table.clone()),
        )
    }
    fn fill(&mut self, relation: RelationInput, _demand: &Demand, buffers: &mut FileBuffers<S>,
        words: &mut Dictionary) -> Result<(), OperatorFault> {
        if !self.facts.contains_key(&relation) {
            self.attempts += 1;
            if let Some(error) = self.refusals.pop_front() { return Err(error); }
            let word = words.intern(TextBytes::from(&b"filled"[..]));
            let shape = running::prepare(buffers, &self.shape);
            let mut writer = running::write(buffers, &shape, ryo_table::RowCount::from(1));
            writer.row(&[CellWord::from(u64::from(u32::from(word)))]);
            self.facts.insert(relation, writer.finish());
        }
        Ok(())
    }
    fn native_extent(&self, _: RelationInput) -> ryo_operators::NativeExtent {
        ryo_operators::NativeExtent::Filled
    }
    fn text_kinds(&self) -> &[ryo_operators::TextCarriage] { &[] }
    fn supplied(&self, address: ryo_operators::InputNumber) -> HeldRows<S::Table> {
        self.supplied.get(usize::from(address)).map_or_else(
            || HeldRows::Withheld(WithheldInput::from(0)),
            |table| HeldRows::Held(table.clone()),
        )
    }
    fn frontier(&self, _place: FrontierPlace) -> HeldRows<S::Table> {
        HeldRows::Withheld(WithheldInput::from(0))
    }
    fn hosted(&self, number: HostedNumber) -> HeldRows<S::Table> {
        let held = self.hosted.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        held.get(&number).map_or(HeldRows::Withheld(WithheldInput::from(u32::from(number))), |table| HeldRows::Held(table.clone()))
    }
    fn observation(&self, _place: BoundObservationPlace) -> HeldRows<S::Table> {
        HeldRows::Withheld(WithheldInput::from(0))
    }
    fn tree(&self) -> &Self::Tree {
        &self.tree
    }
    fn phase(&self) -> RunPhase<'_> {
        RunPhase::File(self.file)
    }
    fn kind_words(&self) -> &[CellWord] {
        &self.kinds
    }
    fn field_words(&self) -> ryo_operators::FieldWords<'_> {
        ryo_operators::FieldWords::File(&self.fields)
    }
}

/// Findings 10,11,28: `Resources` is implemented by application/execute and application/project: the file's bytes, the paths and the
/// worker's dictionary, lent per kernel run (mirrors `pub fn sym(&mut self, t: &[u8]) -> u32 {`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:360).
struct FileResources {
    /// The open file's bytes.
    source: Vec<u8>,
    /// The project's paths, by File cell.
    paths: Arc<Vec<Arc<std::path::Path>>>,
    /// The worker's dictionary layer.
    words: Dictionary,
    /// Identity reserved by this load.
    absent: TextId,
}

impl Resources for FileResources {
    fn path(&self, word: CellWord) -> TextBytes<'_> {
        let at = usize::try_from(u64::from(word)).unwrap_or(usize::MAX);
        TextBytes::from(self.paths.get(at).map_or(&[][..], |path| path.as_os_str().as_encoded_bytes()))
    }
    fn capture_path(&self, file: CellWord) -> Result<CapturePath, OperatorFault> {
        let index = usize::try_from(u64::from(file)).map_err(|_| OperatorFault::UnboundCaptureFile)?;
        self.paths.get(index).cloned().map(running::capture_path).ok_or(OperatorFault::UnboundCaptureFile)
    }
    fn absent_word(&self) -> TextId { self.absent }
    type Render<'a> = &'a mut FileResources;
    fn renderer(&mut self) -> Self::Render<'_> { self }
    fn source(&self) -> OpenFileBytes<'_> {
        OpenFileBytes::from(self.source.as_slice())
    }
    fn symbols(&mut self) -> &mut Dictionary {
        &mut self.words
    }
}

/// The file adapter keeps the same provider bytes and mutable run words throughout one render step.
impl RenderRows for &mut FileResources {
    fn render<'a>(&mut self, requests: impl Iterator<Item = RenderRequest<'a>>,
        mut emit: impl FnMut(RenderOutcome) -> Result<(), OperatorFault>) -> Result<(), OperatorFault> {
        for request in requests {
            let outcome = match request.context.as_ref() {
                "skip" => RenderOutcome::NotApplicable,
                "source" => RenderOutcome::Rendered(self.words.intern(self.source.as_slice().into())),
                other => return Err(OperatorFault::RenderRefused {
                    refusal: ryo_operators::RenderRefusal::from(format!("unknown render context {other}")),
                }),
            };
            emit(outcome)?;
        }
        Ok(())
    }
}

/// Ledger L72 (b) (owned): the plan a bind holds when its prepare faulted is the empty program, and every read of it
/// answers empty (programs' `BoundPrograms::plan()`, L63; build 139 binds with no fault,
/// `let mut exec = Exec::new(&plan);` @2a207464c:crates/ryo/crates/executor/src/check_session.rs:990).
fn empty_program() {
    let empty = PreparedProgram::default();
    assert!(planning::demands(&empty).is_empty() && planning::refused(&empty).is_empty());
}

/// Ledger L81 (owned): a render the language cannot prove keeps its reason (mirrors
/// `l::RenderOutcome::Unsupported(reason) => Err(format!("unresolved render in {context}: {}", reason.0)),`
/// @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:484).
fn render_reason(outcome: &RenderOutcome, expected: u8) -> bool {
    matches!(outcome, RenderOutcome::Unsupported(reason) if u8::from(*reason) == expected)
}

/// Ledger L81 (owned): the render-syntax kernel turns the outcome into the node's fault and prints build 139's text
/// (mirrors the same line, packet.rs:484).
fn unsupported_render(outcome: &ryo_operators::RenderOutcome, context: &ryo_operators::RenderContext) -> String {
    match outcome {
        ryo_operators::RenderOutcome::Unsupported(reason) => {
            let fault = OperatorFault::UnsupportedRender { context: context.clone(), reason: *reason };
            let message = fault.to_string();
            assert_eq!(message, format!("unresolved render in {}: {}", context.as_ref(), u8::from(*reason)));
            message
        }
        ryo_operators::RenderOutcome::NotApplicable | ryo_operators::RenderOutcome::Rendered(_) => String::new(),
    }
}

/// Findings 1, 18 and 21, session.rs:48,135. The output handle survives mutable publication, packing and reseeding.
fn outputs<S: Tables>(
    run: &impl Run<S>, plan: &PreparedProgram, node: PlanNodeId, buffers: &mut FileBuffers<S>,
    inputs: &mut impl PlanInputs<S>, resources: &mut impl Resources, origin: CellWord,
    columns: Vec<ryo_table::PackedColumn>, publish: impl FnOnce(&S::Table, &mut FileBuffers<S>),
) -> Result<(), Box<dyn std::error::Error>> {
    run.run(plan, node, buffers, inputs, resources)?;
    if let ryo_operators::NodeTable::Materialized(table) = running::table(buffers, node) {
        publish(&table, buffers);
        let _packed = ryo_table::PackTables::pack(buffers, &table, origin, columns)?;
        running::seed(buffers, node, table);
    }
    Ok(())
}

/// W7, check_session.rs:1555–1559,1596. A restricted evaluation returns its result after restoring shared rows.
fn restricted_frame<S: Tables>(
    buffers: &mut FileBuffers<S>, node: PlanNodeId, run: &impl Run<S>, plan: &PreparedProgram,
    inputs: &mut impl PlanInputs<S>, resources: &mut impl Resources,
) -> Result<(), OperatorFault> {
    use ryo_operators::NodeTable;
    // The unrestricted binding has already materialized this nonconstant node on the current file.
    let NodeTable::Materialized(shared) = running::table(buffers, node) else { panic!("expected shared rows") };
    let result = running::with_restricted_frame(buffers, |private| {
        assert!(matches!(running::table(private, node), NodeTable::Absent));
        run.run(plan, node, private, inputs, resources)
    });
    let NodeTable::Materialized(restored) = running::table(buffers, node) else { panic!("expected restored rows") };
    assert_eq!(running::same_rows(buffers, &shared, &restored), ryo_table::PopulationEquality::Same);
    result
}

/// Findings 5–6, session.rs:47 and subject_scope.rs:108. Declare distinct emit subjects and protect carried keys.
fn closed<S: Tables>(logical: &mut ryo_operators::LogicalProgram<'_>, buffers: &mut FileBuffers<S>,
    frontier: PlanNodeId, rule: ryo_operators::RuleOrdinal, columns: [ColumnNumber; 2], table: S::Table) {
    for column in columns { planning::emit(logical, rule, frontier, column); }
    planning::subject(logical, frontier, ryo_operators::SubjectScope::AdmittedBy(columns[0]));
    running::protect(buffers, &[frontier]);
    running::seed(buffers, frontier, table);
}

/// Finding 8, pair_summary.rs:1272,1356,1494. Read selected values, tested conditions and literal-row emptiness.
fn payload(items: &ryo_operators::SharedItems, expr: &ryo_operators::SharedExpression,
    rows: &ryo_operators::SharedRows) -> (usize, bool, bool) {
    let columns = catalog::items(items).iter().filter(|item| matches!(item.value, ryo_operators::PlanExpression::Column(_)));
    (columns.count(), matches!(comparisons::expression(expr), ryo_operators::PlanExpression::Or(_)), catalog::arguments(rows).rows.is_empty())
}

/// Findings 9 and 23, finish.rs:2448. Translate through the unique run dictionary and inspect the first filled cell.
fn fill_word<S: Tables>(inputs: &mut FileInputs<S>, resources: &mut impl Resources,
    relation: RelationInput, demand: &Demand, buffers: &mut FileBuffers<S>) -> Result<(), OperatorFault> {
    inputs.fill(relation, demand, buffers, resources.symbols())?;
    match inputs.facts(relation) {
        FactRows::Refused(e) => Err(e),
        FactRows::Lent(table) => {
            let reader = running::read(buffers, &table);
            let id = resources.symbols().intern(TextBytes::from(&b"filled"[..]));
            assert_eq!(reader.cell(ryo_table::RowNumber::from(0), ColumnNumber::from(0)),
                CellWord::from(u64::from(u32::from(id))));
            Ok(())
        }
    }
}

/// P1.6, antijoin_kernel.rs:130-133. One detached traversal enters the recursive right probe.
fn probe_keys<S: Tables>(store: &mut S, left: &ryo_operators::NodeTable<S::Table>, key: ColumnNumber, right_key: ColumnNumber,
    open_right_view: impl FnOnce(&mut S) -> Result<S::Table, OperatorFault>) -> Result<usize, OperatorFault> {
    // The keyed branch recurses once after detaching the keys. The supplied right input is an indexed base view.
    fn probe<S: Tables>(store: &mut S, keys: S::DistinctKeys, column: ColumnNumber,
        open_view: impl FnOnce(&mut S) -> Result<S::Table, OperatorFault>) -> Result<usize, OperatorFault> {
        let view = open_view(store)?;
        let reader = store.read(&view);
        let mut hits = 0;
        for word in keys {
            hits += reader.rows_of(column, word).0.len();
        }
        Ok(hits)
    }
    let ryo_operators::NodeTable::Materialized(left) = left else { return Ok(0) };
    let keys = store.each_key(left, key);
    probe(store, keys, right_key, open_right_view)
}

/// M1.60,63, finish.rs:277. A missing name retains both the requested name and the ordered input shape.
fn missing_column() {
    use ryo_table::{CellKind, ColumnName, ShapeColumn};
    let shape = Shape::from(vec![ShapeColumn { name: ColumnName::from(String::from("b")), kind: CellKind::Symbol }]);
    let op = OperatorFault::NoColumnNamed { name: ColumnName::from(String::from("a")), shape };
    assert_eq!(op.to_string(), r#"no column a in ["b"]"#);
}

/// Findings 4,24, M1.74, worker_schemas.rs:136. A configured kernel set prepares the shared graph.
fn shared_recipe<K: KernelPrepare>(kernels: K, program: &ryo_operators::LogicalProgram<'_>, kind_words: &[CellWord], words: &mut LocalWords)
    -> Result<PreparedProgram, OperatorFault> {
    use ryo_operators::Prepare;
    let service = PrepareService::new(kernels.clone(), LocalOff);
    service.prepare(program, kind_words, words)
}

/// Finding 25, pair_summary/regexes.rs:83. A shareable comparison service tests one compiled disjunction.
fn grouped<C: ryo_operators::Compare + Send + Sync>(compare: &C, patterns: &[ryo_operators::LiteralText],
    text: TextBytes<'_>) -> Result<ryo_operators::PredicateOutcome, OperatorFault> {
    Ok(comparisons::holds(&compare.bind_globs(patterns)?, text))
}

/// Unit and benchmark kit for the unmeasured path.
#[derive(Clone, Copy)]
struct LocalOff;

impl instrumentation::Instruments for LocalOff {
    type Start = ();
    fn enter(&self, _: instrumentation::PointName) {}
    fn leave(&self, _: (), _: &[instrumentation::MeasurementCount]) {}
    fn outcome(&self, _: instrumentation::PointName, _: instrumentation::OutcomeName) {}
}

/// The local instrument records complete spans so a test can check point names and row counts.
#[derive(Clone, Default)]
struct LocalInstruments(Arc<Mutex<Vec<PointEvent>>>);

/// A measured call can enter, leave with row counts, or report an outcome.
#[derive(Debug, PartialEq, Eq)]
enum PointEvent {
    /// Marks the opening of a span.
    Enter(instrumentation::PointName),
    /// Retains the opening point and both row counts.
    Leave(instrumentation::PointName, Vec<instrumentation::MeasurementCount>),
    /// Retains the point that made the decision and its answer.
    Outcome(instrumentation::PointName, instrumentation::OutcomeName),
}

impl instrumentation::Instruments for LocalInstruments {
    type Start = instrumentation::PointName;
    fn enter(&self, point: Self::Start) -> Self::Start {
        self.0.lock().unwrap().push(PointEvent::Enter(point));
        point
    }
    fn leave(&self, point: Self::Start, counts: &[instrumentation::MeasurementCount]) {
        self.0.lock().unwrap().push(PointEvent::Leave(point, counts.to_vec()));
    }
    fn outcome(&self, point: Self::Start, outcome: instrumentation::OutcomeName) {
        self.0.lock().unwrap().push(PointEvent::Outcome(point, outcome));
    }
}

/// M1.3 and M1.5, finish.rs:1978. Drive a run with local instruments and verify its enclosing span.
fn points<S: Tables>(plan: &PreparedProgram, node: PlanNodeId, buffers: &mut FileBuffers<S>,
    inputs: &mut impl PlanInputs<S>, resources: &mut impl Resources) -> Result<(), OperatorFault> {
    let kit = LocalInstruments::default();
    let kernels = KernelsService::new(CompareService::new(kit.clone()), kit.clone());
    RunService::new(kernels, StopsService::new(kit.clone()), kit.clone()).run(plan, node, buffers, inputs, resources)?;
    let events = kit.0.lock().unwrap();
    let point = instrumentation::point_literal(b"operators.run");
    assert_eq!(events.first(), Some(&PointEvent::Enter(point)));
    assert!(matches!(events.last(), Some(PointEvent::Leave(name, _)) if *name == point));
    Ok(())
}

/// Findings 2,17, finish.rs:863–898 and cold_test.rs:16. Resolve a live field and classify text separately.
fn field_policy<S: Tables>(inputs: &impl PlanInputs<S>, kind: usize, field: usize)
    -> (Option<CellWord>, bool) {
    use ryo_operators::{FieldWords, TextCarriage};
    let carries = inputs.text_kinds().get(kind) == Some(&TextCarriage::Carries);
    let fields = match inputs.field_words() {
        FieldWords::Fixed(words) | FieldWords::File(words) => words,
    };
    (fields.get(field).copied(), carries)
}

/// Per-file binding, finish.rs:863–898. Compare complete native and supplied rows, including token order.
fn same_binding_rows<S: Tables>(native: &FileBuffers<S>, supplied: &FileBuffers<S>, node: PlanNodeId) {
    use ryo_operators::NodeRows;
    match (running::rows(native, node), running::rows(supplied, node)) {
        (NodeRows::Empty, NodeRows::Empty) => {}
        (NodeRows::Materialized(left), NodeRows::Materialized(right)) => {
            assert_eq!(left.rows(), right.rows());
            assert_eq!(left.width(), right.width());
            for column in 0..usize::from(left.width()) {
                let column = ColumnNumber::from(u32::try_from(column).unwrap());
                assert_eq!(left.kind(column), right.kind(column));
                for row in 0..usize::from(left.rows()) {
                    let row = ryo_table::RowNumber::from(u32::try_from(row).unwrap());
                    assert_eq!(left.cell(row, column), right.cell(row, column));
                }
            }
        }
        _ => panic!("expected matching evaluated results"),
    }
}

/// Findings 5,27 and M1.45, plan_load.rs:60. Preserve written operand order independently of named operands.
fn reversed(catalog: &impl ryo_operators::OperatorCatalog, left: ryo_operators::StepNumber,
    right: ryo_operators::StepNumber, address: ryo_operators::InputNumber) -> ryo_operators::PlanInput<'static> {
    let call = ryo_operators::OperatorCall::Difference(ryo_operators::SetArguments {
        left, right, written_inputs: ryo_operators::StepInputs(vec![right, left]),
    });
    assert_eq!(catalog.inputs(&call).0, [right, left]);
    ryo_operators::PlanInput::Supplied(address)
}

/// Findings 20,29 and M3.26, finish_plans/service.rs:68. Internal Base has a canonical diagnostic spelling.
fn base_word(catalog: &impl ryo_operators::OperatorCatalog) {
    let word = catalog.word(ryo_operators::OperatorName::Base);
    assert_eq!(<&str>::from(word), "base");
    assert!(matches!(catalog.find("base".into()), ryo_operators::OperatorLookup::Unknown));
}

/// Findings 11 and 28, packet.rs:477–484. Borrow the adapter once and publish scalar results until the first fault.
fn render_rows(resources: &mut impl Resources, nodes: &[Position], context: &ryo_operators::RenderContext,
    output: &mut Vec<TextId>) -> Result<(), OperatorFault> {
    let mut renderer = resources.renderer();
    renderer.render(nodes.iter().map(|&node| RenderRequest { node, context }), |outcome| {
        match outcome {
            RenderOutcome::Rendered(word) => output.push(word),
            RenderOutcome::NotApplicable => (),
            RenderOutcome::Unsupported(reason) => return Err(OperatorFault::UnsupportedRender {
                context: context.clone(), reason,
            }),
        }
        Ok(())
    })
}

/// Finding 10, capture.rs:185. An owned path keeps the subject readable while slots enter the live dictionary.
fn checked_path(resources: &mut impl Resources, file: CellWord, output: &mut Vec<TextId>) -> Result<(), OperatorFault> {
    let path = resources.capture_path(file)?;
    let bytes: &[u8] = running::bytes(&path).into();
    if let Ok(subject) = std::str::from_utf8(bytes) {
        resources.symbols().intern_all(subject.split('/').map(|slot| Ok(slot.as_bytes())), |id| output.push(id))?;
    }
    Ok(())
}

/// M1.28, finish.rs:3507-3515. A reader table can index the shared policy by its language contract's ordering and hashing.
fn policy_index(policy: ryo_operators::TextCarriage) {
    let mut ordered = BTreeMap::new();
    let mut hashed = HashMap::new();
    ordered.insert(policy, policy);
    hashed.insert(policy, policy);
    assert_eq!(ordered.get(&policy), hashed.get(&policy));
}

/// M2.94, finish/session.rs:309–395. Exclude incomplete right partitions before ordinary ordered evaluation.
fn exclude<S: Tables>(run: &impl Run<S>, plan: &PreparedProgram, emit: PlanNodeId, files: &[CellWord], expected: CellWord,
    buffers: &mut FileBuffers<S>, inputs: &mut impl PlanInputs<S>, resources: &mut impl Resources)
    -> Result<(), OperatorFault> {
    run.as_of_excluding(plan, emit, files, buffers, inputs, resources)?;
    match running::table(buffers, emit) {
        ryo_operators::NodeTable::Materialized(table) => {
            let reader = running::read(buffers, &table);
            assert_eq!(usize::from(reader.rows()), 1);
            assert_eq!(reader.cell(ryo_table::RowNumber::from(0), ColumnNumber::from(0)), expected);
        }
        _ => panic!("the admitted partition contributes one result"),
    }
    Ok(())
}

/// P1.15, emptyprop.rs:239-247. One no-row leaf with the relation chosen by the prepared record.
struct NoRowsLeaf {
    /// Address of the provider slot checked before materialization.
    relation: RelationInput,
}

impl<S: Tables> ryo_operators::Stops<S> for NoRowsLeaf {
    fn stopped<P: PlanInputs<S>, R: Resources>(&self, _: &PreparedProgram, _: PlanNodeId,
        buffers: &mut FileBuffers<S>, inputs: &mut P, resources: &mut R) -> ryo_operators::StopAnswer {
        use ryo_operators::StopAnswer;
        if let FactRows::Refused(_) = inputs.facts(self.relation) {
            if inputs.fill(self.relation, &Demand::Exists, buffers, resources.symbols()).is_err() {
                return StopAnswer::Proceed;
            }
        }
        match inputs.facts(self.relation) {
            FactRows::Lent(table) if usize::from(running::read(buffers, &table).rows()) == 0 => StopAnswer::Empty,
            _ => StopAnswer::Proceed,
        }
    }
}

/// P1.37, literals/types.rs:55. Type-check the actual Arc payloads used as graph keys.
fn payloads(rows: Arc<ryo_operators::RowsArguments>, items: Arc<[ryo_operators::SelectItem]>) {
    fn key<T: Clone + std::fmt::Debug + Eq + std::hash::Hash>(value: T) {
        assert_eq!(value.clone(), value);
    }
    /// Real shared row backing from finish_plans/arguments/literals/types.rs:55.
    #[derive(Clone, Debug, Eq, PartialEq, Hash)]
    struct Rows(Arc<ryo_operators::RowsArguments>);
    /// Shared projection entries from the source select recipe, read in order by the screen.
    #[derive(Clone, Debug, Eq, PartialEq, Hash)]
    struct Items(Arc<[ryo_operators::SelectItem]>);
    let listed = ryo_operators::SharedRows::from((*rows).clone());
    assert_eq!(catalog::arguments(&listed), rows.as_ref());
    let selected = ryo_operators::SharedItems::from(items.to_vec());
    assert_eq!(catalog::items(&selected), items.as_ref());
    key(Rows(rows));
    key(Items(items));
}

/// P1.2, packet.rs:90-137. Structural validation precedes extent reads and once-only symbol installation.
fn validated<S: Tables>(buffers: &mut FileBuffers<S>, filler: S::Filler, make: impl FnOnce() -> ryo_table::WordMap)
    -> Result<S::Table, ryo_table::TableError> {
    let slot = running::filled(buffers, filler)?;
    let raw = running::raw(buffers, &slot);
    if usize::from(raw.rows()) != 0 { running::bind_words(buffers, &slot, make); }
    Ok(running::bound(buffers, &slot))
}

/// P1.72, finish.rs:2256-2265. Reserve source-width columns even when the output has a computed tail.
fn extend_writer<S: Tables>(buffers: &mut FileBuffers<S>, shape: &S::Prepared, source: &impl TableRead) -> S::Writer {
    running::write_prefix(buffers, shape, source)
}

/// P1.16, finish.rs:2379,2403. Distinct evaluation failures reach the original diagnostics.
fn kernel_faults() {
    assert_eq!(OperatorFault::SourceNotText.to_string(), "a source that is no text");
    assert_eq!(OperatorFault::LiteralRowWidth.to_string(), "literal row width");
}

/// A public caller can distinguish absent DFS order from duplicate ranks and every other fault.
#[test]
fn dfs_failures_remain_distinct_in_an_exhaustive_consumer() {
    fn original_order_error(fault: &OperatorFault) -> Option<&'static str> {
        use OperatorFault as Fault;
        match fault {
            Fault::MissingDfsOrder => Some("ordered-dfs: an edge with no order"),
            Fault::DuplicateDfsOrder => Some("duplicate ordered-dfs order"),
            Fault::SourceNotText | Fault::LiteralRowWidth | Fault::DuplicateOrder | Fault::Interrupted
            | Fault::NoColumnNamed { .. } | Fault::InvalidPattern { .. } | Fault::InvalidSourceMatchSpan
            | Fault::InvalidSpan | Fault::InvalidSpanBounds | Fault::MissingCapture { .. } | Fault::MissingInput
            | Fault::NoSuchColumn { .. } | Fault::NotALattice | Fault::NotRun | Fault::RenderRefused { .. }
            | Fault::ShapeMismatch | Fault::Unbound | Fault::Fill(_) | Fault::UnboundCaptureFile
            | Fault::UnboundCaptureText | Fault::UnboundKey | Fault::UnsupportedRender { .. }
            | Fault::Withheld(_) | Fault::WrongBinding | Fault::WrongOperation | Fault::WrongTest => None,
        }
    }
    for fault in [OperatorFault::MissingDfsOrder, OperatorFault::DuplicateDfsOrder] {
        assert_eq!(original_order_error(&fault), Some(fault.to_string().as_str()));
    }
    assert_eq!(original_order_error(&OperatorFault::DuplicateOrder), None);
}

/// P1.60, finish.rs:2401. A caller-selected literal fixture publishes its actual rows at node zero.
fn fixture_literal(rows: ryo_operators::RowsArguments, rule: ryo_operators::RuleOrdinal, words: &mut LocalWords)
    -> Result<(), OperatorFault> {
    use ryo_operators::{LogicalNode, OperatorCall, PlanInputList, Prepare, StepScope};
    let count = rows.rows.len();
    let call = OperatorCall::Rows(rows.into());
    let mut program = planning::logical_program();
    let node = planning::node(&mut program, LogicalNode { call: &call, inputs: PlanInputList(&[]), scope: StepScope::PerFile });
    planning::emit(&mut program, rule, node, ColumnNumber::from(0));
    let kit = LocalOff;
    let kernels = KernelsService::new(CompareService::new(kit.clone()), kit.clone());
    let graph = PrepareService::new(kernels, kit).prepare(&program, &[], words)?;
    match planning::call(&graph, PlanNodeId::from(0)) {
        ryo_operators::OperatorCall::Rows(args) => assert_eq!(catalog::arguments(args).rows.len(), count),
        _ => panic!("literal fixture must publish rows"),
    }
    Ok(())
}

/// The public caller prepares two literal rows through the real configured kernel set.
#[test]
fn prepared_literal_retains_the_written_call() -> Result<(), OperatorFault> {
    let literals = ["first", "second"].map(|text| ryo_operators::ConstantRow {
        cells: vec![String::from(text).into()],
    });
    fixture_literal(
        ryo_operators::RowsArguments {
            columns: vec![String::from("word").into()],
            rows: Vec::from(literals),
        },
        0.into(),
        &mut LocalWords::default(),
    )
}

/// A local root and its children supply the tree associated with the operators PlanInputs port.
#[derive(Default)]
struct LocalTree {
    /// Node positions in insertion order; all nodes have the same fixture kind and field.
    positions: Vec<Position>,
}

impl ryo_tree::TreeText for LocalTree {
    fn acceptance_of(&self) -> ryo_tree::SyntaxAcceptance {
        ryo_tree::SyntaxAcceptance::Undetermined
    }
    fn decoded_of(&self, _p: ryo_table::Position) -> ryo_tree::TokenText<'_> {
        ryo_tree::TokenText::AsWritten
    }
    fn diagnostics(&self) -> impl Iterator<Item = ryo_tree::Diagnostic<'_>> + '_ {
        std::iter::empty()
    }
    fn embedded_segments(&self) -> impl Iterator<Item = ryo_tree::EmbeddedSpan> + '_ {
        std::iter::empty()
    }
    fn property_of(&self, _p: ryo_table::Position, _id: ryo_tree::PropertyId) -> ryo_tree::PropertyText<'_> {
        ryo_tree::PropertyText::Unrecorded
    }
    fn syntax_error_count(&self) -> ryo_table::Count {
        ryo_table::Count::from(0)
    }
}

impl ryo_tree::TreeRead for LocalTree {
    fn children_of(&self, p: ryo_table::Position) -> &[ryo_table::Position] {
        if p == Position::from(0) { self.positions.get(1..).unwrap_or_default() } else { &[] }
    }
    fn child_rows(&self, p: ryo_table::Position) -> impl Iterator<Item = ryo_table::Position> + '_ {
        self.children_of(p).iter().copied()
    }
    fn attached_roots(&self) -> &[ryo_tree::AttachedRoot] {
        &[]
    }
    fn element_count(&self) -> ryo_table::Count {
        self.node_count()
    }
    fn field_of(&self, p: ryo_table::Position) -> ryo_tree::FieldCode {
        assert!(self.positions.contains(&p));
        ryo_tree::FieldCode::from(0)
    }
    fn ids_of_field(&self, f: ryo_tree::FieldCode) -> &[ryo_table::Position] {
        if f == ryo_tree::FieldCode::from(0) { &self.positions } else { &[] }
    }
    fn ids_of_kind(&self, k: ryo_tree::KindBits) -> &[ryo_table::Position] {
        if k == KindBits::from(0) { &self.positions } else { &[] }
    }
    fn kind_of(&self, p: ryo_table::Position) -> ryo_tree::KindBits {
        assert!(self.positions.contains(&p));
        KindBits::from(0)
    }
    fn node_count(&self) -> ryo_table::Count {
        ryo_table::Count::from(self.positions.len())
    }
    fn parent_of(&self, p: ryo_table::Position) -> ryo_table::Position {
        assert!(self.positions.contains(&p));
        Position::from(0)
    }
    fn span_of(&self, _p: ryo_table::Position) -> ryo_table::ByteSpan {
        ryo_table::ByteSpan { start: ryo_table::Offset::from(0), end: ryo_table::Offset::from(0) }
    }
    fn subtree_end_of(&self, p: ryo_table::Position) -> ryo_table::Position {
        if p == Position::from(0) { self.own_end() } else { Position::from(u32::from(p) + 1) }
    }
    fn ending_at(&self, offset: ryo_table::Offset) -> impl Iterator<Item = ryo_table::Position> + '_ {
        self.positions.iter().copied().filter(move |_| offset == ryo_table::Offset::from(0))
    }
    fn form_of(&self, _p: ryo_table::Position) -> ryo_tree::ElementForm {
        ryo_tree::ElementForm::Node
    }
    fn implied_of(&self, _p: ryo_table::Position) -> ryo_tree::Implied {
        ryo_tree::Implied::No
    }
    fn kinds_present(&self) -> &ryo_tree::KindsPresent {
        panic!("unexpected kinds_present in the traversal probe")
    }
    fn own_end(&self) -> ryo_table::Position {
        Position::from(u32::try_from(self.positions.len()).unwrap())
    }
    fn starting_at(&self, offset: ryo_table::Offset) -> impl Iterator<Item = ryo_table::Position> + '_ {
        self.ending_at(offset)
    }
    fn ordinal_of(&self, p: ryo_table::Position) -> ryo_tree::ChildOrdinal {
        let i = self.children_of(Position::from(0)).iter().position(|&child| child == p).unwrap();
        ryo_tree::ChildOrdinal::from(u32::try_from(i).unwrap())
    }
}

/// P1.15, emptyprop.rs:239 and finish.rs:2438. The kernel retries a refused stop fill; later asks reuse the slot.
fn retry_leaf<S: Tables>(plan: &PreparedProgram, node: PlanNodeId, relation: RelationInput, inputs: &mut FileInputs<S>,
    buffers: &mut FileBuffers<S>, resources: &mut impl Resources) -> Result<(), OperatorFault> {
    use ryo_operators::{StopAnswer, Stops};
    inputs.facts.remove(&relation);
    inputs.refusals.clear();
    inputs.refusals.push_back(OperatorFault::Interrupted);
    let attempts = inputs.attempts;
    let leaf = NoRowsLeaf { relation };
    assert_eq!(leaf.stopped(plan, node, buffers, inputs, resources), StopAnswer::Proceed);
    assert!(!inputs.facts.contains_key(&relation));
    fill_word(inputs, resources, relation, &Demand::Exists, buffers)?;
    assert_eq!(leaf.stopped(plan, node, buffers, inputs, resources), StopAnswer::Proceed);
    assert_eq!(inputs.attempts, attempts + 2);
    Ok(())
}

/// P1.36, worker_schemas.rs:155 and select_kernel.rs:394-418. Resolve a native source by canonical fact and slot.
fn native_columns(plan: &PreparedProgram, node: PlanNodeId, catalog: ryo_relations::Relation,
    slot: ryo_table::Count) -> &[ColumnNumber] {
    for source in planning::sources(plan, node) {
        if let ryo_operators::BoundSource::Tree { relation, slot: actual, columns, .. } = source {
            if *relation == catalog && *actual == slot { return columns; }
        }
    }
    &[]
}
