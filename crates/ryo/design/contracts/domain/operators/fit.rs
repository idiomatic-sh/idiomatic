// Compile probes of domain/operators: its listed interface used the way the moved code uses it.
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use ryo_measure::InstrumentsOff;
use ryo_operators::{
    BoundObservationPlace, CompareService, Demand, FactRows, FileBuffers, FrontierPlace, HeldRows, HostedNumber,
    KernelPrepare, KernelsService, OpenFileBytes, OperatorFault, ParameterName, PlanInputs, PlanNodeId,
    PreparedProgram, PreparedStep, RelationInput, RenderOutcomes, RenderRequests, Resources, Run, RunPhase,
    RunService, StopsService, WithheldInput,
};
use ryo_symbols::{Dictionary, Lookup, TextBytes, TextId};
use ryo_table::{CellWord, ColumnIndex, ColumnNumber, IndexKey, Position, Shape, TableRead, TableWrite, Tables};
use ryo_tree::{FileTree, KindBits, TreeRead};

/// Review finding 1 and ledger L22 (owner D1): the driver makes a node's bound record at its first ask, once per
/// worker, through the kernel set it holds, with the input shapes the plan gives and the worker's dictionary from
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

/// Decision 20 (the comparisons once binding is at first ask): the edge builds the kernel set over the comparisons and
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
            let kind = KindBits(u16::try_from(code).unwrap_or(u16::MAX));
            codes.entry(*word).or_default().push(kind);
        }
    }
    let tree = inputs.tree();
    let root = tree.kind_of(Position(0));
    let word = inputs.kind_words().get(usize::from(root.0)).copied().unwrap_or_default();
    codes.get(&word).map_or(0, Vec::len) + inputs.field_words().len()
}

/// Review findings 3 and 8, ledger L25: after a rule's fault in a file the file's frame is dropped and the request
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
            buffers.request_ended();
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

/// Ledger L8 (consumed): extend and replace gather the input's columns, then move each computed column in (mirrors
/// `out.push_const_col(x, from.n);` @2a207464c:crates/ryo/crates/executor/src/finish.rs:2083).
fn computed_column<W: TableWrite>(w: &mut W, c: Vec<CellWord>) {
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

/// Ledger L17 (consumed): capture reads a subject's text with no guard of its own; an unknown id answers the empty
/// text (mirrors `symbol_text = std::rc::Rc::clone(run.texts.get(symbol as usize).ok_or("unbound capture text")?);`
/// @2a207464c:crates/ryo/crates/executor/src/finish/capture.rs:191).
fn subject_text<L: Lookup>(l: &L) -> usize {
    l.text(TextId(u32::MAX)).0.len()
}

/// Ledger L26 (owned): plan keys a rule's parameters in a `BTreeMap` by `ParameterName` (mirrors
/// `parameters: BTreeMap::new(),` @2a207464c:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/schemas.rs:85).
fn ordered_parameters() -> usize {
    let parameters: BTreeMap<ParameterName, u8> = BTreeMap::default();
    parameters.len()
}

/// Ledger L34 (consumed): the per-file index over a made input is the table's `ColumnIndex` (mirrors
/// `fn index_of(t: &Table, cols: &[usize]) -> Index {` @2a207464c:crates/ryo/crates/executor/src/finish.rs:3928).
fn indexed(i: &ColumnIndex) -> usize {
    i.get(IndexKey(0)).0.len()
}

/// `PlanInputs<S>` is implemented by application/execute and application/project: an implementer with a shared word
/// table (`Arc`), a per-file fact map (`HashMap`) and a lock on the host rows (`Mutex`) writes it in safe Rust (mirrors
/// `pub fn load_fact(&mut self, f: &mut File<'_>, run: &mut Run, p: &mut dyn Provider, nat: Native) -> R<()> {`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:2438).
struct FileInputs<S: Tables> {
    /// The file's tree, read in place.
    tree: FileTree,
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
        self.facts.get(&relation).map_or(FactRows::Refused, |table| FactRows::Lent(table.clone()))
    }
    fn fill(&mut self, relation: RelationInput, _demand: &Demand, buffers: &mut FileBuffers<S>) {
        if let Some(table) = self.facts.remove(&relation) {
            let refilled = buffers.read(&table).rows();
            if refilled.0 > 0 {
                self.facts.insert(relation, table);
            }
        }
    }
    fn frontier(&self, _place: FrontierPlace) -> HeldRows<S::Table> {
        HeldRows::Withheld(WithheldInput(0))
    }
    fn hosted(&self, number: HostedNumber) -> HeldRows<S::Table> {
        let held = self.hosted.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        held.get(&number).map_or(HeldRows::Withheld(WithheldInput(number.0)), |table| HeldRows::Held(table.clone()))
    }
    fn observation(&self, _place: BoundObservationPlace) -> HeldRows<S::Table> {
        HeldRows::Withheld(WithheldInput(0))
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
    fn field_words(&self) -> &[CellWord] {
        &self.fields
    }
}

/// `Resources` is implemented by application/execute and application/project: the file's bytes, the paths and the
/// worker's dictionary, lent per kernel run (mirrors `pub fn sym(&mut self, t: &[u8]) -> u32 {`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:360).
struct FileResources {
    /// The open file's bytes.
    source: Vec<u8>,
    /// The project's paths, by File cell.
    paths: Arc<Vec<Box<[u8]>>>,
    /// The worker's dictionary layer.
    words: Dictionary,
}

impl Resources for FileResources {
    fn path(&self, word: CellWord) -> TextBytes<'_> {
        let at = usize::try_from(word.0).unwrap_or(usize::MAX);
        TextBytes(self.paths.get(at).map_or(&[][..], |path| &path[..]))
    }
    fn render(&mut self, requests: RenderRequests<'_>) -> Result<RenderOutcomes, OperatorFault> {
        Ok(RenderOutcomes(Vec::with_capacity(requests.0.len())))
    }
    fn source(&self) -> OpenFileBytes<'_> {
        OpenFileBytes(&self.source)
    }
    fn symbols(&mut self) -> &mut Dictionary {
        &mut self.words
    }
}

/// Ledger L72 (b) (owned): the plan a bind holds when its prepare faulted is the empty program, and every read of it
/// answers empty (programs' `BoundPrograms::plan()`, L63; build 139 binds with no fault,
/// `let mut exec = Exec::new(&plan);` @2a207464c:crates/ryo/crates/executor/src/check_session.rs:990).
fn empty_program() -> usize {
    let _ = ryo_operators::PreparedProgram::default();
    let empty = PreparedProgram::default();
    empty.demands().len() + empty.refused().len()
}

/// Ledger L81 (owned): a render the language cannot prove keeps its reason (mirrors
/// `l::RenderOutcome::Unsupported(reason) => Err(format!("unresolved render in {context}: {}", reason.0)),`
/// @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:484).
fn r(o: &ryo_operators::RenderOutcome) -> bool {
    matches!(o, ryo_operators::RenderOutcome::Unsupported(_))
}

/// Ledger L81 (owned): the render-syntax kernel turns the outcome into the node's fault and prints build 139's text
/// (mirrors the same line, packet.rs:484).
fn unsupported_render(outcome: &ryo_operators::RenderOutcome, context: &ryo_operators::RenderContext) -> String {
    match outcome {
        ryo_operators::RenderOutcome::Unsupported(reason) => {
            let fault = OperatorFault::UnsupportedRender { context: context.clone(), reason: *reason };
            format!("{fault} ({})", reason.0)
        }
        ryo_operators::RenderOutcome::NotApplicable | ryo_operators::RenderOutcome::Rendered(_) => String::new(),
    }
}
