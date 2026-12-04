// Compile probes of application/execute: its listed interface used the way the moved code uses it.
use std::collections::HashMap;
use std::hash::Hash;
use std::sync::{Arc, Mutex};

use ryo_execute::inbound::use_cases::scan::interface::{ScanUseCase, ScanWorkers};
use ryo_execute::{
    BindingRefusal, CarriedBlock, CarriedInput, CrossFileSink, CutFrontier, EnabledRules, FileAnswers,
    FileLanguage, FileRefusal, HostTables, JobRules, PartialRead, ProjectRefusal, ProjectTables, RequestPlace,
    BindingPlace, ScanResult, ScanFile, ScanScratch, SelectionNumber,
};
use ryo_language::{Bytes, Coverage, FactSource, FillCompleteness, LanguageNumber, ManifestText, WalkEngine};
use ryo_operators::{FileBuffers, HostedNumber, OperatorFault, PlanInputs, Resources, RuleOrdinal, Run};
use ryo_plan::{NodeDemand, WorkerRule};
use ryo_programs::{Bind, BindLanguage, BindRequest, BoundPrograms, LinkedLanguage, Programs};
use ryo_relations::{
    AbsenceCause, Catalog, Expansions, FactForm, FileId, NodeExtent, Relation, Terms,
};
use ryo_screen::{ScreenFile, Screens};
use ryo_symbols::{Dictionary, Intern, Lookup, TextBytes, TextId};
use ryo_table::{
    CarryNumbers, CellWord, ColumnIndex, IndexKey, Shape, StoreFactory, TableError, TableFill, Tables, WorkerShare,
};
use ryo_tree::Locate;

/// Retain qualified job places beside the concrete locator (check_session.rs:900).
fn open_job<'s, 'p, W: ScanWorkers>(
    workers: &W,
    shared: &'s W::Shared<'p>,
    share: WorkerShare,
    rules: &'s [BindingPlace],
) -> ScanScratch<'s, W::Store, W::Locate> {
    workers.open(shared, share, JobRules(rules))
}

/// Finding 1 and ledger L46: owner binds the selected language/load WorkerRules before spread, interning into the
/// call dictionary (mirrors `if !needed { continue; }` @2a207464c:crates/ryo/crates/executor/src/check_session.rs:953).
fn bind_job<B: Bind>(
    bind: &B,
    programs: &Programs,
    language: &LinkedLanguage,
    bindings: &[WorkerRule],
    words: &mut Dictionary,
) -> BoundPrograms {
    bind.bind(programs, BindRequest { language: BindLanguage::Claimed(language), bindings }, words)
}

/// What `scan` keeps per rule selection: build 139's `FileDemand`, here the relations filled and the refused rules.
struct FileDemand {
    /// The relations the selection's rules read (build 139's `facts` mask).
    facts: Vec<Relation>,
    /// The rules whose binding refused, with the refusal's sentence.
    refused: Vec<(BindingPlace, BindingRefusal)>,
}

/// Cache only common demands. Irregular demand lives in the caller's file-local temporary (check_session.rs:1048-1053).
fn demand_of<'d>(
    demands: &'d mut rustc_hash::FxHashMap<SelectionNumber, FileDemand>,
    temporary: &'d mut FileDemand,
    rules: &EnabledRules<'_>,
    resolve: impl Fn(BindingPlace) -> (&'d BoundPrograms, ryo_plan::BindingNumber),
) -> &'d FileDemand {
    let build = || {
        let mut demand = FileDemand { facts: Vec::new(), refused: Vec::new() };
        for enabled in rules.rules {
            let (bound, binding) = resolve(enabled.binding);
            match bound.reads(binding) {
                Ok(reads) => demand.facts.extend(reads.filled.iter().map(|read| read.relation)),
                Err(why) => demand.refused.push((enabled.binding, BindingRefusal(why.to_string().into()))),
            }
        }
        demand
    };
    match rules.selection {
        ryo_execute::Selection::Common(key) => demands.entry(key).or_insert_with(build),
        ryo_execute::Selection::Individual => { *temporary = build(); temporary }
    }
}

/// Ledger L75 and PM ruling on R-EX-1: a crossing's output number is this crate's and private (`pub(crate)`), so the
/// probe names its own stand-in for it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct CrossingOutput(u32);

/// Ledger L75: the moved `Registry`, one per worker and language, numbering each distinct projection key once.
struct Registry<K> {
    /// The output number of each projection key seen.
    outputs: HashMap<K, CrossingOutput>,
}

impl<K: Hash + Eq> Registry<K> {
    /// Numbers a projection; an equal one answers the number it was given (mirrors `pub fn identify(&mut self,`
    /// @2a207464c:crates/ryo/crates/executor/src/finish/session/contribution.rs:47).
    fn identify(&mut self, key: K, has_demand: bool, tree_filtered: bool) -> Option<CrossingOutput> {
        if has_demand || tree_filtered { return None; }
        let next = CrossingOutput(u32::try_from(self.outputs.len()).unwrap_or(u32::MAX));
        Some(*self.outputs.entry(key).or_insert(next))
    }
}

/// Immutable programs bound before spread, paired with this worker's private evaluator buffers.
struct LanguageRun<'p, S: Tables> {
    /// The worker's binding of this language.
    bound: &'p BoundPrograms,
    /// The node records and rows of this language's merged plan.
    buffers: FileBuffers<S>,
}

/// Finding 2 and ledger L22: each language gets its own `FileBuffers` from the injected factory, beside its bound
/// programs, as build 139 makes a fresh evaluator per reader visit (mirrors `let mut exec = Exec::new(&plan);`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:990).
fn open_language<'p, F: StoreFactory>(stores: &F, share: WorkerShare, bound: &'p BoundPrograms) -> LanguageRun<'p, F::Store> {
    LanguageRun { bound, buffers: FileBuffers::open(stores, share) }
}

