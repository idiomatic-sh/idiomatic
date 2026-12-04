// Compile probes of application/execute: its listed interface used the way the moved code uses it.
use std::collections::HashMap;
use std::hash::Hash;
use std::sync::{Arc, Mutex};

use ryo_execute::inbound::use_cases::scan::interface::{ScanUseCase, ScanWorkers};
use ryo_execute::{
    BindingRefusal, CarriedBlock, CarriedInput, CrossFileSink, CutFrontier, EnabledRules, FileAnswers,
    FileLanguage, FileRefusal, HostTables, JobRules, PartialRead, ProjectRefusal, ProjectTables, RequestPlace,
    ScanCounters, ScanError, ScanFile, ScanScratch, SelectionNumber,
};
use ryo_language::{Bytes, Coverage, FactSource, FillCompleteness, LanguageNumber, ManifestText, WalkEngine};
use ryo_operators::{FileBuffers, HostedNumber, OperatorFault, PlanInputs, Resources, RuleOrdinal, Run};
use ryo_plan::{NodeDemand, WorkerRule};
use ryo_programs::{Bind, BindLanguage, BindRequest, BoundPrograms, LinkedLanguage, Programs};
use ryo_relations::{
    AbsenceCause, Catalog, Expansions, FactForm, FileId, NodeExtent, Relation, Terms, TermsService,
};
use ryo_screen::{ScreenFile, Screens};
use ryo_symbols::{Dictionary, Intern, TextBytes, TextId};
use ryo_table::{
    CarryNumbers, CellWord, ColumnIndex, IndexKey, Shape, StoreFactory, TableError, TableFill, Tables, WorkerShare,
};
use ryo_tree::Locate;

/// Finding 1 and ledger L46: `open` is handed the job's rules and the scratch keeps them for as long as it lives, so the
/// worker's first file of a language can bind over them later (mirrors `for &index in selected {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:900).
fn open_job<'s, 'p, W: ScanWorkers>(
    workers: &W,
    shared: &'s W::Shared<'p>,
    share: WorkerShare,
    rules: &'s [RuleOrdinal],
) -> ScanScratch<'s, W::Store> {
    workers.open(shared, share, JobRules(rules))
}

/// Finding 1 and ledger L46: a language binds the job's rules only, never every rule of the call, interning into the
/// worker's dictionary (mirrors `if !needed { continue; }` @2a207464c:crates/ryo/crates/executor/src/check_session.rs:953).
fn bind_job<B: Bind>(
    bind: &B,
    programs: &Programs,
    language: &LinkedLanguage,
    job: &JobRules<'_>,
    words: &mut Dictionary,
) -> BoundPrograms {
    bind.bind(programs, BindRequest { language: BindLanguage::Claimed(language), rules: job.0 }, words)
}

/// What `scan` keeps per rule selection: build 139's `FileDemand`, here the relations filled and the refused rules.
struct FileDemand {
    /// The relations the selection's rules read (build 139's `facts` mask).
    facts: Vec<Relation>,
    /// The rules whose binding refused, with the refusal's sentence.
    refused: Vec<(RuleOrdinal, BindingRefusal)>,
}

/// Ledger L46 (proof): an enabled rule set names its selection.
fn n(e: &EnabledRules<'_>) -> SelectionNumber {
    e.selection
}

/// Finding 4 and ledger L46: a file's demand is made once per selection and reused by every later file with that
/// selection, in a map the scratch keeps (mirrors `&*demands.entry(key).or_insert_with(demand)`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1049).
fn demand_of<'d>(
    demands: &'d mut rustc_hash::FxHashMap<SelectionNumber, FileDemand>,
    rules: &EnabledRules<'_>,
    bound: &BoundPrograms,
) -> &'d FileDemand {
    demands.entry(n(rules)).or_insert_with(|| {
        let mut demand = FileDemand { facts: Vec::new(), refused: Vec::new() };
        for enabled in rules.rules {
            match bound.reads(enabled.rule) {
                Ok(reads) => demand.facts.extend(reads.filled.iter().map(|read| read.relation)),
                Err(refusal) => demand.refused.push((enabled.rule, BindingRefusal(refusal.to_string().into()))),
            }
        }
        demand
    })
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
    fn identify(&mut self, key: K) -> CrossingOutput {
        let next = CrossingOutput(u32::try_from(self.outputs.len()).unwrap_or(u32::MAX));
        *self.outputs.entry(key).or_insert(next)
    }
}

/// One language's part of a worker: its bound programs and its own buffers, opened together on the worker's first file
/// of the language.
struct LanguageRun<S: Tables> {
    /// The worker's binding of this language.
    bound: BoundPrograms,
    /// The node records and rows of this language's merged plan.
    buffers: FileBuffers<S>,
}

