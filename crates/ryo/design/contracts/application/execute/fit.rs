// Compile probes of application/execute: its listed interface used the way the moved code uses it.
use std::collections::HashMap;
use std::hash::Hash;
use std::sync::{Arc, Mutex};

use ryo_execute::inbound::use_cases::scan::interface::{ScanUseCase, ScanWorkers, WorkerState};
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
    workers: &'s W,
    shared: &'s W::Shared<'p>,
    share: WorkerShare,
    rules: &'s [BindingPlace],
) -> W::Scratch<'s> {
    workers.open(shared, share, JobRules(rules))
}

/// Finding 1 and ledger L46: owner binds the selected language/load WorkerRules before spread, interning into the
/// call dictionary (mirrors `if !needed { continue; }` @2a207464c:crates/ryo/crates/executor/src/check_session.rs:953).
fn bind_job<B: Bind>(
    bind: &B,
    programs: &Programs,
    language: &LinkedLanguage,
    bindings: &[WorkerRule], kind_words: &[CellWord],
    words: &mut Dictionary,
) -> BoundPrograms {
    bind.bind(programs, BindRequest { language: BindLanguage::Claimed(language), bindings, kind_words }, words)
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
                Err(why) => demand.refused.push((enabled.binding, BindingRefusal::from(why.to_string()))),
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
    /// The worker's binding of this prepared group.
    bound: &'p BoundPrograms,
    /// The node records and rows of this group's merged plan.
    buffers: FileBuffers<S>,
}

/// Finding 2 and ledger L22: each compatible load and target gets its own `FileBuffers` from the injected factory, beside its bound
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
    if language.bound.reads(rule).is_err() { return Err(OperatorFault::MissingInput); }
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
    ryo_table::row_lookup::service::get(i, IndexKey::from(0_u64)).0.len()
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
    fn reads_in_visit(&self) -> ryo_language::NoteRequest { ryo_language::NoteRequest::Unwanted }
    fn witness(&self, part: Relation, _path: ryo_language::SourcePath<'_>, file: FileId,
        _: &mut Dictionary, fill: &mut dyn TableFill) -> ryo_execute::WitnessAvailability {
        let Some(rows) = self.files.get(&file) else { return ryo_execute::WitnessAvailability::Unavailable };
        let Some((_, cells)) = rows.iter().find(|(relation, _)| *relation == part) else {
            return ryo_execute::WitnessAvailability::Unavailable;
        };
        let mut column = fill.take();
        column.extend(cells.iter().copied());
        fill.column(column);
        ryo_execute::WitnessAvailability::Known
    }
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
            return Err(FileRefusal::Project(ProjectRefusal::from(format!("{path} is not in the project inventory"))));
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
    /// Recover destination path spellings in assigned file-number order.
    paths: Vec<Box<str>>,
    /// Assign text numbers in the transfer dictionary.
    symbols: Dictionary,
    /// Destination reserved reasons, in canonical order.
    reasons: HashMap<LanguageNumber, Vec<TextId>>,
    /// The transfer world's reserved absent word.
    absent: ryo_execute::AbsentWord,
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
    path_numbers: &'a mut HashMap<Box<str>, CellWord>,
    /// Append the first reference to a path in the same order as its destination number.
    paths: &'a mut Vec<Box<str>>,
    /// Only the current source dictionary can interpret the keys of this memo.
    words: HashMap<TextId, CellWord>,
    /// Destination dictionary outlives this pack.
    destination: &'a mut Dictionary,
    /// Destination equivalents in reason order.
    reasons: &'a [TextId],
    /// Destination absent id.
    absent: &'a ryo_execute::AbsentWord,
}

impl CarryNumbers for Transfer<'_> {
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
        let index = usize::try_from(u64::from(file)).map_err(|_| TableError::UnboundFile { file })?;
        let path = self.source.paths.get(index).ok_or(TableError::UnboundFile { file })?;
        let spelling: &str = path.as_ref();
        if let Some(number) = self.path_numbers.get(spelling) { return Ok(*number); }
        let next = CellWord::from(self.paths.len() as u64);
        self.paths.push(spelling.into());
        self.path_numbers.insert(spelling.into(), next);
        Ok(next)
    }
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
        let raw = u32::try_from(u64::from(word)).map_err(|_| TableError::UnboundWord { word })?;
        let id = TextId::from(raw);
        if let Some(cached) = self.words.get(&id) { return Ok(*cached); }
        let mapped = if matches!(self.source.absent, ryo_execute::AbsentWord::Known(absent) if absent == id) {
            match self.absent {
                ryo_execute::AbsentWord::Known(id) => *id,
                ryo_execute::AbsentWord::Missing => return Err(TableError::MissingPublicNull),
            }
        } else if let Some(place) = self.source.reserved.iter().position(|reason| *reason == id) {
            *self.reasons.get(place).ok_or(TableError::UnboundWord { word })?
        } else if u64::from(raw) < u64::from(self.source.symbols.count()) {
            self.destination.intern(self.source.symbols.text(id))
        } else {
            return Err(TableError::UnboundWord { word });
        };
        let mapped = CellWord::from(u64::from(u32::from(mapped)));
        self.words.insert(id, mapped);
        Ok(mapped)
    }
}