/// Finding 2 and ledger L25 (proof): a rule runs over its own language's plan and buffers; after a rule's fault the
/// buffers end the request (mirrors `exec.release_request();`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1579).
fn run_rule<S: Tables, R: Run<S>, P: PlanInputs<S>, Q: Resources>(
    run: &R,
    language: &mut LanguageRun<S>,
    rule: ryo_plan::BindingNumber,
    inputs: &mut P,
    resources: &mut Q,
) -> Result<(), OperatorFault> {
    let node = language.bound.emit(rule).node;
    let answer = run.run(language.bound.plan(), node, &mut language.buffers, inputs, resources);
    if answer.is_err() {
        language.buffers.ended();
        language.buffers.request_ended();
    }
    answer
}

/// Ledger L23 (proof): the driver reads the language's kind and field words through the inputs execute implements (check_session.rs:891,1134).
fn k<S: Tables, P: PlanInputs<S>>(p: &P) -> usize {
    let fields = match p.field_words() {
        ryo_operators::FieldWords::Fixed(words) | ryo_operators::FieldWords::File(words) => words,
    };
    p.kind_words().len() + fields.len()
}

/// Finding 3: the relations filled before the checks screen: every demanded one when the language's fills are not
/// complete; otherwise those the screen asks first, those the language never answers and the node tables; the rest
/// fill on first read (mirrors `let lazy_fills = scoped_facts.as_deref_mut().is_some_and(|supplier|
/// supplier.fills_are_complete());` @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1209).
fn up_front<F: FactSource + ?Sized, W: WalkEngine + ?Sized, C: Catalog>(
    facts: &mut F,
    walk: &W,
    catalog: &C,
    screens: &Screens,
    demanded: &[Relation],
) -> Vec<Relation> {
    match facts.fills_are_complete() {
        FillCompleteness::Incomplete => demanded.to_vec(),
        FillCompleteness::Complete => demanded
            .iter()
            .copied()
            .filter(|&relation| {
                screens.asked_first().contains(&relation)
                    || matches!(walk.coverage(relation), Coverage::Absent(_))
                    || matches!(catalog.fact_form(relation), FactForm::NodeTable(_))
            })
            .collect(),
    }
}

/// Ledger L47 (proof): the screen reads a word's text from execute's per-file view (pair_skip.rs:394).
fn t<F: ScreenFile>(f: &F, w: TextId) -> usize {
    <&[u8]>::from(f.text(w)).len()
}

/// Ledger L14 (proof): one `Locate` per worker, cloned from the injected one at open (check_session.rs:1432).
fn locate_clone<L: Locate + Clone + Send + Sync>(l: &L) -> L {
    l.clone()
}

/// Ledger L20 (proof) and note 14: the relation constants moved callers name, and `Terms` through the injected adapter (mirrors `ryo_relations::domain::terms::service::reason_name(cause)`
/// @2a207464c:crates/ryo/crates/executor/src/reader.rs:44).
fn constants(terms: &impl Terms, cause: AbsenceCause) -> usize {
    let _ = (ryo_relations::CONTEXT, ryo_relations::DIAGNOSTIC_BASE, ryo_relations::UNPARSED);
    <&str>::from(terms.reason_name(cause)).len()
}

/// Ledger L34 (proof): the one column index, the line probe's (finish.rs:1074).
fn g(i: &ColumnIndex) -> usize {
    i.get(IndexKey::from(0_u64)).0.len()
}

/// Ledger L76 (proof, plan's half; ryoql is not on this crate's IMPORTS line): the rules a worker binds, each with
/// the bases given to it (check_session/shared.rs:30).
fn w<S: Tables>(r: &WorkerRule, inputs: &impl PlanInputs<S>) -> Vec<ryo_operators::HeldRows<S::Table>> {
    r.given.iter().map(|base| inputs.supplied(ryo_operators::InputNumber::from(u32::from(base.alias) as usize))).collect()
}

/// Ledger L76: a node demand read per file applies the language's expansions to each extent before the nodes are
/// reached (mirrors `fn extent_of(` @2a207464c:crates/ryo/crates/executor/src/finish.rs:595).
fn extents<C: Catalog>(catalog: &C, demand: &NodeDemand, expansions: Expansions, out: &mut Vec<NodeExtent>) {
    match demand {
        NodeDemand::Children(inner, extent) | NodeDemand::Below(inner, extent) | NodeDemand::Above(inner, extent) => {
            out.push(catalog.effective_extent(*extent, expansions));
            extents(catalog, inner, expansions, out);
        }
        NodeDemand::Union(parts) => parts.iter().for_each(|part| extents(catalog, part, expansions, out)),
        NodeDemand::Column { .. } => {}
    }
}

/// One host cell as lint keeps it before the worker numbers it.
enum HostCell {
    /// A number, written as it is.
    Number(u64),
    /// A text, interned into the worker's dictionary.
    Text(Box<str>),
}

/// A request's host tables as lint holds them: shared rows behind an `Arc`, one list of columns per host relation.
struct RequestHosts {
    /// The declared host relations, in order.
    shapes: Vec<Shape>,
    /// Per host relation, per column, its cells.
    columns: Arc<Vec<Vec<Vec<HostCell>>>>,
}

/// The ports another crate implements, written in safe Rust: lint's `HostTables` numbers each Text cell in the lent
/// dictionary and hands each column to the lent writer (mirrors `let tables = host(binding, &mut run)?;`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:957).
impl HostTables for RequestHosts {
    fn shapes(&self) -> &[Shape] {
        &self.shapes
    }
    fn fill(&self, relation: HostedNumber, words: &mut Dictionary, fill: &mut dyn TableFill) -> Result<(), FileRefusal> {
        let index = usize::try_from(u32::from(relation)).unwrap_or(usize::MAX);
        let columns = self.columns.get(index).ok_or(FileRefusal::IncompleteFill)?;
        for cells in columns {
            let mut column = fill.take();
            column.extend(cells.iter().map(|cell| match cell {
                HostCell::Number(number) => CellWord::from(*number),
                HostCell::Text(text) => CellWord::from(u64::from(u32::from(words.intern(TextBytes::from(text.as_bytes()))))),
            }));
            fill.column(column);
        }
        Ok(())
    }
}

