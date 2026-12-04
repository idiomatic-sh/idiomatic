// Compile probes of domain/operators: its listed interface used the way the moved code uses it.
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use ryo_measure::InstrumentsOff;
use ryo_operators::{
    BoundObservationPlace, CapturePath, CompareService, Demand, FactRows, FileBuffers, FrontierPlace, HeldRows, HostedNumber,
    KernelPrepare, KernelsService, OpenFileBytes, OperatorFault, ParameterName, PlanInputs, PlanNodeId,
    PreparedProgram, PreparedStep, RelationInput, RenderOutcome, RenderRequest, RenderRows, Resources, Run, RunPhase,
    RunService, StopsService, WithheldInput,
};
use ryo_symbols::{Dictionary, Intern, Lookup, TextBytes, TextId};
use ryo_table::{CellWord, ColumnIndex, ColumnNumber, IndexKey, Position, Shape, TableRead, TableWrite, Tables};
use ryo_tree::{FileTree, KindBits, TreeRead};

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
    kept: &mut HashMap<PlanNodeId, PreparedStep>,
) -> Result<(), OperatorFault> {
    if kept.contains_key(&node) {
        return Ok(());
    }
    let inputs: Vec<&Shape> = plan.inputs(node).iter().map(|producer| plan.shape(*producer)).collect();
    let step = kernels.prepare(plan.call(node), &inputs, resources.symbols())?;
    kept.insert(node, step);
    Ok(())
}

/// Finding 24, M1.74 (kernel injection): the edge builds the kernel set over the comparisons and
/// hands it to the run, which is `Run<S>` for any store and `Sync` for every worker (mirrors
/// `let mut exec = Exec::new(&plan);` @2a207464c:crates/ryo/crates/executor/src/check_session.rs:990, whose `sel`
/// binds through the worker's `Run`, finish.rs:386-408).
fn composed_run<S: Tables>() -> impl Run<S> + Send {
    let kernels = KernelsService::new(CompareService::new(InstrumentsOff::new()), InstrumentsOff::new());
    RunService::new(kernels.clone(), StopsService::new(InstrumentsOff::new()), InstrumentsOff::new())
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
            buffers.ended();
            buffers.request_ended();
            assert!(matches!(buffers.table(*node), ryo_operators::NodeTable::Absent));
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
    let prepared = buffers.prepare(shape);
    buffers.population(&prepared, packed)
}

/// Ledger L5 (consumed): a select's index read borrows the table's own rows for a key (mirrors
/// `pub fn get(&self, k: &u64) -> Option<&[u32]> {` @2a207464c:crates/ryo/crates/executor/src/finish.rs:3901).
fn first<R: TableRead>(r: &R, c: ColumnNumber, k: CellWord) -> usize {
    r.rows_of(c, k).0.len()
}

/// Ledger L8/M1.11: extend and replace append the input's columns, then move each computed column in (mirrors
/// `out.push_const_col(x, from.n);` @2a207464c:crates/ryo/crates/executor/src/finish.rs:2083).
fn computed_column<W: TableWrite>(w: &mut W, source: &impl TableRead, c: Vec<CellWord>) {
    let _: ryo_table::Count = source.width();
    w.append(source);
    w.column(c)
}

/// Ledger L10 (consumed): the native Child read walks children and the attached embedded roots (mirrors
/// `out.extend(self.child_rows(v).filter(|c| *c < lim));` @2a207464c:crates/ryo/crates/executor/src/finish.rs:1056).
fn children<T: TreeRead>(t: &T, p: Position) -> usize {
    t.child_rows(p).count() + t.attached_roots().len()
}

/// Ledger L68 (consumed, amends L10): the native Location reads take the elements starting and ending at an offset from
/// the tree's probes, as iterators (mirrors
/// `out.extend_from_slice(rows);` @2a207464c:crates/ryo/crates/executor/src/finish.rs:1067, over the probe built at
/// :1064): the iterator form replaces the slice.
fn at_offset<T: TreeRead>(t: &T, at: ryo_table::Offset, out: &mut Vec<Position>) {
    out.extend(t.starting_at(at));
    out.extend(t.ending_at(at));
}