/// Decision 15: blocks then parts, keyed by file, rule and request (mirrors `world.frontiers.insert(slot, frontier);`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:182).
impl<S: Tables> CrossFileSink<S> for Handover<S> {
    fn numbers<'a>(&'a mut self, source: ryo_execute::CarrySource<'a>) -> impl CarryNumbers + 'a {
        let reasons = match source.language {
            FileLanguage::Claimed(number) => self.reasons.get(&number).map_or(&[][..], Vec::as_slice),
            FileLanguage::Unclaimed => &[],
        };
        Transfer { source, paths: &mut self.paths, words: HashMap::new(), path_numbers: &mut self.path_numbers, destination: &mut self.symbols,
            reasons, absent: &self.absent }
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
fn scan_file<'s, U: ScanUseCase, X: CrossFileSink<U::Store>>(
    scan: &'s U,
    file: ScanFile<'_>,
    scratch: &mut U::Scratch<'s>,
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
    plan: &ryo_operators::PreparedProgram,
    absent: ryo_execute::AbsentWord,
    bound: &ryo_programs::BoundEmit,
    admitted: &[FileId],
    joined: &L,
    paths: &[ryo_language::SourcePath<'_>],
) -> Result<(S::Answers, ryo_execute::AnswerWords), FileRefusal> {
    
    let shape = ryo_execute::AnswerEmit {
        bound,
        rows: policy,
        admitted: ryo_execute::AdmittedFiles::Listed(admitted),
        origin: ryo_execute::NodeOrigin::InCell,
    };
    let unplaced = |_row: ryo_table::RowNumber| {
        Ok(ryo_execute::AnswerPlace { line: ryo_tree::Line::from(0), column: ryo_tree::LineColumn::from(0) })
    };
    let rows = ryo_execute::AnswerTable::<S>::publish(words, buffers, plan, shape, absent, joined, paths, unplaced)?;
    Ok((rows, words.clone()))
}

/// Lend the scan probe's symbol spellings in file-local ID order during publication.
struct ScanLookup<'a>(&'a [&'a [u8]]);

impl Lookup for ScanLookup<'_> {
    fn count(&self) -> ryo_symbols::TextCount {
        u64::try_from(self.0.len()).unwrap().into()
    }

    fn find(&self, spelling: TextBytes<'_>) -> ryo_symbols::TextLookup {
        let bytes = <&[u8]>::from(spelling);
        match self.0.iter().position(|word| *word == bytes) {
            Some(index) => ryo_symbols::TextLookup::Found(u32::try_from(index).unwrap().into()),
            None => ryo_symbols::TextLookup::Missing,
        }
    }

    fn text(&self, id: TextId) -> TextBytes<'_> {
        self.0[u32::from(id) as usize].into()
    }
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
    lookup: &ScanLookup<'_>,
    absent: ryo_execute::AbsentWord,
    emit: ryo_execute::AnswerEmit<'_>,
    paths: &[ryo_language::SourcePath<'_>],
    place: P,
) -> Result<ryo_execute::RuleAnswer<S>, FileRefusal> {
    run.run(plan, node, buffers, inputs, resources).map_err(FileRefusal::Operator)?;
    match buffers.table(node) {
        ryo_operators::NodeTable::Materialized(_) => {
            let rows = ryo_execute::AnswerTable::<S>::publish(words, buffers, plan, emit, absent, lookup, paths, place)?;
            Ok(ryo_execute::RuleAnswer::Rows { rows, words: words.clone(), partial: Vec::new() })
        }
        ryo_operators::NodeTable::Empty => Ok(ryo_execute::RuleAnswer::Empty { partial: Vec::new() }),
        ryo_operators::NodeTable::Absent => Err(FileRefusal::Operator(OperatorFault::NotRun)),
    }
}

/// The scan's emit as one file's: every row admitted, node cells from the visited file.
fn scan_emit(file: FileId, bound: &ryo_programs::BoundEmit, rows: ryo_execute::RowKeeping) -> ryo_execute::AnswerEmit<'_> {
    ryo_execute::AnswerEmit { bound, rows, admitted: ryo_execute::AdmittedFiles::Every, origin: ryo_execute::NodeOrigin::File(file) }
}

/// Screen request R-SCR-4: the file's view tells the screen whether the parse was recovered, from the lent file's
/// syntax completeness; an unlent file is whole (mirrors `(Incomplete, _) => Recovery::LexicallyCompleteSyntaxErrors,`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1101).
fn parse_of<F: FactSource>(lend: &ryo_execute::FileLend<'_, '_, F>) -> ryo_screen::ParseRecovery {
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
type Supplier<'f, F> = std::cell::RefCell<(&'f mut F, &'f mut Dictionary)>;

/// The input view of a numeric relation with a file-local fill cache (reader_run/packet.rs:210).
struct FileInputs<'a, 'f, S: Tables, P, F: FactSource> {
    /// Other supplied inputs for this plan.
    base: &'a P,
    /// A short reborrow serves either fill or render.
    supplier: &'a Supplier<'f, F>,
    /// The one numeric relation of this fixture.
    source: (ryo_operators::RelationInput, Relation),
    /// Prepared table and translation of the numeric fixture.
    shape: &'a S::Prepared,
    /// The actual result read on subsequent asks.
    held: Option<S::Table>,
}

impl<S: Tables, P: PlanInputs<S>, F: FactSource> PlanInputs<S> for FileInputs<'_, '_, S, P, F> {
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
            return Err(OperatorFault::Fill(ryo_operators::FillMessage::from(String::from("incomplete numeric fixture"))));
        }
        let validated = buffers.filled(filler)
            .map_err(|e| OperatorFault::Fill(ryo_operators::FillMessage::from(e.to_string())))?;
        self.held = Some(buffers.bound(&validated));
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
struct FileResources<'a, 'f, F: FactSource> {
    /// Supplier shared with the fill view.
    supplier: &'a Supplier<'f, F>,
    /// Run numbering is independent of file numbering.
    run: &'a mut Dictionary,
    /// Valid file paths, including a present empty path.
    paths: &'a [Arc<std::path::Path>],
    /// Bytes retained for this visit.
    bytes: &'a [u8],
    /// Loaded absent id.
    absent: TextId,
}

/// The driver borrows one renderer for the step (reader_run/packet.rs:477-484).
struct Renderer<'a, 'f, F: FactSource> {
    /// The visit's rendering provider and file words.
    supplier: &'a Supplier<'f, F>,
    /// Assign run words in request order.
    run: &'a mut Dictionary,
}

impl<F: FactSource> ryo_operators::RenderRows for Renderer<'_, '_, F> {
    fn render<'a>(&mut self, requests: impl Iterator<Item = ryo_operators::RenderRequest<'a>>,
        mut emit: impl FnMut(ryo_operators::RenderOutcome) -> Result<(), OperatorFault>) -> Result<(), OperatorFault> {
        use ryo_operators::RenderOutcome;
        let mut lend = self.supplier.borrow_mut();
        let (facts, words) = &mut *lend;
        for request in requests {
            let context = request.context;
            let outcome = facts.render(request, words).map_err(|error| OperatorFault::RenderRefused {
                refusal: ryo_operators::RenderRefusal::from(error.to_string()),
            })?;
            match outcome {
                RenderOutcome::Rendered(id) => emit(RenderOutcome::Rendered(self.run.intern(words.text(id))))?,
                RenderOutcome::NotApplicable => emit(RenderOutcome::NotApplicable)?,
                RenderOutcome::Unsupported(reason) => return Err(OperatorFault::UnsupportedRender {
                    context: context.clone(), reason,
                }),
            }
        }
        Ok(())
    }
}

impl<'f, F: FactSource> Resources for FileResources<'_, 'f, F> {
    type Render<'a> = Renderer<'a, 'f, F> where Self: 'a;
    fn renderer(&mut self) -> Self::Render<'_> { Renderer { supplier: self.supplier, run: self.run } }
    fn path(&self, file: CellWord) -> TextBytes<'_> {
        usize::try_from(u64::from(file)).ok().and_then(|i| self.paths.get(i)).map_or(&[][..], |path| path.as_os_str().as_encoded_bytes()).into()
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
fn run_and_carry<F: FactSource, S: Tables, P: PlanInputs<S>, R: Run<S>, X: CrossFileSink<S>>(
    file: ryo_language::NumberedFile<'_, F>, load: &Programs, base: &P, run: &R, dictionary: &mut Dictionary,
    plan: &ryo_operators::PreparedProgram, node: ryo_operators::PlanNodeId, buffers: &mut FileBuffers<S>,
    input: (ryo_operators::RelationInput, Relation), shape: &S::Prepared, language: FileLanguage,
    bytes: ryo_language::ByteSlice<'_>, path_bytes: &[Arc<std::path::Path>], paths: &[ryo_language::SourcePath<'_>],
    incomplete: &[ryo_execute::IncompleteRead], reasons: &[TextId], home: FileId,
    columns: &[ryo_table::ColumnNumber], block: CarriedBlock, sink: &mut X,
) -> Result<(), FileRefusal> {
    let evaluate = |buffers: &mut FileBuffers<S>| {
        let supplier = std::cell::RefCell::new((file.facts, file.fact_words));
        let mut inputs = FileInputs { base, supplier: &supplier, source: input, shape, held: None };
        let mut resources = FileResources {
            supplier: &supplier, run: dictionary, paths: path_bytes, bytes: bytes.into(), absent: load.absent_word(),
        };
        ryo_execute::restrict_uncertain(run, plan, node, incomplete, buffers, &mut inputs, &mut resources)
            .map_err(FileRefusal::Operator)?;
        run.run(plan, node, buffers, &mut inputs, &mut resources).map_err(FileRefusal::Operator)?;
        if let ryo_operators::NodeTable::Materialized(table) = buffers.table(node) {
            let source = ryo_execute::CarrySource {
                language, paths, symbols: dictionary, reserved: reasons, absent: ryo_execute::AbsentWord::Known(load.absent_word()),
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
        ryo_execute::AbsentWord::Known(id) => Ok(ryo_table::table::service::reserved_words(u64::from(u32::from(id)).into())),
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

/// Count the actual accesses through a local store reader or cursor (finish.rs:1074).
#[derive(Clone, Copy)]
struct CountedRead<'a, R> {
    /// The test store lends its actual reader or cursor.
    inner: R,
    /// The factory selects the counter for this operation and storage class.
    reads: &'a std::cell::Cell<usize>,
}

impl<R: ryo_table::StoredRead> ryo_table::StoredRead for CountedRead<'_, R> {
    fn width(&self) -> ryo_table::Count { self.inner.width() }
    fn rows(&self) -> ryo_table::RowCount { self.inner.rows() }
    fn kind(&self, col: ryo_table::ColumnNumber) -> ryo_table::CellKind { self.inner.kind(col) }
    fn cell(&self, row: ryo_table::RowNumber, col: ryo_table::ColumnNumber) -> CellWord {
        self.reads.set(self.reads.get() + 1);
        self.inner.cell(row, col)
    }
}

impl<R: ryo_table::ColumnRead> ryo_table::ColumnRead for CountedRead<'_, R> {
    fn at(&self, row: ryo_table::RowNumber) -> CellWord {
        self.reads.set(self.reads.get() + 1);
        self.inner.at(row)
    }
}

/// Read the fixture relation in place for the two roots used to measure execute's crossings (finish.rs:1074).
struct CrossingRun {
    /// Identifies the language relation filled by execute.
    relation: ryo_operators::RelationInput,
    /// Names the root whose two predicate columns match in every fixture row.
    select: ryo_operators::PlanNodeId,
    /// Names the root whose keys are all absent from the computed right side.
    anti: ryo_operators::PlanNodeId,
    /// The computed right side's single key.
    excluded: CellWord,
}

impl<S: Tables> Run<S> for CrossingRun {
    fn run(&self, _: &ryo_operators::PreparedProgram, root: ryo_operators::PlanNodeId, buffers: &mut FileBuffers<S>,
        inputs: &mut impl PlanInputs<S>, _: &mut impl Resources) -> Result<(), OperatorFault> {
        use ryo_table::{ColumnRead, StoredRead, TableRead};
        let table = match inputs.facts(self.relation) {
            ryo_operators::FactRows::Lent(table) => table,
            ryo_operators::FactRows::Refused(reason) => return Err(reason),
        };
        let reader = buffers.read(&table);
        let rows = 0..u32::try_from(usize::from(reader.rows())).unwrap();
        if root == self.select {
            for row in rows {
                if reader.cell(row.into(), 0u32.into()) != reader.cell(row.into(), 1u32.into()) {
                    return Err(OperatorFault::Unbound);
                }
            }
        } else if root == self.anti {
            let keys = reader.column(2u32.into());
            if rows.into_iter().any(|row| keys.at(row.into()) == self.excluded) {
                return Err(OperatorFault::Unbound);
            }
        } else {
            return Err(OperatorFault::Unbound);
        }
        buffers.seed(root, table);
        Ok(())
    }

    fn as_of_excluding(&self, _: &ryo_operators::PreparedProgram, _: ryo_operators::PlanNodeId, _: &[CellWord],
        _: &mut FileBuffers<S>, _: &mut impl PlanInputs<S>, _: &mut impl Resources) -> Result<(), OperatorFault> {
        Err(OperatorFault::Unbound)
    }
}

/// Keep instrumentation out of the allocation measurement and the timed benchmark.
#[derive(Clone, Copy)]
struct LocalOff;

impl ryo_measure::Instruments for LocalOff {
    type Start = ();
    fn enter(&self, _: PointName) {}
    fn leave(&self, _: (), _: RowsIn, _: RowsOut) {}
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

/// Run the two predicates and the key read with separate fact and owned counters (finish.rs:1074).
fn crossing_counts(n: usize, scan: impl FnOnce(&[std::cell::Cell<usize>; 4])) {
    let counts = Default::default();
    scan(&counts);
    let [fact_cell, fact_at, owned_cell, owned_at] = counts;
    assert_eq!(owned_cell.get() + owned_at.get(), 0);
    assert_eq!(fact_cell.get() + fact_at.get(), 3 * n);
}

/// A non-static edge locator goes through new, share, open and productive scan (check_session.rs:1432,1563).
fn composed_locator<'a, E, L>(
    pass: E::ScreeningPass, run: E::Run, stores: E::Stores, bind: E::Bind, screens: E::PrepareScreens,
    locate: L, placed: &'a std::sync::atomic::AtomicUsize, catalog: E::Catalog, terms: E::Terms, openers: E::Openers, kit: E::Instruments,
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
        pass, run, stores, bind, screens, locate, catalog, terms, openers, kit,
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

/// A local preparer records the supplied kind words and returns an empty prepared value (check_session.rs:989).
#[derive(Default)]
struct LocalPrepare(Mutex<Vec<CellWord>>);

impl ryo_operators::Prepare for LocalPrepare {
    fn prepare(&self, _: &ryo_operators::LogicalProgram<'_>, kinds: &[CellWord], _: &mut impl Intern)
        -> Result<ryo_operators::PreparedProgram, OperatorFault> {
        self.0.lock().unwrap().extend_from_slice(kinds);
        Ok(Default::default())
    }
}

/// W9 binds one target's places for one load, retaining each binding's alias assignments (check_session.rs:898-906).
fn bind_target<B: Bind>(
    bind: &B, inputs: &ryo_execute::ScanInputs<'_>, target: &ryo_execute::ScanTarget<'_>,
    load: ryo_table::Count, kind_words: &[CellWord],
    words: &mut Dictionary,
) -> BoundPrograms {
    let mut bindings = Vec::new();
    for &place in target.bindings {
        let binding = &inputs.bindings[usize::from(place.0)];
        if binding.load == load {
            let given = binding.given.iter().map(|base| ryo_plan::GivenBase {
                relation: base.relation, alias: base.alias,
            }).collect();
            let local = inputs.bindings[..usize::from(place.0)].iter().filter(|b| b.load == load).count();
            bindings.push(WorkerRule { rule: binding.rule, binding: ryo_plan::BindingNumber(local.into()),
                given, slice: binding.slice });
        }
    }
    let language = match &target.language {
        FileLanguage::Claimed(number) => BindLanguage::Claimed(inputs.languages[u32::from(*number) as usize].linked),
        FileLanguage::Unclaimed => BindLanguage::Unclaimed,
    };
    bind.bind(inputs.loads[usize::from(load)].programs, BindRequest { language, bindings: &bindings, kind_words }, words)
}

/// A replacement pass records the file and returns its enabled bindings in order (check_session.rs:1280).
struct RecordPass(std::sync::atomic::AtomicUsize);

impl<S: Tables, L: Locate> ryo_execute::domain::screening_pass::interface::ScreeningPass<S, L> for RecordPass {
    fn pass<F: FactSource>(&self, file: &ScanFile<'_>, _: ryo_execute::FileLend<'_, '_, F>, _: &mut ScanScratch<'_, S, L>)
        -> ryo_execute::ScreenedFile {
        self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let rules = file.rules.rules.iter().map(|rule| ryo_execute::ScreenedRule {
            binding: rule.binding, verdict: ryo_screen::Verdict::Run,
        }).collect();
        ryo_execute::ScreenedFile::new(rules)
    }
}

/// The local replacement observes one invocation (check_session.rs:1280).
fn external_pass<S: Tables, L: Locate, F: FactSource>(file: &ScanFile<'_>, lend: ryo_execute::FileLend<'_, '_, F>,
    scratch: &mut ScanScratch<'_, S, L>) {
    let pass = RecordPass(0.into());
    use ryo_execute::domain::screening_pass::interface::ScreeningPass;
    pass.pass(file, lend, scratch);
    assert_eq!(pass.0.load(std::sync::atomic::Ordering::Relaxed), 1);
}

/// Capture the two screen calls made by execute for a surviving binding.
#[derive(Default, Clone)]
struct ScreenCalls(Arc<Mutex<Vec<&'static str>>>);

impl ryo_screen::inbound::use_cases::screen::interface::ScreenUseCase for ScreenCalls {
    fn contents<F: ScreenFile>(&self, _: &Screens, _: &[ryo_plan::BindingNumber], _: &F,
        _: &mut ryo_screen::ScreenScratch, verdicts: &mut [ryo_screen::Verdict]) {
        self.0.lock().unwrap().push("contents");
        verdicts.fill(ryo_screen::Verdict::Run);
    }
    fn checks<F: ScreenFile>(&self, _: &Screens, _: &[ryo_plan::BindingNumber], _: &F,
        _: &mut ryo_screen::ScreenScratch, verdicts: &mut [ryo_screen::Verdict]) {
        self.0.lock().unwrap().push("checks");
        verdicts.fill(ryo_screen::Verdict::Run);
    }
}

/// Bind both collaborators locally so the probe observes execute's screening pass.
struct PassEnvironment;
impl ryo_execute::domain::screening_pass::service::ScreeningPassEnv for PassEnvironment {
    type Screen = ScreenCalls;
    type Instruments = LocalOff;
}

/// Drive the production pass for one surviving binding and inspect its call order (check_session.rs:1280).
fn delegate<S: Tables, L: Locate, F: FactSource>(file: &ScanFile<'_>, lend: ryo_execute::FileLend<'_, '_, F>,
    scratch: &mut ScanScratch<'_, S, L>) {
    use ryo_execute::domain::screening_pass::{interface::ScreeningPass, service::ScreeningPassService};
    let screen = ScreenCalls::default();
    let pass = ScreeningPassService::<PassEnvironment>::new(screen.clone(), LocalOff);
    pass.pass(file, lend, scratch);
    assert_eq!(*screen.0.lock().unwrap(), ["contents", "checks"]);
}

/// Kept rows may participate before later reads. Demand notes before entering the reader (check_session.rs:1075).
fn note_request(inputs: &ryo_execute::ScanInputs<'_>, file: &ScanFile<'_>) -> ryo_language::NoteRequest {
    use ryo_language::NoteRequest;
    if matches!(file.project, ryo_execute::ProjectNotes::Wanted { .. }) { return NoteRequest::Wanted; }
    for enabled in file.rules.rules {
        if let ryo_execute::BindingLayout::Selected(n) = inputs.bindings[usize::from(enabled.binding.0)].layout {
            if file.project_tables[usize::from(n)].reads_in_visit() == NoteRequest::Wanted {
                return NoteRequest::Wanted;
            }
        }
    }
    NoteRequest::Unwanted
}

/// A metadata failure reports the rooted path independently of the file content read (finish/host.rs:57–60).
fn permission(file: &ScanFile<'_>) -> Result<ryo_corpus::ExecutablePermission, String> {
    file.executable.map_err(|reason| {
        let path = std::path::Path::new(file.root.as_ref()).join(file.path.as_ref());
        format!("filesystem.executable: {}: {}", path.display(), reason.as_ref())
    })
}

/// Collect columns through the host's public writer (hosted.rs:91).
#[derive(Default)]
struct HostFill(Vec<Vec<CellWord>>);

impl TableFill for HostFill {
    fn take(&mut self) -> Vec<CellWord> { Vec::new() }
    fn column(&mut self, cells: Vec<CellWord>) { self.0.push(cells); }
}

/// Inspect the actual deposit after exercising both adapters (hosted.rs:91).
fn host_fixture(inputs: &ryo_execute::ScanInputs<'_>, good: &ryo_execute::HostSource, bad: &ryo_execute::HostSource,
    words: &mut Dictionary, expected: CellWord) {
    let mut fill = HostFill::default();
    assert!(referenced_host(inputs, good, words, &mut fill).is_ok());
    assert!(referenced_host(inputs, bad, words, &mut HostFill::default()).is_err());
    assert_eq!(fill.0[0], [expected]);
}

/// Preserve source identity and intern only the demanded suffix (reader_run/packet.rs:241–295).
fn symbol_snapshot<S: Tables>(buffers: &mut FileBuffers<S>, slot: &S::Validated, file: &Dictionary,
    run: &mut Dictionary, previous: &mut ryo_symbols::FrozenDictionary, base: &mut Vec<ryo_table::Half>,
    reserved: ryo_table::ReservedWords) -> S::Table {
    use ryo_table::StoredRead;
    if usize::from(buffers.raw(slot).rows()) > 0 {
        buffers.bind_words(slot, || {
            if previous.same(file.base()) == ryo_symbols::BodyMatch::Separate {
                base.clear();
                for raw in 0..u64::from(file.base().count()) {
                    let id = TextId::from(u32::try_from(raw).expect("base word ID"));
                    base.push(u32::from(run.intern(file.text(id))).into());
                }
                *previous = file.base().clone();
            }
            let mut map = ryo_table::table::service::word_map(ryo_table::WordRenumbering(base), reserved);
            for raw in base.len() as u64..u64::from(file.count()) {
                let id = TextId::from(u32::try_from(raw).expect("word ID"));
                let mapped = run.intern(file.text(id));
                ryo_table::table::service::own(&mut map, raw.into(), u64::from(u32::from(mapped)).into());
            }
            map
        });
    }
    buffers.bound(slot)
}

/// Read named schemas in one batch and refuse every slot on a count mismatch (check_session.rs:1335–1359).
fn named_rows<F: FactSource>(file: &mut ryo_language::NumberedFile<'_, F>, request: ryo_language::NamedRequest<'_, '_>,
    sinks: &mut [&mut dyn TableFill]) -> Result<Vec<Result<ryo_language::FileRows, ryo_language::WalkError>>, &'static str> {
    let expected = request.relations.len();
    let results = file.facts.named(request, sinks);
    if results.len() != expected { return Err("provider returned the wrong number of named tables"); }
    Ok(results)
}

/// Registration reuses eligible projection identities and rejects demands (finish/session/contribution.rs:47).
fn registrations() {
    let mut registry = Registry { outputs: HashMap::new() };
    assert!(registry.identify(1, true, false).is_none());
    let first = registry.identify(1, false, false);
    assert!(first.is_some() && first == registry.identify(1, false, false));
}

/// Share copies each supplied alias from the binding matched by the lowered declaration (shared.rs:17–40).
fn supplied_bases(programs: &Programs, rule: RuleOrdinal, registry: &HashMap<ryo_relations::RelationName, ryo_plan::BaseAlias>)
    -> Box<[ryo_plan::GivenBase]> {
    programs.bases(rule).iter().filter_map(|base| {
        let alias = *registry.get(&base.name)?;
        let ryo_operators::OperatorCall::Base(input) = programs.plan(rule).call(base.node) else {
            panic!("supplied declaration does not address a base");
        };
        Some(ryo_plan::GivenBase { relation: *input, alias })
    }).collect()
}

/// Script one admitted and one refused rule using ordinary bound-value constructors (check_session.rs:953).
struct FixtureBind {
    /// Owns the populated case graph for the one successful bind.
    accepted: Mutex<Vec<ryo_operators::PreparedProgram>>,
    /// Identifies the rule that must keep its refusal.
    refused: RuleOrdinal,
}

impl Bind for FixtureBind {
    fn bind(&self, _: &Programs, request: BindRequest<'_>, _: &mut impl Intern) -> BoundPrograms {
        let [binding] = request.bindings else { panic!("expected one binding") };
        let result = if binding.rule == self.refused {
            Err(ryo_programs::RuleRefusal::NoEngineSchema)
        } else {
            Ok(ryo_programs::BoundRule {
                emit: ryo_programs::BoundEmit { node: 0u32.into(), subject: 0u32.into(), key: Box::new([]) },
                reads: ryo_programs::RuleReads { filled: Box::new([]), declared: Box::new([]),
                    tree: Box::new([]), hosted: Box::new([]) },
                cut: ryo_plan::RuleCut::FileLocal, crossings: Box::new([]),
            })
        };
        let graph = if result.is_ok() {
            self.accepted.lock().unwrap().pop().expect("missing populated case graph")
        } else {
            Default::default()
        };
        BoundPrograms::new(graph, ryo_plan::StepNodes::new(Default::default()), Vec::new(),
            vec![ryo_programs::BindEntry { rule: binding.rule, binding: binding.binding, result }])
    }
}

/// Keep tentative candidates distinct and copy both actual file deltas once (check_session.rs:1280–1310).
fn commit_screen(screen: &ryo_screen::ScreenScratch, counters: &mut ryo_execute::ScanCounters,
    verdict: ryo_screen::Verdict, binding: ryo_plan::BindingNumber, bound: &BoundPrograms, partial: &[PartialRead],
    layout: &ryo_execute::BindingLayout) -> bool {
    counters.literal_positions = screen.literal_positions();
    counters.distinct_pairs = screen.distinct_pairs();
    verdict == ryo_screen::Verdict::ExactCandidate && partial.is_empty() && bound.reads(binding).is_ok()
        && matches!(layout, ryo_execute::BindingLayout::NoneNeeded)
        && matches!(bound.cut(binding), ryo_plan::RuleCut::FileLocal)
}

/// Preserve the operator fault variant in the scan refusal (finish.rs literal rows).
fn refused_width() {
    let fault = OperatorFault::LiteralRowWidth;
    assert!(matches!(FileRefusal::Operator(fault), FileRefusal::Operator(OperatorFault::LiteralRowWidth)));
}

/// The typed consumer retains the provider from the visit while rendering an ordered step (reader_run/packet.rs:477).
struct RenderVisit<'a, E> {
    /// The reached requests borrow their contexts from the plan.
    requests: &'a [ryo_operators::RenderRequest<'a>],
    /// Keeps earlier word assignments when a later request refuses.
    words: &'a mut Dictionary,
    /// Records only reached results, in order, through the step's fallible sink.
    emit: E,
    /// Returns the first provider or sink fault to the file driver.
    result: Result<(), OperatorFault>,
}

impl<E: FnMut(ryo_operators::RenderOutcome) -> Result<(), OperatorFault>> ryo_language::NumberedConsumer
    for RenderVisit<'_, E> {
    fn consume<F: FactSource>(&mut self, file: ryo_language::NumberedFile<'_, F>, _: &mut ryo_language::Symbols) {
        use ryo_operators::RenderRows;
        let supplier = std::cell::RefCell::new((file.facts, file.fact_words));
        let mut renderer = Renderer { supplier: &supplier, run: self.words };
        self.result = renderer.render(self.requests.iter().map(|r| ryo_operators::RenderRequest {
            node: r.node, context: r.context,
        }), &mut self.emit);
    }
}