/// Project's per-request population as a `ProjectTables`: the files the inventory lists, each with its rows.
struct Population {
    /// The listed files and, per wanted relation, its cells for that file.
    files: HashMap<FileId, Vec<(Relation, Vec<CellWord>)>>,
}

/// Note 12: a file the inventory does not list is refused with build 139's text through `FileRefusal::Project` (mirrors
/// `.map_err(|_| format!("{path} is not in the project inventory"))?;`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:219).
impl ProjectTables for Population {
    fn file_tables(
        &self,
        file: FileId,
        current: ryo_language::SourcePath<'_>,
        _observe: &dyn ryo_language::FileProject,
        _notes: &Bytes,
        _language: FileLanguage,
        wanted: &[Relation],
        _words: &mut Dictionary,
        fills: &mut [&mut dyn TableFill],
    ) -> Result<ryo_execute::ProjectFileRead, FileRefusal> {
        let Some(rows) = self.files.get(&file) else {
            let path = <&str>::from(current);
            return Err(FileRefusal::Project(ProjectRefusal(format!("{path} is not in the project inventory").into())));
        };
        for (fill, relation) in fills.iter_mut().zip(wanted) {
            let mut column = fill.take();
            column.extend(rows.iter().filter(|(of, _)| of == relation).flat_map(|(_, cells)| cells.iter().copied()));
            fill.column(column);
        }
        Ok(ryo_execute::ProjectFileRead { partial: Vec::new(), visit_projects: 0_usize.into() })
    }
}

/// What one cut rule's part of a file names, kept by the hand-over past the borrowed `CutFrontier`.
enum KeptPart {
    /// One input per crossing.
    Rows(Vec<CarriedInput>, Vec<PartialRead>),
    /// No row in this file.
    Empty(Vec<PartialRead>),
    /// Not run for rejected syntax.
    SyntaxRejected,
    /// Refused in this file.
    Refused,
}

/// Project's per-worker hand-over as a `CrossFileSink`: blocks by file and number, parts by rule and request, notes and
/// manifests, behind a `Mutex` the coordinator drains.
struct Handover<S: Tables> {
    /// The transfer world's path numbers, addressed by the source path's spelling.
    path_numbers: HashMap<Box<str>, CellWord>,
    /// Assign text numbers in the transfer dictionary.
    symbols: Dictionary,
    /// Destination reserved reasons, in canonical order.
    reasons: Vec<TextId>,
    /// The transfer world's reserved absent word.
    absent: TextId,
    /// The packed blocks of each file.
    blocks: HashMap<(FileId, CarriedBlock), S::Packed>,
    /// Each cut rule's part of each file.
    parts: Vec<(FileId, BindingPlace, RequestPlace, KeptPart)>,
    /// The notes each language wrote.
    notes: Mutex<HashMap<FileId, (LanguageNumber, Bytes)>>,
    /// The manifests read.
    manifests: HashMap<FileId, ManifestText>,
}

/// Reborrow the current source while packing into the shard's transfer world (frontier.rs:312-390).
struct Transfer<'a> {
    /// Current load's dictionary, paths and reserved identities.
    source: ryo_execute::CarrySource<'a>,
    /// File identities in this transfer world.
    path_numbers: &'a HashMap<Box<str>, CellWord>,
    /// Destination dictionary outlives this pack.
    destination: &'a mut Dictionary,
    /// Destination equivalents in reason order.
    reasons: &'a [TextId],
    /// Destination absent id.
    absent: TextId,
}

impl CarryNumbers for Transfer<'_> {
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
        let index = usize::try_from(u64::from(file)).map_err(|_| TableError::UnboundFile { file })?;
        let path = self.source.paths.get(index).ok_or(TableError::UnboundFile { file })?;
        self.path_numbers.get(path.as_ref()).copied().ok_or(TableError::UnboundFile { file })
    }
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
        let raw = u32::try_from(u64::from(word)).map_err(|_| TableError::UnboundWord { word })?;
        let id = TextId::from(raw);
        let mapped = if matches!(self.source.absent, ryo_execute::AbsentWord::Known(absent) if absent == id) {
            self.absent
        } else if let Some(place) = self.source.reserved.iter().position(|reason| *reason == id) {
            *self.reasons.get(place).ok_or(TableError::UnboundWord { word })?
        } else if raw < u32::from(self.source.symbols.count()) {
            self.destination.intern(self.source.symbols.text(id))
        } else {
            return Err(TableError::UnboundWord { word });
        };
        Ok(CellWord::from(u64::from(u32::from(mapped))))
    }
}

/// Decision 15: blocks then parts, keyed by file, rule and request (mirrors `world.frontiers.insert(slot, frontier);`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:182).
impl<S: Tables> CrossFileSink<S> for Handover<S> {
    fn numbers<'a>(&'a mut self, source: ryo_execute::CarrySource<'a>) -> impl CarryNumbers + 'a {
        Transfer { source, path_numbers: &self.path_numbers, destination: &mut self.symbols, reasons: &self.reasons, absent: self.absent }
    }
    fn rows(&mut self, file: FileId, block: CarriedBlock, rows: S::Packed) {
        self.blocks.insert((file, block), rows);
    }
    fn frontier(&mut self, file: FileId, rule: BindingPlace, request: RequestPlace, part: CutFrontier<'_>) {
        let kept = match part {
            CutFrontier::Rows { inputs, partial } => KeptPart::Rows(inputs.to_vec(), partial.to_vec()),
            CutFrontier::Empty { partial } => KeptPart::Empty(partial.to_vec()),
            CutFrontier::SyntaxRejected => KeptPart::SyntaxRejected,
            CutFrontier::Refused(_) => KeptPart::Refused,
        };
        self.parts.push((file, rule, request, kept));
    }
    fn notes(&mut self, file: FileId, language: LanguageNumber, notes: Bytes) {
        let mut held = self.notes.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        held.insert(file, (language, notes));
    }
    fn manifest(&mut self, file: FileId, text: ManifestText) {
        self.manifests.insert(file, text);
    }
}