/// Finding 2 and ledger L22: each language gets its own `FileBuffers` from the injected factory, beside its bound
/// programs, as build 139 makes a fresh evaluator per reader visit (mirrors `let mut exec = Exec::new(&plan);`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:990).
fn open_language<F: StoreFactory>(stores: &F, share: WorkerShare, bound: BoundPrograms) -> LanguageRun<F::Store> {
    LanguageRun { bound, buffers: FileBuffers::open(stores, share) }
}

/// Finding 2 and ledger L25 (proof): a rule runs over its own language's plan and buffers; after a rule's fault the
/// buffers end the request (mirrors `exec.release_request();`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1579).
fn run_rule<S: Tables, R: Run<S>, P: PlanInputs<S>, Q: Resources>(
    run: &R,
    language: &mut LanguageRun<S>,
    rule: RuleOrdinal,
    inputs: &mut P,
    resources: &mut Q,
) -> Result<(), OperatorFault> {
    let node = language.bound.emit(rule).node;
    let answer = run.run(language.bound.plan(), node, &mut language.buffers, inputs, resources);
    if answer.is_err() {
        language.buffers.request_ended();
    }
    answer
}

/// Ledger L23 (proof): the driver reads the language's kind and field words through the inputs execute implements.
fn k<S: Tables, P: PlanInputs<S>>(p: &P) -> usize {
    p.kind_words().len() + p.field_words().len()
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

/// Ledger L47 (proof): the screen reads a word's text from execute's per-file view.
fn t<F: ScreenFile>(f: &F, w: TextId) -> usize {
    f.text(w).0.len()
}

/// Ledger L14 (proof): one `Locate` per worker, cloned from the injected one at `open`.
fn locate_clone<L: Locate + Clone + Send + Sync>(l: &L) -> L {
    l.clone()
}

/// Ledger L20 (proof) and note 14: the relation constants moved callers name, and `Terms` through its unit service named
/// where called (mirrors `ryo_relations::domain::terms::service::reason_name(cause)`
/// @2a207464c:crates/ryo/crates/executor/src/reader.rs:44).
fn constants(cause: AbsenceCause) -> usize {
    let _ = (ryo_relations::CONTEXT, ryo_relations::DIAGNOSTIC_BASE, ryo_relations::UNPARSED);
    TermsService::default().reason_name(cause).0.len()
}

/// Ledger L34 (proof): the one column index, the line probe's.
fn g(i: &ColumnIndex) -> usize {
    i.get(IndexKey(0)).0.len()
}

/// Ledger L76 (proof, plan's half; ryoql is not on this crate's IMPORTS line): the rules a worker binds, each with
/// the bases given to it.
fn w(r: &[WorkerRule]) -> usize {
    r.len()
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
    fn fill(&self, relation: HostedNumber, words: &mut Dictionary, fill: &mut dyn TableFill) {
        let index = usize::try_from(relation.0).unwrap_or(usize::MAX);
        for cells in self.columns.get(index).into_iter().flatten() {
            let mut column = fill.take();
            column.extend(cells.iter().map(|cell| match cell {
                HostCell::Number(number) => CellWord(*number),
                HostCell::Text(text) => CellWord(u64::from(words.intern(TextBytes(text.as_bytes())).0)),
            }));
            fill.column(column);
        }
    }
}

/// Project's per-request population as a `ProjectTables`: the files the inventory lists, each with its rows.
struct Population {
    /// The listed files and, per wanted relation, its cells for that file.
    files: HashMap<FileId, Vec<(Relation, Vec<CellWord>)>>,
    /// The listed paths, for the refusal's text.
    paths: HashMap<FileId, Box<str>>,
}

/// Note 12: a file the inventory does not list is refused with build 139's text through `FileRefusal::Project` (mirrors
/// `.map_err(|_| format!("{path} is not in the project inventory"))?;`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:219).
impl ProjectTables for Population {
    fn file_tables(
        &self,
        file: FileId,
        _notes: &Bytes,
        _language: FileLanguage,
        wanted: &[Relation],
        _words: &mut Dictionary,
        fills: &mut [&mut dyn TableFill],
    ) -> Result<Vec<PartialRead>, FileRefusal> {
        let Some(rows) = self.files.get(&file) else {
            let path = self.paths.get(&file).map_or("", |path| path);
            return Err(FileRefusal::Project(ProjectRefusal(format!("{path} is not in the project inventory").into())));
        };
        for (fill, relation) in fills.iter_mut().zip(wanted) {
            let mut column = fill.take();
            column.extend(rows.iter().filter(|(of, _)| of == relation).flat_map(|(_, cells)| cells.iter().copied()));
            fill.column(column);
        }
        Ok(Vec::new())
    }
}

/// What one cut rule's part of a file names, kept by the hand-over past the borrowed `CutFrontier`.
enum KeptPart {
    /// One input per crossing.
    Rows(Vec<CarriedInput>),
    /// No row in this file.
    Empty,
    /// Not run for rejected syntax.
    SyntaxRejected,
    /// Refused in this file.
    Refused,
}

/// Project's per-worker hand-over as a `CrossFileSink`: blocks by file and number, parts by rule and request, notes and
/// manifests, behind a `Mutex` the coordinator drains.
struct Handover<S: Tables> {
    /// The packed blocks of each file.
    blocks: HashMap<(FileId, CarriedBlock), S::Packed>,
    /// Each cut rule's part of each file.
    parts: Vec<(FileId, RuleOrdinal, RequestPlace, KeptPart)>,
    /// The notes each language wrote.
    notes: Mutex<HashMap<FileId, (LanguageNumber, Bytes)>>,
    /// The manifests read.
    manifests: HashMap<FileId, ManifestText>,
}

/// The hand-over keeps the worker's numbering (ledger L38).
impl<S: Tables> CarryNumbers for Handover<S> {
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
        Ok(file)
    }
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
        Ok(word)
    }
}