/// Open the registered concrete walk and drive the consumer through the provider's typed callback (packet.rs:477).
fn typed_visit<W, I, E>(walk: &ryo_language::NumberedWalk<W, I>, request: ryo_language::WalkRequest<'_>,
    needs: ryo_language::RelationNeeds<'_>, named: &[&ryo_language::FileRelation], observer: &dyn ryo_language::FileProject,
    tree: &mut ryo_tree::FileTree, symbols: &mut ryo_language::Symbols, visit: &mut RenderVisit<'_, E>)
    -> Result<Result<(), OperatorFault>, ryo_language::WalkError>
where W: ryo_language::inbound::use_cases::walk::interface::WalkUseCase, I: ryo_measure::Instruments,
    E: FnMut(ryo_operators::RenderOutcome) -> Result<(), OperatorFault> {
    use ryo_language::TypedReader;
    walk.open_typed().visit(request, needs, named, observer, tree, symbols, visit)?;
    Ok(std::mem::replace(&mut visit.result, Ok(())))
}

/// Bind equal local positions from different supplies to distinct relation inputs (shared.rs:17–40).
fn qualify_sources(programs: &Programs, rule: RuleOrdinal, host: &ryo_execute::HostSource,
    layout: &ryo_execute::BindingLayout, part: u32, host_name: ryo_relations::RelationName,
    layout_name: ryo_relations::RelationName) -> Box<[ryo_plan::GivenBase]> {
    #[derive(Hash, Eq, PartialEq)]
    enum Address { Host(usize, u32), Layout(usize, u32) }
    let ryo_execute::BindingLayout::Selected(layout) = layout else { panic!("fixture requires a layout"); };
    assert_eq!(u32::from(host.table), part);
    let addresses = [
        (host_name, Address::Host(usize::from(host.supplier), u32::from(host.table))),
        (layout_name, Address::Layout(usize::from(*layout), part)),
    ];
    let mut aliases = HashMap::new();
    let mut names = HashMap::new();
    for (name, address) in addresses {
        let next = ryo_plan::BaseAlias::from(u32::try_from(aliases.len()).unwrap());
        names.insert(name, *aliases.entry(address).or_insert(next));
    }
    let given = supplied_bases(programs, rule, &names);
    assert_eq!(given.len(), 2);
    assert_ne!(given[0].alias, given[1].alias);
    given
}

/// A replacement owns just the enabled job places and its visit count (worker.rs:85).
struct ScriptedWorker<'s> {
    /// Borrows the job selection for the lifetime of this worker.
    places: &'s [BindingPlace],
    /// Counts only files delivered to this worker.
    visits: usize,
}