/// The per-file call lint makes: one file in, its outcomes appended in the order of `ScanFile.rules.rules`
/// (mirrors `visit(` @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:85).
fn scan_file<U: ScanUseCase, X: CrossFileSink<U::Store>>(
    scan: &U,
    file: ScanFile<'_>,
    scratch: &mut ScanScratch<'_, U::Store, U::Locate>,
    findings: &mut FileAnswers<U::Store>,
    sink: &mut X,
 ) -> ScanResult {
    let enabled = file.rules.rules;
    findings.clear();
    let result = scan.scan(file, scratch, findings, sink);
    if result.status.is_ok() {
        assert!(enabled.iter().map(|r| r.binding).eq(findings.rules.iter().map(|r| r.binding)));
    }
    result
}

/// Project request R-PROJ-5: project's hand-over keeps a file's partial reads past the sink call by cloning them
/// (mirrors `#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]`
/// @2a207464c:crates/ryo/crates/execution_domain/src/domain/coverage/types.rs:24).
fn keep_partials(part: &CutFrontier<'_>) -> Vec<PartialRead> {
    match part {
        CutFrontier::Rows { partial, .. } | CutFrontier::Empty { partial } => partial.to_vec(),
        CutFrontier::SyntaxRejected | CutFrontier::Refused(_) => Vec::new(),
    }
}