/// Finding 10, capture.rs:185–191. Keep symbol bytes stable while assigning slots in the live dictionary.
fn subject_text(run: &mut Dictionary, raw: CellWord, null: CellWord, absent: TextId,
    output: &mut Vec<TextId>) -> Result<(), OperatorFault> {
    if raw == null { return Ok(()); }
    let number = u32::try_from(u64::from(raw)).map_err(|_| OperatorFault::UnboundCaptureText)?;
    let id = TextId::from(number);
    if id == absent { return Ok(()); }
    if number >= u32::from(run.count()) { return Err(OperatorFault::UnboundCaptureText); }
    let held = run.share();
    let bytes: &[u8] = held.text(id).into();
    if let Ok(subject) = std::str::from_utf8(bytes) {
        // One split of two adjacent slots, including empty slots, at every UTF-8 boundary.
        for at in subject.char_indices().map(|(at, _)| at).chain(std::iter::once(subject.len())) {
            let (left, right) = subject.split_at(at);
            run.intern_all([Ok(left.as_bytes()), Ok(right.as_bytes())], |id| output.push(id))?;
        }
    }
    Ok(())
}

/// Ledger L26 (owned): plan keys a rule's parameters in a `BTreeMap` by `ParameterName` (mirrors
/// `parameters: BTreeMap::new(),` @2a207464c:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/schemas.rs:85).
fn ordered_parameters() -> usize {
    let mut parameters = BTreeMap::new();
    let name = ParameterName("limit".into());
    parameters.insert(name.clone(), 7_usize);
    parameters[&name]
}

/// Ledger L34 (consumed): the per-file index over a made input is the table's `ColumnIndex` (mirrors
/// `fn index_of(t: &Table, cols: &[usize]) -> Index {` @2a207464c:crates/ryo/crates/executor/src/finish.rs:3928).
fn indexed(i: &ColumnIndex) -> usize {
    i.get(IndexKey::from(0)).0.len()
}

/// Findings 9,23, M1.32: `PlanInputs<S>` is implemented by application/execute and application/project: an implementer with a shared word
/// table (`Arc`), a per-file fact map (`HashMap`) and a lock on the host rows (`Mutex`) writes it in safe Rust (mirrors
/// `pub fn load_fact(&mut self, f: &mut File<'_>, run: &mut Run, p: &mut dyn Provider, nat: Native) -> R<()> {`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:2438).
struct FileInputs<S: Tables> {
    /// The file's tree, read in place.
    tree: FileTree,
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
    /// The open file's File cell.
    file: CellWord,
}

impl<S: Tables> PlanInputs<S> for FileInputs<S> {
    type Tree = FileTree;
    fn facts(&self, relation: RelationInput) -> FactRows<S::Table> {
        self.facts.get(&relation).map_or_else(
            || FactRows::Refused(OperatorFault::Fill(ryo_operators::FillMessage("missing fact".into()))),
            |table| FactRows::Lent(table.clone()),
        )
    }
    fn fill(&mut self, relation: RelationInput, _demand: &Demand, buffers: &mut FileBuffers<S>,
        words: &mut Dictionary) -> Result<(), OperatorFault> {
        if !self.facts.contains_key(&relation) {
            let word = words.intern(TextBytes::from(&b"filled"[..]));
            let shape = buffers.prepare(&self.shape);
            let mut writer = buffers.write(&shape, ryo_table::RowCount::from(1));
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
    paths: Arc<Vec<Arc<[u8]>>>,
    /// The worker's dictionary layer.
    words: Dictionary,
    /// Identity reserved by this load.
    absent: TextId,
}

impl Resources for FileResources {
    fn path(&self, word: CellWord) -> TextBytes<'_> {
        let at = usize::try_from(u64::from(word)).unwrap_or(usize::MAX);
        TextBytes::from(self.paths.get(at).map_or(&[][..], |path| &path[..]))
    }
    fn capture_path(&self, file: CellWord) -> Result<CapturePath, OperatorFault> {
        let index = usize::try_from(u64::from(file)).map_err(|_| OperatorFault::UnboundCaptureFile)?;
        self.paths.get(index).cloned().map(CapturePath::new).ok_or(OperatorFault::UnboundCaptureFile)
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
    fn render(&mut self, request: RenderRequest<'_>) -> Result<RenderOutcome, OperatorFault> {
        match request.context.0.as_ref() {
            "skip" => Ok(RenderOutcome::NotApplicable),
            "source" => Ok(RenderOutcome::Rendered(self.words.intern(self.source.as_slice().into()))),
            other => Err(OperatorFault::RenderRefused {
                refusal: ryo_operators::RenderRefusal(format!("unknown render context {other}").into()),
            }),
        }
    }
}

/// Ledger L72 (b) (owned): the plan a bind holds when its prepare faulted is the empty program, and every read of it
/// answers empty (programs' `BoundPrograms::plan()`, L63; build 139 binds with no fault,
/// `let mut exec = Exec::new(&plan);` @2a207464c:crates/ryo/crates/executor/src/check_session.rs:990).
fn empty_program() {
    let empty = PreparedProgram::default();
    assert!(empty.demands().is_empty() && empty.refused().is_empty());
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
            assert_eq!(message, format!("unresolved render in {}: {}", context.0, u8::from(*reason)));
            message
        }
        ryo_operators::RenderOutcome::NotApplicable | ryo_operators::RenderOutcome::Rendered(_) => String::new(),
    }
}