impl WorkerState for ScriptedWorker<'_> {
    fn close(self) { assert!(self.visits > 0); }
    fn open_counters(&self) -> ryo_execute::OpenCounters {
        ryo_execute::OpenCounters { requirement_bindings: self.places.len().into(), requirement_programs: 0usize.into() }
    }
}

/// Choose the public output types without constructing a production worker (worker.rs:85).
struct ScriptedScan<S, L, C> {
    /// Keeps type selection independent of the worker's actual storage.
    types: std::marker::PhantomData<fn() -> (S, L)>,
    /// Returns the scripted scan counters.
    counters: C,
}

impl<S: Tables, L: Locate + Clone + Send + Sync, C> ScanWorkers for ScriptedScan<S, L, C> {
    type Store = S;
    type Locate = L;
    type Shared<'p> = usize;
    type Scratch<'s> = ScriptedWorker<'s> where Self: 's;
    fn share<'p>(&self, inputs: ryo_execute::ScanInputs<'p>) -> usize { inputs.bindings.len() }
    fn open<'s, 'p>(&'s self, count: &'s usize, _: WorkerShare, rules: JobRules<'s>) -> Self::Scratch<'s> {
        assert!(rules.0.iter().all(|p| usize::from(p.0) < *count));
        ScriptedWorker { places: rules.0, visits: 0 }
    }
}