/// PM ruling on R-EX-8: project's cross-file run types each cross-file answer through execute's one publish, with one
/// `AnswerWords` per run, the step's rows taken across files (origin in the cell) and only the admitted file subjects
/// kept; unplaced rows keep build 139's place (0, 0) until project places them (mirrors `publish_table(exec, run, (0,
/// emit), rule, subject, keys, &t, None, plan.every_row, &mut rows, |column, row| {`
/// @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:264).
fn publish_cross_file<S: Tables, L: ryo_symbols::Lookup>(
    words: &ryo_execute::AnswerWords,
    policy: ryo_execute::RowKeeping,
    buffers: &mut FileBuffers<S>,
    table: &S::Table,
    answer: &S::Prepared,
    emit: (ryo_table::ColumnNumber, &[ryo_table::ColumnNumber]),
    admitted: &[FileId],
    joined: &L,
    paths: &[ryo_language::SourcePath<'_>],
) -> Result<(S::Answers, ryo_execute::AnswerWords), FileRefusal> {
    
    let shape = ryo_execute::AnswerEmit {
        subject: emit.0,
        key: emit.1,
        rows: policy,
        admitted: ryo_execute::AdmittedFiles::Listed(admitted),
        origin: ryo_execute::NodeOrigin::InCell,
    };
    let unplaced = |_row: ryo_table::RowNumber| {
        Ok(ryo_execute::AnswerPlace { line: ryo_tree::Line::from(0), column: ryo_tree::LineColumn::from(0) })
    };
    let rows = ryo_execute::AnswerTable { table, prepared: answer }.publish(&words, buffers, shape, joined, paths, unplaced)?;
    Ok((rows, words.clone()))
}

/// PM ruling on R-EX-8: the scan's own evaluated rule goes through the same publish, its node cells from the visited
/// file and every row admitted, each kept row placed while the tree is lent (mirrors `publish_table(exec, run,
/// (binding, emit), rule, subject, keys, &t, Some(frame.file as usize), plan.every_row, &mut rows, |_, _| Ok(true))?;`
/// @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:434).
fn publish_in_scan<S: Tables, P: FnMut(ryo_table::RowNumber) -> Result<ryo_execute::AnswerPlace, FileRefusal>>(
    words: &ryo_execute::AnswerWords,
    buffers: &mut FileBuffers<S>,
    run: &impl Run<S>,
    plan: &ryo_operators::PreparedProgram,
    node: ryo_operators::PlanNodeId,
    inputs: &mut impl PlanInputs<S>,
    resources: &mut impl Resources,
    answer: &S::Prepared,
    emit: ryo_execute::AnswerEmit<'_>,
    paths: &[ryo_language::SourcePath<'_>],
    place: P,
) -> Result<ryo_execute::RuleAnswer<S>, FileRefusal> {
    run.run(plan, node, buffers, inputs, resources).map_err(FileRefusal::Operator)?;
    match buffers.table(node) {
        ryo_operators::NodeTable::Materialized(table) => {
            let rows = ryo_execute::AnswerTable { table: &table, prepared: answer }
                .publish(words, buffers, emit, resources.symbols(), paths, place)?;
            Ok(ryo_execute::RuleAnswer::Rows { rows, words: words.clone(), partial: Vec::new() })
        }
        ryo_operators::NodeTable::Empty => Ok(ryo_execute::RuleAnswer::Empty { partial: Vec::new() }),
        ryo_operators::NodeTable::Absent => Err(FileRefusal::Operator(OperatorFault::NotRun)),
    }
}

/// The scan's emit as one file's: every row admitted, node cells from the visited file.
fn scan_emit(file: FileId, subject: ryo_table::ColumnNumber, key: &[ryo_table::ColumnNumber], rows: ryo_execute::RowKeeping) -> ryo_execute::AnswerEmit<'_> {
    ryo_execute::AnswerEmit { subject, key, rows, admitted: ryo_execute::AdmittedFiles::Every, origin: ryo_execute::NodeOrigin::File(file) }
}

/// Screen request R-SCR-4: the file's view tells the screen whether the parse was recovered, from the lent file's
/// syntax completeness; an unlent file is whole (mirrors `(Incomplete, _) => Recovery::LexicallyCompleteSyntaxErrors,`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1101).
fn parse_of(lend: &ryo_execute::FileLend<'_, '_>) -> ryo_screen::ParseRecovery {
    match lend {
        ryo_execute::FileLend::Lent { file, .. } => match file.completeness.syntax {
            ryo_language::SyntaxCompleteness::Incomplete => ryo_screen::ParseRecovery::Recovered,
            ryo_language::SyntaxCompleteness::Complete => ryo_screen::ParseRecovery::Whole,
        },
        ryo_execute::FileLend::NotLent => ryo_screen::ParseRecovery::Whole,
    }
}

/// Screen request R-SCR-1: the owner prepares the selected target's screens with the requirement cache lint
/// keeps beside the loaded `Programs`, handed through `ScanInputs` (mirrors `let (clauses, computed) =
/// program.requirements(reader_id, || {` @2a207464c:crates/ryo/crates/executor/src/check_session.rs:962).
fn prepare_language<P: ryo_screen::inbound::use_cases::prepare_screens::interface::PrepareScreensUseCase>(
    prepare: &P,
    inputs: &ryo_execute::ScanInputs<'_>,
    load: usize,
    target: FileLanguage,
    admitted: &[RuleOrdinal],
    bound: &BoundPrograms,
    words: &mut Dictionary,
) -> Screens {
    let load = &inputs.loads[load];
    let target = match target {
        FileLanguage::Claimed(n) => ryo_screen::ScreenTarget::Claimed(inputs.languages[u32::from(n) as usize].screen),
        FileLanguage::Unclaimed => ryo_screen::ScreenTarget::Unclaimed,
    };
    prepare.prepare_screens(load.programs, load.requirements, bound, admitted, target, words)
}

/// One numbered supplier and its own dictionary for the callback (reader_run/packet.rs:251,483).
type Supplier<'f> = std::cell::RefCell<(&'f mut dyn FactSource, &'f mut Dictionary)>;

/// The input view of a numeric relation with a file-local fill cache (reader_run/packet.rs:210).
struct FileInputs<'a, 'f, S: Tables, P> {
    /// Other supplied inputs for this plan.
    base: &'a P,
    /// A short reborrow serves either fill or render.
    supplier: &'a Supplier<'f>,
    /// The one numeric relation of this fixture.
    source: (ryo_operators::RelationInput, Relation),
    /// Prepared table and translation of the numeric fixture.
    shape: &'a S::Prepared,
    /// A numeric-only fill needs no new word bindings.
    map: &'a ryo_table::WordMap,
    /// The actual result read on subsequent asks.
    held: Option<S::Table>,
}

impl<S: Tables, P: PlanInputs<S>> PlanInputs<S> for FileInputs<'_, '_, S, P> {
    type Tree = P::Tree;
    fn facts(&self, input: ryo_operators::RelationInput) -> ryo_operators::FactRows<S::Table> {
        if input == self.source.0 {
            return self.held.clone().map_or(ryo_operators::FactRows::Refused(OperatorFault::MissingInput),
                ryo_operators::FactRows::Lent);
        }
        self.base.facts(input)
    }
    fn fill(&mut self, input: ryo_operators::RelationInput, demand: &ryo_operators::Demand,
        buffers: &mut FileBuffers<S>, _run: &mut Dictionary) -> Result<(), OperatorFault> {
        if self.source.0 != input { return Err(OperatorFault::MissingInput); }
        if self.held.is_some() { return Ok(()); }
        let mut filler = buffers.write_filled(self.shape, 0_usize.into());
        let answer = {
            let mut lend = self.supplier.borrow_mut();
            let (facts, words) = &mut *lend;
            facts.fill(self.source.1, demand, words, &mut filler)
        };
        if !matches!(answer, ryo_language::FactAnswer::Answered(_)) {
            return Err(OperatorFault::Fill(ryo_operators::FillMessage("incomplete numeric fixture".into())));
        }
        self.held = Some(buffers.filled(filler, self.map)
            .map_err(|e| OperatorFault::Fill(ryo_operators::FillMessage(e.to_string().into())))?);
        Ok(())
    }
    fn supplied(&self, n: ryo_operators::InputNumber) -> ryo_operators::HeldRows<S::Table> { self.base.supplied(n) }
    fn hosted(&self, n: HostedNumber) -> ryo_operators::HeldRows<S::Table> { self.base.hosted(n) }
    fn frontier(&self, n: ryo_operators::FrontierPlace) -> ryo_operators::HeldRows<S::Table> { self.base.frontier(n) }
    fn observation(&self, n: ryo_operators::BoundObservationPlace) -> ryo_operators::HeldRows<S::Table> {
        self.base.observation(n)
    }
    fn tree(&self) -> &Self::Tree { self.base.tree() }
    fn phase(&self) -> ryo_operators::RunPhase<'_> { self.base.phase() }
    fn kind_words(&self) -> &[CellWord] { self.base.kind_words() }
    fn field_words(&self) -> ryo_operators::FieldWords<'_> { self.base.field_words() }
    fn native_extent(&self, n: ryo_operators::RelationInput) -> ryo_operators::NativeExtent { self.base.native_extent(n) }
    fn text_kinds(&self) -> &[ryo_operators::TextCarriage] { self.base.text_kinds() }
}

/// The resource view owns the only mutable run dictionary (finish.rs:2359-2362).
struct FileResources<'a, 'f> {
    /// Supplier shared with the fill view.
    supplier: &'a Supplier<'f>,
    /// Run numbering is independent of file numbering.
    run: &'a mut Dictionary,
    /// Valid file paths, including a present empty path.
    paths: &'a [Arc<[u8]>],
    /// Bytes retained for this visit.
    bytes: &'a [u8],
    /// Loaded absent id.
    absent: TextId,
}

/// The driver borrows one renderer for the step (reader_run/packet.rs:477-484).
struct Renderer<'a, 'f> {
    /// The visit's rendering provider and file words.
    supplier: &'a Supplier<'f>,
    /// Assign run words in request order.
    run: &'a mut Dictionary,
}

impl ryo_operators::RenderRows for Renderer<'_, '_> {
    fn render(&mut self, request: ryo_operators::RenderRequest<'_>)
        -> Result<ryo_operators::RenderOutcome, OperatorFault> {
        use ryo_operators::RenderOutcome;
        let mut lend = self.supplier.borrow_mut();
        let (facts, words) = &mut *lend;
        match facts.render(request, words).map_err(|e| OperatorFault::RenderRefused {
            refusal: ryo_operators::RenderRefusal(e.to_string().into()),
        })? {
            RenderOutcome::Rendered(id) => Ok(RenderOutcome::Rendered(self.run.intern(words.text(id)))),
            other => Ok(other),
        }
    }
}

impl<'f> Resources for FileResources<'_, 'f> {
    type Render<'a> = Renderer<'a, 'f> where Self: 'a;
    fn renderer(&mut self) -> Self::Render<'_> { Renderer { supplier: self.supplier, run: self.run } }
    fn path(&self, file: CellWord) -> TextBytes<'_> {
        usize::try_from(u64::from(file)).ok().and_then(|i| self.paths.get(i)).map_or(&[][..], Arc::as_ref).into()
    }
    fn capture_path(&self, file: CellWord) -> Result<ryo_operators::CapturePath, OperatorFault> {
        let n = usize::try_from(u64::from(file)).map_err(|_| OperatorFault::UnboundCaptureFile)?;
        self.paths.get(n).cloned().map(ryo_operators::CapturePath::new).ok_or(OperatorFault::UnboundCaptureFile)
    }
    fn absent_word(&self) -> TextId { self.absent }
    fn source(&self) -> ryo_operators::OpenFileBytes<'_> { self.bytes.into() }
    fn symbols(&mut self) -> &mut Dictionary { self.run }
}