/// Decision 15: blocks then parts, keyed by file, rule and request (mirrors `world.frontiers.insert(slot, frontier);`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:182).
impl<S: Tables> CrossFileSink<S> for Handover<S> {
    fn rows(&mut self, file: FileId, block: CarriedBlock, rows: S::Packed) {
        self.blocks.insert((file, block), rows);
    }
    fn frontier(&mut self, file: FileId, rule: RuleOrdinal, request: RequestPlace, part: CutFrontier<'_>) {
        let kept = match part {
            CutFrontier::Rows { inputs, .. } => KeptPart::Rows(inputs.to_vec()),
            CutFrontier::Empty { .. } => KeptPart::Empty,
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
    scratch: &mut ScanScratch<'_, U::Store>,
    findings: &mut FileAnswers<U::Store>,
    sink: &mut X,
) -> Result<ScanCounters, ScanError> {
    let enabled = file.rules.rules.len();
    let counters = scan.scan(file, scratch, findings, sink)?;
    let _ = enabled == findings.rules.len();
    Ok(counters)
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
    buffers: &mut FileBuffers<S>,
    table: &S::Table,
    answer: &S::Prepared,
    emit: (ryo_table::ColumnNumber, &[ryo_table::ColumnNumber]),
    admitted: &[FileId],
    joined: &L,
    paths: &[ryo_language::SourcePath<'_>],
) -> Result<(S::Answers, ryo_execute::AnswerWords), FileRefusal> {
    let words = ryo_execute::AnswerWords::new();
    let shape = ryo_execute::AnswerEmit {
        subject: emit.0,
        key: emit.1,
        rows: ryo_execute::RowKeeping::EveryRow,
        admitted: ryo_execute::AdmittedFiles::Listed(admitted),
        origin: ryo_execute::NodeOrigin::InCell,
    };
    let unplaced = |_row: ryo_table::RowNumber| {
        Ok(ryo_execute::AnswerPlace { line: ryo_tree::Line(0), column: ryo_tree::LineColumn(0) })
    };
    let rows = ryo_execute::AnswerTable { table, prepared: answer }.publish(&words, buffers, shape, joined, paths, unplaced)?;
    Ok((rows, words))
}

/// PM ruling on R-EX-8: the scan's own evaluated rule goes through the same publish, its node cells from the visited
/// file and every row admitted, each kept row placed while the tree is lent (mirrors `publish_table(exec, run,
/// (binding, emit), rule, subject, keys, &t, Some(frame.file as usize), plan.every_row, &mut rows, |_, _| Ok(true))?;`
/// @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:434).
fn publish_in_scan<S: Tables, L: ryo_symbols::Lookup, P: FnMut(ryo_table::RowNumber) -> Result<ryo_execute::AnswerPlace, FileRefusal>>(
    words: &ryo_execute::AnswerWords,
    buffers: &mut FileBuffers<S>,
    table: &S::Table,
    answer: &S::Prepared,
    emit: ryo_execute::AnswerEmit<'_>,
    worker: &L,
    paths: &[ryo_language::SourcePath<'_>],
    place: P,
) -> Result<S::Answers, FileRefusal> {
    ryo_execute::AnswerTable { table, prepared: answer }.publish(words, buffers, emit, worker, paths, place)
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

/// Screen request R-SCR-1: the worker's first file of a language prepares its screens with the requirement cache lint
/// keeps beside the loaded `Programs`, handed through `ScanInputs` (mirrors `let (clauses, computed) =
/// program.requirements(reader_id, || {` @2a207464c:crates/ryo/crates/executor/src/check_session.rs:962).
fn prepare_language<P: ryo_screen::inbound::use_cases::prepare_screens::interface::PrepareScreensUseCase>(
    prepare: &P,
    inputs: &ryo_execute::ScanInputs<'_>,
    bound: &BoundPrograms,
    words: &mut Dictionary,
) -> Screens {
    prepare.prepare_screens(inputs.programs, inputs.requirements, bound, ryo_screen::ScreenTarget::Unclaimed, words)
}