impl<S: Tables, L: Locate + Clone + Send + Sync, C: Fn() -> ryo_execute::ScanCounters + Send + Sync> ScanUseCase
    for ScriptedScan<S, L, C> {
    fn scan<'s, X: CrossFileSink<S>>(&'s self, file: ScanFile<'_>, scratch: &mut Self::Scratch<'s>,
        answers: &mut FileAnswers<S>, _: &mut X) -> ScanResult {
        assert!(file.rules.rules.iter().all(|r| scratch.places.contains(&r.binding)));
        scratch.visits += 1;
        answers.clear();
        answers.rules.extend(file.rules.rules.iter().map(|rule| ryo_execute::RuleOutcome {
            binding: rule.binding, answer: ryo_execute::RuleAnswer::Empty { partial: Vec::new() },
        }));
        ScanResult { status: Ok(()), counters: (self.counters)() }
    }
}

/// Drive the caller's independent worker through allocation, scanning and close (worker.rs:85).
fn scripted_job<S: Tables, L: Locate + Clone + Send + Sync>(inputs: ryo_execute::ScanInputs<'_>, share: WorkerShare,
    job: JobRules<'_>, file: ScanFile<'_>, answers: &mut FileAnswers<S>, sink: &mut impl CrossFileSink<S>,
    counters: impl Fn() -> ryo_execute::ScanCounters + Send + Sync) {
    let scan = ScriptedScan::<S, L, _> { types: std::marker::PhantomData, counters };
    let shared = scan.share(inputs);
    let count = job.0.len();
    let mut worker = scan.open(&shared, share, job);
    assert_eq!(usize::from(worker.open_counters().requirement_bindings), count);
    assert!(scan_file(&scan, file, &mut worker, answers, sink).status.is_ok());
    assert_eq!(worker.visits, 1);
    worker.close();
}