/// Findings 4, 18, 22 and 32: scope, run, then directly pack the result (check_session.rs:1555; frontier.rs:91).
fn run_and_carry<S: Tables, P: PlanInputs<S>, R: Run<S>, X: CrossFileSink<S>>(
    file: ryo_language::NumberedFile<'_>, load: &Programs, base: &P, run: &R, dictionary: &mut Dictionary,
    plan: &ryo_operators::PreparedProgram, node: ryo_operators::PlanNodeId, buffers: &mut FileBuffers<S>,
    input: (ryo_operators::RelationInput, Relation), shape: &S::Prepared, map: &ryo_table::WordMap,
    bytes: ryo_language::ByteSlice<'_>, path_bytes: &[Arc<[u8]>], paths: &[ryo_language::SourcePath<'_>],
    incomplete: &[ryo_execute::IncompleteRead], reasons: &[TextId], home: FileId,
    columns: &[ryo_table::ColumnNumber], block: CarriedBlock, sink: &mut X,
) -> Result<(), FileRefusal> {
    let evaluate = |buffers: &mut FileBuffers<S>| {
        let supplier = std::cell::RefCell::new((file.facts, file.fact_words));
        let mut inputs = FileInputs { base, supplier: &supplier, source: input, shape, map, held: None };
        let mut resources = FileResources {
            supplier: &supplier, run: dictionary, paths: path_bytes, bytes: bytes.into(), absent: load.absent_word(),
        };
        ryo_execute::restrict_uncertain(run, plan, node, incomplete, buffers, &mut inputs, &mut resources)
            .map_err(FileRefusal::Operator)?;
        run.run(plan, node, buffers, &mut inputs, &mut resources).map_err(FileRefusal::Operator)?;
        if let ryo_operators::NodeTable::Materialized(table) = buffers.table(node) {
            let source = ryo_execute::CarrySource {
                paths, symbols: dictionary, reserved: reasons, absent: ryo_execute::AbsentWord::Known(load.absent_word()),
            };
            let packed = buffers.pack(&table, CellWord::from(u64::from(u32::from(home))), columns, &mut sink.numbers(source))
                .map_err(FileRefusal::Table)?;
            sink.rows(home, block, packed);
        }
        Ok(())
    };
    let result = if incomplete.is_empty() {
        evaluate(buffers)
    } else {
        buffers.with_restricted_frame(evaluate)
    };
    if result.is_err() {
        buffers.ended();
        buffers.request_ended();
    }
    result
}

/// Finding 2: this concrete locator can borrow a witness for less than the lifetime of the shared plan (answer.rs:199).
#[derive(Clone)]
struct ObservedLocate<'a, L> {
    /// Use the real offset operation of the injected implementation.
    locate: L,
    /// Records actual placement inside scan.
    placed: &'a std::sync::atomic::AtomicUsize,
}
impl<L: Locate> Locate for ObservedLocate<'_, L> {
    fn next_file(&mut self) { self.locate.next_file(); }
    fn place_of(&mut self, bytes: ryo_tree::PlaceBytes<'_>, at: ryo_table::Offset) -> ryo_tree::Place {
        self.placed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.locate.place_of(bytes, at)
    }
}

/// A productive fixture scans a placed finding using the borrowing locator retained at open (check_session.rs:1432).
fn place_in_scan<'a, L: Locate + Clone + Send + Sync, W: ScanUseCase<Locate = ObservedLocate<'a, L>>>(
    workers: &W, shared: &W::Shared<'_>, share: WorkerShare, job: JobRules<'_>, file: ScanFile<'_>,
    out: &mut FileAnswers<W::Store>, sink: &mut impl CrossFileSink<W::Store>, placed: &'a std::sync::atomic::AtomicUsize,
) -> ScanResult {
    let before = placed.load(std::sync::atomic::Ordering::Relaxed);
    let mut scratch = workers.open(shared, share, job);
    let result = scan_file(workers, file, &mut scratch, out, sink);
    assert!(placed.load(std::sync::atomic::Ordering::Relaxed) > before);
    scratch.close();
    result
}