/// Findings 1, 18 and 21, session.rs:48,135. The output handle survives mutable publication, packing and reseeding.
fn outputs<S: Tables, N: ryo_table::CarryNumbers>(
    run: &impl Run<S>, plan: &PreparedProgram, node: PlanNodeId, buffers: &mut FileBuffers<S>,
    inputs: &mut impl PlanInputs<S>, resources: &mut impl Resources, numbers: &mut N, file: CellWord,
    columns: &[ColumnNumber], publish: impl FnOnce(&S::Table, &mut FileBuffers<S>),
) -> Result<(), Box<dyn std::error::Error>> {
    run.run(plan, node, buffers, inputs, resources)?;
    if let ryo_operators::NodeTable::Materialized(table) = buffers.table(node) {
        publish(&table, buffers);
        let _packed = buffers.pack(&table, file, columns, numbers)?;
        let _: ryo_table::Count = buffers.cells(&table);
        assert_eq!(buffers.same_rows(&table, &table), ryo_table::PopulationEquality::Same);
        buffers.seed(node, table);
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
    let NodeTable::Materialized(shared) = buffers.table(node) else { panic!("expected shared rows") };
    let result = buffers.with_restricted_frame(|private| {
        assert!(matches!(private.table(node), NodeTable::Absent));
        run.run(plan, node, private, inputs, resources)
    });
    let NodeTable::Materialized(restored) = buffers.table(node) else { panic!("expected restored rows") };
    assert_eq!(buffers.same_rows(&shared, &restored), ryo_table::PopulationEquality::Same);
    result
}

/// Findings 5–6, session.rs:47 and subject_scope.rs:108. Declare distinct emit subjects and protect carried keys.
fn closed<S: Tables>(logical: &mut ryo_operators::LogicalProgram<'_>, buffers: &mut FileBuffers<S>,
    frontier: PlanNodeId, rule: ryo_operators::RuleOrdinal, columns: [ColumnNumber; 2], table: S::Table) {
    for column in columns { logical.emit(rule, frontier, column); }
    logical.subject(frontier, ryo_operators::SubjectScope::AdmittedBy(columns[0]));
    buffers.protect(&[frontier]);
    buffers.seed(frontier, table);
}

/// Finding 8, pair_summary.rs:1272,1356,1494. Read selected values, tested conditions and literal-row emptiness.
fn payload(items: &ryo_operators::SharedItems, expr: &ryo_operators::SharedExpression,
    rows: &ryo_operators::SharedRows) -> (usize, bool, bool) {
    let columns = items.items().iter().filter(|item| matches!(item.value, ryo_operators::PlanExpression::Column(_)));
    (columns.count(), matches!(expr.expression(), ryo_operators::PlanExpression::Or(_)), rows.arguments().rows.is_empty())
}

/// Findings 9 and 23, finish.rs:2448. Translate through the unique run dictionary and inspect the first filled cell.
fn fill_word<S: Tables>(inputs: &mut FileInputs<S>, resources: &mut impl Resources,
    relation: RelationInput, demand: &Demand, buffers: &mut FileBuffers<S>) -> Result<(), OperatorFault> {
    inputs.fill(relation, demand, buffers, resources.symbols())?;
    match inputs.facts(relation) {
        FactRows::Refused(e) => Err(e),
        FactRows::Lent(table) => {
            let reader = buffers.read(&table);
            let id = resources.symbols().intern(TextBytes::from(&b"filled"[..]));
            assert_eq!(reader.cell(ryo_table::RowNumber::from(0), ColumnNumber::from(0)),
                CellWord::from(u64::from(u32::from(id))));
            Ok(())
        }
    }
}

/// M1.12,57,58, antijoin_kernel.rs:130. Collect just the distinct keys before releasing the store borrow.
fn probe_keys<S: Tables>(store: &S, left: &S::Table, key: ColumnNumber, scratch: &mut Vec<CellWord>) {
    scratch.clear();
    store.each_key(left, key, |word| scratch.push(word));
    assert_eq!(store.same_rows(left, left), ryo_table::PopulationEquality::Same);
}

/// M1.12. The distinct-key store can compare its InlineKey to a borrowed slice.
fn distinct_key(key: &ryo_table::InlineKey, scratch: &[CellWord]) -> bool {
    let cells: &[CellWord] = std::borrow::Borrow::borrow(key);
    cells == scratch
}

/// M1.12, finish.rs:2003–2040. Compare a candidate with the saved first row through key-column cursors.
fn same_group(table: &impl TableRead, columns: &[ColumnNumber], first: ryo_table::RowNumber,
    candidate: ryo_table::RowNumber) -> bool {
    use ryo_table::ColumnRead;
    columns.iter().all(|&column| {
        let cursor = table.column(column);
        cursor.at(first) == cursor.at(candidate)
    })
}

/// M1.60,63, finish.rs:277. A missing name retains both the requested name and the ordered input shape.
fn missing_column() {
    use ryo_table::{CellKind, ColumnName, ShapeColumn};
    let shape = Shape::from(vec![ShapeColumn { name: ColumnName("b".into()), kind: CellKind::Symbol }]);
    let error = shape.column_number("a".into()).unwrap_err();
    let text = error.to_string();
    let ryo_table::TableError::NoSuchColumn { name, shape } = error else {
        panic!("expected missing column");
    };
    let op = OperatorFault::NoColumnNamed { name, shape };
    assert_eq!(op.to_string(), text);
    assert_eq!(op.to_string(), r#"no column a in ["b"]"#);
}

/// Findings 4,24, M1.74, worker_schemas.rs:136. A configured kernel set prepares the shared graph.
fn shared_recipe<K: KernelPrepare>(kernels: K, program: &ryo_operators::LogicalProgram<'_>, mut words: Dictionary)
    -> Result<(PreparedProgram, Dictionary), OperatorFault> {
    use ryo_operators::Prepare;
    let service = ryo_operators::PrepareService::new(kernels.clone(), InstrumentsOff::new());
    let prepared = service.prepare(program, &mut words)?;
    let frozen = words.freeze();
    Ok((prepared, Dictionary::seeded(&frozen)))
}

/// Finding 25, pair_summary/regexes.rs:83. A shareable comparison service tests one compiled disjunction.
fn grouped<C: ryo_operators::Compare + Send + Sync>(compare: &C, patterns: &[ryo_operators::LiteralText],
    text: TextBytes<'_>) -> Result<ryo_operators::PredicateOutcome, OperatorFault> {
    Ok(compare.bind_globs(patterns)?.holds(text))
}

/// M1.79, finish.rs:2362. Preserve incremental assignment order when computed spellings can fault.
fn computed_words<E>(words: &mut Dictionary, input: impl Iterator<Item = Result<Vec<u8>, E>>, out: &mut Vec<TextId>)
    -> Result<(), E> {
    words.intern_all(input, |id| out.push(id))
}

/// M1.3 and M1.5, finish.rs:1978. A recording kit verifies the measured run point using its canonical name.
fn points(kit: &ryo_measure::instruments::fixtures::recording_instruments::service::RecordingInstruments) {
    const fn point() -> ryo_measure::PointName {
        ryo_measure::PointName::literal(b"operators.run")
    }
    ryo_measure::reports_every_point(&kit.events(), &[point()]);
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
    match (native.rows(node), supplied.rows(node)) {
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
    for &node in nodes {
        match renderer.render(RenderRequest { node, context })? {
            RenderOutcome::Rendered(word) => output.push(word),
            RenderOutcome::NotApplicable => continue,
            RenderOutcome::Unsupported(reason) => return Err(OperatorFault::UnsupportedRender {
                context: context.clone(), reason,
            }),
        }
    }
    Ok(())
}

/// Finding 10, capture.rs:185. An owned path keeps the subject readable while slots enter the live dictionary.
fn checked_path(resources: &mut impl Resources, file: CellWord, output: &mut Vec<TextId>) -> Result<(), OperatorFault> {
    let path = resources.capture_path(file)?;
    let bytes: &[u8] = path.bytes().into();
    if let Ok(subject) = std::str::from_utf8(bytes) {
        resources.symbols().intern_all(subject.split('/').map(|slot| Ok(slot.as_bytes())), |id| output.push(id))?;
    }
    Ok(())
}

/// M1.28. A reader table can index the shared policy by its language contract's ordering and hashing.
fn policy_index(policy: ryo_operators::TextCarriage) {
    let mut ordered = BTreeMap::new();
    let mut hashed = HashMap::new();
    ordered.insert(policy, policy);
    hashed.insert(policy, policy);
    assert_eq!(ordered.get(&policy), hashed.get(&policy));
}

/// M2.94, finish/session.rs:309–395. Exclude incomplete right partitions before ordinary ordered evaluation.
fn exclude<S: Tables>(run: &impl Run<S>, plan: &PreparedProgram, emit: PlanNodeId, files: &[CellWord],
    buffers: &mut FileBuffers<S>, inputs: &mut impl PlanInputs<S>, resources: &mut impl Resources)
    -> Result<(), OperatorFault> {
    run.as_of_excluding(plan, emit, files, buffers, inputs, resources)
}