/// Supply a public, independently prepared empty screen while retaining the fixture's admission count (pairs.rs:286).
struct EmptyPrepare(std::sync::atomic::AtomicUsize);

impl ryo_screen::inbound::use_cases::prepare_screens::interface::PrepareScreensUseCase for EmptyPrepare {
    fn prepare_screens(&self, _: &Programs, _: &ryo_screen::ScreenRequirements, _: &BoundPrograms, admitted: &[RuleOrdinal],
        _: ryo_screen::ScreenTarget<'_>, _: &mut impl Intern) -> Screens {
        self.0.fetch_add(admitted.len(), std::sync::atomic::Ordering::Relaxed);
        Screens::empty()
    }
}

/// Reuse a binding's supplied views across both public screen calls, filling only survivors (check_session.rs:1278).
fn screen_in_order<F: ScreenFile>(service: &impl ryo_screen::inbound::use_cases::screen::interface::ScreenUseCase,
    screens: &Screens, bindings: &[ryo_plan::BindingNumber], file: &mut F, scratch: &mut ryo_screen::ScreenScratch,
    fill: impl FnOnce(&[ryo_plan::BindingNumber], &mut F)) -> Vec<ryo_screen::Verdict> {
    use ryo_screen::Verdict;
    let mut verdicts = vec![Verdict::Run; bindings.len()];
    service.contents(screens, bindings, file, scratch, &mut verdicts);
    let reached: Vec<_> = bindings.iter().copied().zip(&verdicts)
        .filter_map(|(binding, verdict)| (*verdict != Verdict::Skip).then_some(binding)).collect();
    if !reached.is_empty() {
        fill(&reached, file);
        let mut checked = vec![Verdict::Run; reached.len()];
        service.checks(screens, &reached, file, scratch, &mut checked);
        for (verdict, after) in verdicts.iter_mut().filter(|v| **v != Verdict::Skip).zip(checked) {
            *verdict = after;
        }
    }
    verdicts
}