/// Findings 1, 3 and 29: select the actual layout, path and bridge for the binding (check_session.rs:1397-1407).
fn read_layout(inputs: &ryo_execute::ScanInputs<'_>, enabled: &ryo_execute::EnabledRule, file: ScanFile<'_>,
    wanted: &[Relation], words: &mut Dictionary, fills: &mut [&mut dyn TableFill], notes: &Bytes)
    -> Result<ryo_execute::ProjectFileRead, FileRefusal> {
    let binding = &inputs.bindings[usize::from(enabled.binding.0)];
    match binding.layout {
        ryo_execute::BindingLayout::Selected(index) => file.project_tables[usize::from(index)]
            .file_tables(file.file, file.path, file.observe, notes, file.language, wanted, words, fills),
        ryo_execute::BindingLayout::NoneNeeded => Ok(ryo_execute::ProjectFileRead {
            partial: Vec::new(), visit_projects: 0_usize.into(),
        }),
    }
}

/// Findings 3 and 24: two equal local table numbers can refer to distinct suppliers (check_session.rs:953-957).
fn referenced_host(inputs: &ryo_execute::ScanInputs<'_>, source: &ryo_execute::HostSource,
    symbols: &mut Dictionary, writer: &mut dyn TableFill) -> Result<(), FileRefusal> {
    inputs.hosted[usize::from(source.supplier)].fill(source.table, symbols, writer)
}

/// Bind supplied addresses, then locate the selected step in the merged graph (shared.rs:17-51).
fn remapped_step<L: ryo_plan::Lower>(lower: &L, plan: &ryo_plan::Plan, rules: &[WorkerRule],
    rule: &WorkerRule, step: ryo_operators::StepNumber) -> ryo_operators::PlanNodeId {
    lower.logical(plan, rules, |_, nodes| nodes.node(rule.binding, step))
}

/// Read the admission descriptor and the binding's dynamic screen needs (batch.rs:182; check_session.rs:962).
fn needs<'a>(programs: &'a Programs, bound: &BoundPrograms, binding: &WorkerRule, screens: &'a Screens,
    step: ryo_operators::StepNumber) -> (&'a ryo_programs::RuleCoverage, &'a [ryo_programs::TreeNeed],
    ryo_operators::PlanNodeId) {
    (programs.coverage(binding.rule, binding.slice), screens.tree_needs(binding.binding), bound.node(binding.binding, step))
}

/// Preserve a carried seed while releasing request memo (finish/session.rs:309-395).
fn carry_seed<S: Tables>(buffers: &mut FileBuffers<S>, evaluated: ryo_operators::PlanNodeId, raw: u32) {
    let root = ryo_operators::PlanNodeId::from(raw);
    if let ryo_operators::NodeTable::Materialized(table) = buffers.table(evaluated) {
        buffers.seed(root, table);
        buffers.protect(&[root]);
        buffers.request_ended();
    }
}

/// A fill borrows the run dictionary only during its own call (reader_run/packet.rs:232-251).
fn drive_fill<S: Tables>(inputs: &mut impl PlanInputs<S>, resources: &mut impl Resources,
    input: ryo_operators::RelationInput, demand: &ryo_operators::Demand, buffers: &mut FileBuffers<S>)
    -> Result<(), OperatorFault> {
    inputs.fill(input, demand, buffers, resources.symbols())
}

/// Capture's path bytes stay valid while the callback assigns symbol ids (finish.rs:2359-2362).
fn intern_capture(resources: &mut impl Resources, file: CellWord) -> Result<Vec<TextId>, OperatorFault> {
    let path = resources.capture_path(file)?;
    let mut ids = Vec::new();
    resources.symbols().intern_all([Ok(<&[u8]>::from(path.bytes()))], |id| ids.push(id))?;
    Ok(ids)
}

/// Number the absent sentinel before constructing the file translation snapshot (reader_run/packet.rs:104-120).
fn reserved(source: ryo_execute::AbsentWord) -> Result<ryo_table::ReservedWords, TableError> {
    match source {
        ryo_execute::AbsentWord::Known(id) => Ok(ryo_table::ReservedWords::new(u64::from(u32::from(id)).into())),
        ryo_execute::AbsentWord::Missing => Err(TableError::MissingPublicNull),
    }
}

/// Write the selected typed row without cloning its payload (finish/answer.rs:333).
fn keep_row(writer: &mut impl ryo_table::AnswerWrite, values: Vec<CellWord>, place: ryo_execute::AnswerPlace) {
    writer.answer(values.into_boxed_slice(), ryo_table::AnswerLocation {
        line: ryo_table::Half::from(u32::from(place.line)),
        column: ryo_table::Half::from(u32::from(place.column)),
    });
}

/// Preserve the missing column's name and shape in a structural fault (finish/answer.rs:69).
fn column_fault(name: ryo_table::ColumnName, shape: Shape) -> FileRefusal {
    FileRefusal::Table(TableError::NoSuchColumn { name, shape })
}

/// Price the actual fact-versus-owned crossings in the narrow test (finish.rs:1074).
fn crossing_counts(store: &ryo_table::tables::fixtures::store::CountingStore, n: usize) {
    let c = store.crossings();
    assert_eq!(usize::from(c.owned_cell) + usize::from(c.owned_at), 0);
    assert_eq!(usize::from(c.fact_cell) + usize::from(c.fact_at), 3 * n);
    assert_eq!(c.cell_reads, c.fact_cell);
}

/// Exercise the private file view against the screen fixture (check_session.rs:1286).
fn screen_contract(file: &impl ScreenFile) {
    ryo_screen::inbound::use_cases::screen::fixtures::contract::screen_file_contract(file)
}