use ryo_measure::instruments::types::{PointName, OutcomeName, RowsIn, RowsOut};

/// Retain ordered point observations across the five fixture bindings (session.rs:434).
#[derive(Clone, Default)]
struct PointRecorder(Arc<Mutex<Vec<PointEvent>>>);

/// Distinguish the measurements observed at each stage of the scan.
#[derive(PartialEq, Eq)]
enum PointEvent {
    /// Opens a measured interval.
    Enter(PointName),
    /// Closes the interval with its measured row counts.
    Leave(PointName, RowsIn, RowsOut),
    /// Records the decision committed by the scan.
    Answer(PointName, OutcomeName),
}

impl ryo_measure::instruments::interface::Instruments for PointRecorder {
    type Start = PointName;
    fn enter(&self, point: PointName) -> Self::Start {
        self.0.lock().unwrap().push(PointEvent::Enter(point));
        point
    }
    fn leave(&self, point: PointName, input: RowsIn, output: RowsOut) {
        self.0.lock().unwrap().push(PointEvent::Leave(point, input, output));
    }
    fn outcome(&self, point: PointName, name: OutcomeName) {
        self.0.lock().unwrap().push(PointEvent::Answer(point, name));
    }
}

/// The five-binding fixture emits distinct committed answers and keeps counts even for a refused rule (session.rs:434).
fn recording_outcomes<'s, U: ScanUseCase, X: CrossFileSink<U::Store>>(scan: &'s U, file: ScanFile<'_>,
    scratch: &mut U::Scratch<'s>, answers: &mut FileAnswers<U::Store>, sink: &mut X,
    recording: &PointRecorder, declared: &[PointName]) {
    let result = scan_file(scan, file, scratch, answers, sink);
    assert!(result.status.is_ok());
    assert_eq!(u64::from(result.counters.skipped), 1);
    assert_eq!(u64::from(result.counters.certified), 1);
    let events = recording.0.lock().unwrap();
    let mut entered = Vec::new();
    for event in events.iter() {
        match event {
            PointEvent::Enter(point) => entered.push(*point),
            PointEvent::Leave(point, _, _) => assert_eq!(entered.pop(), Some(*point)),
            PointEvent::Answer(_, _) => (),
        }
    }
    assert!(entered.is_empty());
    assert!(!declared.is_empty());
    for point in declared { assert!(events.contains(&PointEvent::Enter(*point))); }
    for (point, name) in [("execute.scan.checks", "skipped"), ("execute.scan.checks", "certified"),
        ("execute.rule.evaluate", "productive"), ("execute.rule.evaluate", "empty"), ("execute.rule.evaluate", "refused")] {
        let expected = PointEvent::Answer(point.into(), name.into());
        assert_eq!(events.iter().filter(|event| **event == expected).count(), 1);
    }
}

/// Lend metadata from the corpus even when the separate content read failed (finish/host.rs:57–60).
fn unreadable_permission(corpus: &impl ryo_corpus::outbound::corpus::interface::CorpusPort,
    rooted_path: &ryo_language::FilePath, input: ScanFile<'_>, content_error: &ryo_corpus::CorpusError)
    -> Result<ryo_corpus::ExecutablePermission, String> {
    let observed = corpus.executable(rooted_path);
    let file = ScanFile { read: Err(content_error), executable: observed.as_ref().copied(), ..input };
    permission(&file)
}

use ryo_execute::inbound::use_cases::scan::use_case::{ScanEnv, ScanUseCaseImpl};
use ryo_execute::{WholeFileOpeners, WholeFileWorker, WorkerFile};

/// Retain one typed reader and the injected execution service across this job's files (check_session.rs:989).
struct RegisteredWorker<'s, E, R> {
    /// Supplies the run, pass, locator and instruments used by this visit.
    service: &'s ScanUseCaseImpl<E>,
    /// Keeps the provider's concrete reader state between files.
    reader: R,
}

impl<E: ScanEnv, R: ryo_language::TypedReader> WholeFileWorker<<E::Stores as StoreFactory>::Store, E::Locate>
    for RegisteredWorker<'_, E, R> {
    fn scan(&mut self, file: WorkerFile<'_, '_, <E::Stores as StoreFactory>::Store, E::Locate>) -> ScanResult {
        file.visit_with(self.service, &mut self.reader)
    }
}

/// One registered provider opens its reader before whole-file dispatch erases the worker type.
trait Entry<E: ScanEnv>: Send + Sync {
    fn open<'s>(&'s self, service: &'s ScanUseCaseImpl<E>)
        -> Box<dyn WholeFileWorker<<E::Stores as StoreFactory>::Store, E::Locate> + 's>;
}

impl<E: ScanEnv, W: ryo_language::inbound::use_cases::walk::interface::WalkUseCase, I: ryo_measure::Instruments>
    Entry<E> for ryo_language::NumberedWalk<W, I> {
    fn open<'s>(&'s self, service: &'s ScanUseCaseImpl<E>)
        -> Box<dyn WholeFileWorker<<E::Stores as StoreFactory>::Store, E::Locate> + 's> {
        Box::new(RegisteredWorker { service, reader: self.open_typed() })
    }
}

/// The SDK can retain its metadata and the same walk's opener at equal registration ordinals.
struct Entries<E: ScanEnv>(Vec<Arc<dyn Entry<E>>>);

impl<E: ScanEnv> WholeFileOpeners<E> for Entries<E> {
    fn open<'s>(&'s self, language: LanguageNumber, service: &'s ScanUseCaseImpl<E>)
        -> Box<dyn WholeFileWorker<<E::Stores as StoreFactory>::Store, E::Locate> + 's> {
        self.0[u32::from(language) as usize].open(service)
    }
}

/// Open the selected ordinal once and run two distinct deliveries through its retained worker.
fn reuse_registered_worker<E: ScanEnv>(entries: &Entries<E>, number: LanguageNumber, service: &ScanUseCaseImpl<E>,
    first: WorkerFile<'_, '_, <E::Stores as StoreFactory>::Store, E::Locate>,
    next: WorkerFile<'_, '_, <E::Stores as StoreFactory>::Store, E::Locate>) {
    let mut worker = entries.open(number, service);
    assert!(worker.scan(first).status.is_ok());
    assert!(worker.scan(next).status.is_ok());
}

/// Record which of two actual registered providers the normal scan opens (check_session.rs:989).
struct CountOpens<E: ScanEnv> {
    /// The walk retained at this registration ordinal.
    entry: Arc<dyn Entry<E>>,
    /// Counts worker creation independently of per-file visits.
    opens: Arc<std::sync::atomic::AtomicUsize>,
}

impl<E: ScanEnv> Entry<E> for CountOpens<E> {
    fn open<'s>(&'s self, service: &'s ScanUseCaseImpl<E>)
        -> Box<dyn WholeFileWorker<<E::Stores as StoreFactory>::Store, E::Locate> + 's> {
        self.opens.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.entry.open(service)
    }
}

/// Inject both registrations through new, activate only ordinal one, and scan two files with one reader.
fn openers_from_constructor<E: ScanEnv<Openers = Entries<E>> + 'static>(
    providers: [Arc<dyn Entry<E>>; 2], pass: E::ScreeningPass, run: E::Run, stores: E::Stores, bind: E::Bind,
    prepare: E::PrepareScreens, locate: E::Locate, catalog: E::Catalog, terms: E::Terms, kit: E::Instruments,
    inputs: ryo_execute::ScanInputs<'_>, share: WorkerShare, job: JobRules<'_>, files: [ScanFile<'_>; 2],
    answers: &mut FileAnswers<<E::Stores as StoreFactory>::Store>, sink: &mut impl CrossFileSink<<E::Stores as StoreFactory>::Store>,
) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let counts = [Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0))];
    let entries = providers.into_iter().zip(&counts).map(|(entry, opens)| {
        Arc::new(CountOpens { entry, opens: Arc::clone(opens) }) as Arc<dyn Entry<E>>
    }).collect();
    let scan = ScanUseCaseImpl::<E>::new(pass, run, stores, bind, prepare, locate, catalog, terms, Entries(entries), kit);
    let shared = scan.share(inputs);
    let mut scratch = scan.open(&shared, share, job);
    for file in files {
        assert!(matches!(file.language, FileLanguage::Claimed(n) if u32::from(n) == 1));
        assert!(scan_file(&scan, file, &mut scratch, answers, sink).status.is_ok());
    }
    scratch.close();
    assert_eq!([counts[0].load(Ordering::Relaxed), counts[1].load(Ordering::Relaxed)], [0, 1]);
}