/// Exercise both exported project port contracts with the caller's actual packed block (frontier.rs:182).
fn project_contract<S: Tables>(population: &impl ProjectTables, sink: &mut impl CrossFileSink<S>, packed: S::Packed) {
    use ryo_execute::inbound::use_cases::scan::fixtures::contract;
    contract::project_tables_contract(population);
    contract::cross_file_sink_contract(sink, packed);
}

/// A non-static edge locator goes through new, share, open and productive scan (check_session.rs:1432,1563).
fn composed_locator<'a, E, L>(
    pass: E::ScreeningPass, run: E::Run, stores: E::Stores, bind: E::Bind, screens: E::PrepareScreens,
    locate: L, placed: &'a std::sync::atomic::AtomicUsize, catalog: E::Catalog, terms: E::Terms, kit: E::Instruments,
    inputs: ryo_execute::ScanInputs<'_>, share: WorkerShare, job: JobRules<'_>, file: ScanFile<'_>,
    out: &mut FileAnswers<<E::Stores as StoreFactory>::Store>,
    sink: &mut impl CrossFileSink<<E::Stores as StoreFactory>::Store>,
) -> ScanResult
where
    L: Locate + Clone + Send + Sync,
    E: ryo_execute::inbound::use_cases::scan::use_case::ScanEnv<Locate = ObservedLocate<'a, L>>,
{
    let locate = ObservedLocate { locate, placed };
    let scan = ryo_execute::inbound::use_cases::scan::use_case::ScanUseCaseImpl::<E>::new(
        pass, run, stores, bind, screens, locate, catalog, terms, kit,
    );
    let shared = scan.share(inputs);
    place_in_scan(&scan, &shared, share, job, file, out, sink, placed)
}

/// M3.52 consumes both loaded groups in one share; the lint-only load method is outside execute (batch.rs:265).
fn share_loads<W: ScanWorkers>(
    worker: &W, first: ryo_execute::ScanLoad<'_>, second: ryo_execute::ScanLoad<'_>,
    qualified: &[ryo_execute::ScanBinding], languages: &[ryo_execute::ScanLanguage<'_>],
    paths: &[ryo_language::SourcePath<'_>], hosted: &[&dyn HostTables], claimed: ryo_language::LanguageNumber, claimed_places: &[BindingPlace],
    unclaimed_places: &[BindingPlace], share: WorkerShare,
) {
    let loads = [first, second];
    let targets = [
        ryo_execute::ScanTarget { language: FileLanguage::Claimed(claimed), bindings: claimed_places },
        ryo_execute::ScanTarget { language: FileLanguage::Unclaimed, bindings: unclaimed_places },
    ];
    let shared = worker.share(ryo_execute::ScanInputs { loads: &loads, bindings: qualified, languages, targets: &targets, paths, hosted });
    worker.open(&shared, share, JobRules(targets[0].bindings)).close();
    worker.open(&shared, share, JobRules(targets[1].bindings)).close();
}

/// M1.45 addresses the actual supplied table by its alias (check_session/shared.rs:30).
fn supplied<S: Tables>(base: &ryo_plan::GivenBase, inputs: &impl PlanInputs<S>) -> Option<ryo_operators::HeldRows<S::Table>> {
    let address = ryo_operators::InputNumber::from(u32::from(base.alias) as usize);
    supplied_input(&ryo_operators::PlanInput::Supplied(address), inputs)
}

/// Read the supplied alias encoded by the plan or leave other inputs to their own producers (check_session/shared.rs:30).
fn supplied_input<S: Tables>(input: &ryo_operators::PlanInput<'_>, inputs: &impl PlanInputs<S>)
    -> Option<ryo_operators::HeldRows<S::Table>> {
    match input {
        ryo_operators::PlanInput::Supplied(number) => Some(inputs.supplied(*number)),
        _ => None,
    }
}

/// M2.96 forms an opaque request index for a frontier, retaining the qualified binding (frontier.rs:182).
fn empty_frontier<S: Tables>(sink: &mut impl CrossFileSink<S>, file: FileId, place: BindingPlace,
    request: u32, partial: &[PartialRead]) {
    sink.frontier(file, place, RequestPlace::from(request), CutFrontier::Empty { partial });
}

/// M1.74 verifies composition can feed the configured preparer into the merged graph (check_session.rs:989).
fn prepare_shared<K: ryo_operators::KernelPrepare + Clone, I: ryo_measure::Instruments>(
    kernels: &K, kit: I, graph: &ryo_operators::LogicalProgram<'_>, words: &mut Dictionary,
) -> Result<ryo_operators::PreparedProgram, OperatorFault> {
    use ryo_operators::Prepare;
    ryo_operators::prepare::service::PrepareService::new(kernels.clone(), kit).prepare(graph, words)
}

/// M2.113 checks literal conversion and name construction during constant evaluation.
const NAME: ryo_language::contract::ExpectedText =
    ryo_language::contract::name(ryo_language::contract::ExpectedName::literal(b"name"));

/// W9 binds one target's places for one load, retaining each binding's alias assignments (check_session.rs:898-906).
fn bind_target<B: Bind>(
    bind: &B, inputs: &ryo_execute::ScanInputs<'_>, target: &ryo_execute::ScanTarget<'_>,
    load: ryo_table::Count, mut resolve: impl FnMut(BindingPlace, &ryo_execute::ScanBinding) -> WorkerRule,
    words: &mut Dictionary,
) -> BoundPrograms {
    let mut bindings = Vec::new();
    for &place in target.bindings {
        let binding = &inputs.bindings[usize::from(place.0)];
        if binding.load == load {
            bindings.push(resolve(place, binding));
        }
    }
    let language = match &target.language {
        FileLanguage::Claimed(number) => BindLanguage::Claimed(inputs.languages[u32::from(*number) as usize].linked),
        FileLanguage::Unclaimed => BindLanguage::Unclaimed,
    };
    bind.bind(inputs.loads[usize::from(load)].programs, BindRequest { language, bindings: &bindings }, words)
}
