// Compile probes of application/project: its listed interface used the way the moved cross-file code uses it.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ryo_cross_file::domain::budget::interface::RuleBudget;
use ryo_cross_file::inbound::use_cases::cross_file::interface::CrossFileUseCase;
use ryo_cross_file::inbound::use_cases::cross_file::use_case::{CrossFileEnv, CrossFileUseCaseImpl};
use ryo_cross_file::inbound::use_cases::project_population::interface::ProjectPopulationUseCase;
use ryo_cross_file::{
    BudgetCheck, CrossFileAnswer, CrossFileAnswers, CrossFilePartial, PartialPlace, ProjectInputs, ProjectPopulation,
    ProjectRoot, RequestFile, RequestNumber,
};
use ryo_execute::{AnswerWord, CarriedBlock, CarriedInput, CutFrontier, PartialRead, RequestPlace, RuleAnswer};
use ryo_language::{FileNote, FilePath, LanguagePort, ManifestFile, ManifestText, Refused};
use ryo_operators::{FileBuffers, PlanInputs, PlanNodeId, Resources, Run, RuleOrdinal};
use ryo_symbols::{Dictionary, Lookup, TextBytes, TextId};
use ryo_table::{CarryNumbers, CellWord, StoreFactory, TableError, TableRead, Tables, WorkerShare};
use ryo_tree::{Locate, Place, PlaceBytes};

/// Ledger L14 (proof): the injected locate is cloned per file id (mirrors
/// `let mut coordinates = HashMap::new();` @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:779).
fn clone_locate<L: Locate + Clone + Send + Sync>(l: &L) -> L {
    l.clone()
}

/// The part of `CrossFileUseCaseImpl` that locates rows: the environment's locate, held behind `&self`.
struct MovedLocating<E: CrossFileEnv> {
    /// The locate the edge injected, never used in place: `cross_file` takes `&self`.
    locate: E::Locate,
}

impl<E: CrossFileEnv> MovedLocating<E> {
    /// Review finding 6 and ledger L14: `cross_file(&self, ..)` locates each row from its file's bytes with one clone
    /// of the locate per file id across the batch, `next_file` per file (mirrors
    /// `let located = self.schedule.locate_closed(root, reader_states, &mut report, &mut coordinates);`
    /// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:849).
    fn locate_rows(&self, files: &[RequestFile<'_>], rows: &[(ryo_relations::FileId, ryo_table::Offset)]) -> Vec<Place> {
        let mut coordinates: HashMap<ryo_relations::FileId, E::Locate> = HashMap::new();
        let mut placed = Vec::with_capacity(rows.len());
        for &(at, offset) in rows {
            let bytes = files.iter().find_map(|file| match file {
                RequestFile::Read { file, version, .. } if *file == at => Some(version.bytes.bytes().0),
                RequestFile::Read { .. } | RequestFile::Unread { .. } | RequestFile::Absent { .. } => None,
            });
            match bytes {
                Some(bytes) => {
                    let locate = coordinates.entry(at).or_insert_with(|| {
                        let mut fresh = clone_locate(&self.locate);
                        fresh.next_file();
                        fresh
                    });
                    placed.push(locate.place_of(PlaceBytes(bytes), offset));
                }
                None => placed.push(Place::Missing),
            }
        }
        placed
    }
}

/// Review finding 6: the use case holding its environment is `Send + Sync`, as `CrossFileUseCase: Send + Sync` needs
/// (mirrors `pub fn finish_projects<L: session::source::Source>(`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:664, run once per call by the coordinator).
fn send_sync<T: Send + Sync>() {}

/// Review finding 6: the locating part of the use case crosses threads for every environment.
fn locating_crosses_threads<E: CrossFileEnv>() {
    send_sync::<MovedLocating<E>>();
}

/// The edge's composition, generic over the environment: the use case is built from its collaborators and is a
/// `CrossFileUseCase` (mirrors `let mut exec = finish::Exec::new(plan);`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:783, the run injected as `E::Run`).
fn compose<E: CrossFileEnv>(
    language: Arc<dyn LanguagePort>,
    stores: E::Stores,
    run: E::Run,
    locate: E::Locate,
    spread: E::Spread,
    budget: E::Budget,
    kit: E::Instruments,
) -> impl CrossFileUseCase {
    CrossFileUseCaseImpl::<E>::new(language, stores, run, locate, spread, budget, kit)
}

/// Ledger L39 (proof): the worker count the edge also hands the scheduler.
fn worker_count(c: ryo_scheduler::WorkerCount) -> ryo_scheduler::WorkerCount {
    c
}

/// Review finding 5 and ledger L39: `SpreadService` is built with the worker count, and a large cohort's rule groups
/// are `count` shards, `skip(shard).step_by(count)` (mirrors
/// `for (plan, jobs) in programs.iter().skip(shard).step_by(count) {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:272).
fn shards<G>(
    scheduler: Arc<dyn ryo_scheduler::SchedulerPort>,
    workers: ryo_scheduler::WorkerCount,
    groups: &[G],
) -> (ryo_cross_file::domain::spread::service::SpreadService<ryo_measure::InstrumentsOff>, Vec<Vec<&G>>) {
    let spread = ryo_cross_file::domain::spread::service::SpreadService::new(
        scheduler,
        worker_count(workers),
        ryo_measure::InstrumentsOff::new(),
    );
    let count = usize::try_from(workers.0).unwrap_or(1).min(groups.len()).max(1);
    let split = (0..count).map(|shard| groups.iter().skip(shard).step_by(count).collect()).collect();
    (spread, split)
}

/// Ledger L45 (owner D4): the lint session keeps each per-file population between calls, as build 139's `Live`
/// session keeps its populations.
struct LintSession<K: TableRead + Send + Sync + 'static> {
    /// Each project's per-file population, keyed by its root and repository.
    populations: HashMap<(ryo_language::RootPath, ryo_language::Repository), ProjectPopulation<K>>,
}

/// Ledger L45: `project_population` answers an owned population that outlives the call's borrows and is kept
/// (mirrors `let layout = *self.layout_ids.entry(key).or_insert_with(|| {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:294).
fn read_and_keep<S: Tables, U: ProjectPopulationUseCase<S> + ?Sized>(
    population: &U,
    programs: &ryo_programs::Programs,
    inputs: ProjectInputs<'_>,
    session: &mut LintSession<S::Packed>,
) {
    let key = (inputs.root.clone(), inputs.repository);
    let read = population.project_population(programs, inputs);
    session.populations.insert(key, read);
}

/// Ledger L45: the population has no lifetime, so it erases into a `'static` value.
fn population_is_owned<K: TableRead + Send + Sync + 'static>(p: ProjectPopulation<K>) -> Box<dyn std::any::Any + Send + Sync> {
    Box::new(p)
}

/// One file's part as the moved `FileFrontier` holds it: the rule, the request place, its inputs and partials.
struct HeldPart {
    /// The file the part is about.
    file: ryo_relations::FileId,
    /// The cut rule it is for.
    rule: RuleOrdinal,
    /// The request place it is for.
    place: RequestPlace,
    /// The carried inputs, one per crossing.
    inputs: Vec<CarriedInput>,
    /// What the file read in part.
    partial: Vec<PartialRead>,
}

/// One worker's held hand-over as the moved `World` holds it: packed blocks, parts, notes, manifests and the texts
/// past the seeded prefix.
struct MovedHandover<S: Tables> {
    /// The packed blocks, by file and block number.
    blocks: Vec<(ryo_relations::FileId, CarriedBlock, S::Packed)>,
    /// The cut rules' parts.
    parts: Vec<HeldPart>,
    /// The files' notes, by writing language.
    notes: Vec<(ryo_relations::FileId, ryo_language::LanguageNumber, ryo_language::Bytes)>,
    /// The files' manifests.
    manifests: Vec<(ryo_relations::FileId, ManifestText)>,
    /// How many words the seeded dictionary held, the prefix `receive` copies past.
    prefix: ryo_symbols::TextCount,
    /// The worker's texts past the prefix, in the worker's numbering.
    texts: Vec<Box<[u8]>>,
}

/// The intake for one file over the worker's held hand-over.
struct MovedFileHandover<'h, S: Tables> {
    /// The worker's hand-over the file's parts go into.
    held: &'h mut MovedHandover<S>,
}

/// A file's partial kept beyond the sink call (execute's `PartialRead` derives `Clone`, requests/project.md R-PROJ-5;
/// mirrors `#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]`
/// @2a207464c:crates/ryo/crates/execution_domain/src/domain/coverage/types.rs:24).
fn keep_partial(p: &PartialRead) -> PartialRead {
    p.clone()
}

/// Review finding 4 and ledger L38: the hand-over keeps the worker's numbering, so `word` and `file` answer the
/// worker's own number (mirrors `fn word(&mut self, run: &finish::Run, word: u64) -> Result<u64, Refusal> {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:377, its renumbering moved to the join).
impl<S: Tables> CarryNumbers for MovedFileHandover<'_, S> {
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
        Ok(file)
    }
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
        Ok(word)
    }
}

/// Review finding 4: execute's sink is written over the held hand-over in safe Rust (mirrors
/// `pub fn carry(&mut self, run: &finish::Run, source: &finish::Table, file: u32, columns: &[bool]) -> Result<Rc<Block>, Refusal> {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:304).
impl<S: Tables> ryo_execute::CrossFileSink<S> for MovedFileHandover<'_, S> {
    fn rows(&mut self, file: ryo_relations::FileId, block: CarriedBlock, packed: S::Packed) {
        self.held.blocks.push((file, block, packed));
    }
    fn frontier(&mut self, file: ryo_relations::FileId, rule: RuleOrdinal, place: RequestPlace, cut: CutFrontier<'_>) {
        let (inputs, partial): (Vec<CarriedInput>, Vec<PartialRead>) = match cut {
            CutFrontier::Rows { inputs, partial } => (inputs.to_vec(), partial.iter().map(keep_partial).collect()),
            CutFrontier::Empty { partial } => (Vec::new(), partial.iter().map(keep_partial).collect()),
            CutFrontier::SyntaxRejected | CutFrontier::Refused(_) => (Vec::new(), Vec::new()),
        };
        self.held.parts.push(HeldPart { file, rule, place, inputs, partial });
    }
    fn notes(&mut self, file: ryo_relations::FileId, language: ryo_language::LanguageNumber, notes: ryo_language::Bytes) {
        self.held.notes.push((file, language, notes));
    }
    fn manifest(&mut self, file: ryo_relations::FileId, text: ManifestText) {
        self.held.manifests.push((file, text));
    }
}

/// Review finding 4 and ledger L38: `receive` copies the texts past the seeded prefix from the worker's dictionary,
/// which `ScanScratch::symbols()` lends after `scan` (mirrors `pub fn transfer(&mut self, prefix: usize) -> Transfer {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:437).
fn receive_texts<S: Tables>(held: &mut MovedHandover<S>, scratch: &ryo_execute::ScanScratch<'_, S>) {
    let symbols = scratch.symbols();
    let known = u32::try_from(held.texts.len()).unwrap_or(u32::MAX).saturating_add(held.prefix.0);
    for id in known..symbols.count().0 {
        held.texts.push(Box::from(symbols.text(TextId(id)).0));
    }
}

/// Review findings 1 and 3, ledger L37, PM ruling R3 and execute's R-EX-2: the closed read builds the language's
/// request from the request's `ProjectInputs` and the hand-overs' notes and manifests; a refused root and a language
/// error answer `FileRefusal::Project` with build 139's text (mirrors
/// `let mut read = project::collect(` @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:730).
fn closed_read(
    language: &dyn LanguagePort,
    inputs: &ProjectInputs<'_>,
    held_notes: &[FileNote],
    held_manifests: &[ManifestFile],
    wanted: &[ryo_relations::Relation],
    writer: &mut dyn ryo_relations::RowWriter,
) -> Result<ryo_language::ProjectAnswer, ryo_execute::FileRefusal> {
    if let ProjectRoot::Refused(text) = &inputs.root_check {
        return Err(ryo_execute::FileRefusal::Project(ryo_execute::ProjectRefusal(text.0.clone())));
    }
    let given = ryo_language::GivenProjectInventory::default();
    let observed = ryo_language::ObservedEntries(Arc::from(Vec::new()));
    let request = ryo_language::ProjectToRead {
        root: inputs.root,
        repository: inputs.repository,
        search_scope: inputs.observe.search_scope(),
        given_inventory: &given,
        observed_entries: &observed,
        manifests: held_manifests,
        files: inputs.inventory,
        notes: held_notes,
        wanted,
    };
    let mut symbols = ryo_language::Symbols::default();
    language
        .project(&request, &mut symbols, writer)
        .map_err(|fault| ryo_execute::FileRefusal::Project(ryo_execute::ProjectRefusal(fault.to_string().into())))
}

/// Review finding 3 and ledger L37: an unread input is refused with the reason lint's corpus answered; this crate
/// reads no disk (mirrors `reason: ryo_language::domain::reasons::types::ToolMessage(`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:739).
fn unread_of(files: &[RequestFile<'_>]) -> Box<[Refused]> {
    files
        .iter()
        .filter_map(|file| match file {
            RequestFile::Unread { refused, .. } => {
                Some(Refused { path: refused.path.clone(), reason: refused.reason.clone() })
            }
            RequestFile::Read { .. } | RequestFile::Absent { .. } => None,
        })
        .collect()
}

/// Review finding 7 and ledger L40: a withheld input answers empty with its partials and every inventory file
/// skipped (mirrors `let mut withheld = session::Reported::skipped(inventory);`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:98).
fn withheld<S: Tables>(
    request: RequestNumber,
    rule: RuleOrdinal,
    inputs: &ProjectInputs<'_>,
    partial: Vec<PartialRead>,
) -> CrossFileAnswer<S> {
    let at: Vec<CrossFilePartial> = partial
        .iter()
        .map(|read| CrossFilePartial { at: PartialPlace::Repository, read: keep_partial(read) })
        .collect();
    CrossFileAnswer {
        request,
        rule,
        answer: RuleAnswer::Empty { partial },
        skipped: inputs.inventory.iter().map(|path| FilePath(path.0.clone())).collect(),
        partial: at.into_boxed_slice(),
    }
}

/// Review finding 8 and ledger L41: lint decodes a cross-file answer through the answer's own `AnswerWords`
/// (mirrors `pub struct Words {` @2a207464c:crates/ryo/crates/executor/src/finish/answer.rs:16).
fn decode<S: Tables>(answers: &CrossFileAnswers<S>, cell: CellWord) -> Vec<AnswerWord> {
    answers
        .rules
        .iter()
        .filter_map(|answer| match &answer.answer {
            RuleAnswer::Rows { words, .. } => Some(words.read().text(cell)),
            RuleAnswer::Empty { .. } | RuleAnswer::Refused(_) | RuleAnswer::SyntaxRejected => None,
        })
        .collect()
}

/// Ledger L41 and requests/project.md R-PROJ-2: a cross-file answer is published with words of its own through
/// execute's one publish, on `AnswerTable`: the admitted file subjects are `AdmittedFiles::Listed`, and each row's place
/// comes from this crate's `Locate` clone through the closure (mirrors `let rows = execute_ids(`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:833, published as `publish_table`,
/// finish/session.rs:523, located by `locate_closed`, check_session.rs:284).
struct CrossFilePublish<'a, L: Locate> {
    /// The rule's emit columns: subject and key.
    subject: ryo_table::ColumnNumber,
    /// The key columns of the rule's emit.
    key: &'a [ryo_table::ColumnNumber],
    /// The request's admitted file subjects.
    admitted: &'a [ryo_relations::FileId],
    /// The file's bytes the rows are located in, with this crate's clone of the injected locate.
    bytes: &'a [u8],
    /// The locate clone of that file id.
    locate: &'a mut L,
}

/// The publish of one cross-file answer: `AnswerTable::publish` with `AnswerWords::new()`.
fn publish_answer<S: Tables, W: Lookup, L: Locate>(
    buffers: &mut FileBuffers<S>,
    answer: ryo_execute::AnswerTable<'_, S>,
    run_words: &W,
    paths: &[ryo_language::SourcePath<'_>],
    publish: CrossFilePublish<'_, L>,
    offset_of: impl Fn(ryo_table::RowNumber) -> ryo_table::Offset,
    partial: Vec<PartialRead>,
) -> Result<RuleAnswer<S>, ryo_execute::FileRefusal> {
    let words = ryo_execute::AnswerWords::new();
    let emit = ryo_execute::AnswerEmit {
        subject: publish.subject,
        key: publish.key,
        rows: ryo_execute::RowKeeping::OnePerKey,
        admitted: ryo_execute::AdmittedFiles::Listed(publish.admitted),
        origin: ryo_execute::NodeOrigin::InCell,
    };
    let locate = publish.locate;
    let bytes = publish.bytes;
    let place = |row: ryo_table::RowNumber| match locate.place_of(PlaceBytes(bytes), offset_of(row)) {
        Place::At { line, column } => Ok(ryo_execute::AnswerPlace { line, column }),
        // A row the locate cannot place is kept at line 0, column 0, as build 139 keeps `place: (0, 0)` when
        // `coordinates.at` answers none (finish/answer.rs:223-227, the place made (0, 0) at :338).
        Place::Missing => Ok(ryo_execute::AnswerPlace { line: ryo_tree::Line(0), column: ryo_tree::LineColumn(0) }),
    };
    let rows = answer.publish(&words, buffers, emit, run_words, paths, place)?;
    Ok(RuleAnswer::Rows { rows, words, partial })
}

/// The cross-file job's inputs as build 139's closed run answers them: joined frontier tables, the closed
/// population's tables, the request's host tables, an empty tree and the admitted file subjects.
struct MovedPhaseInputs<S: Tables> {
    /// Each frontier place's joined table, made by `FileBuffers::population` over the re-numbered blocks.
    frontiers: HashMap<(RuleOrdinal, ryo_operators::prepare::types::InputNumber), S::Table>,
    /// The closed population's packed blocks and shape per relation input.
    population: HashMap<ryo_operators::prepare::types::RelationInput, (ryo_table::Shape, Vec<S::Packed>)>,
    /// Each relation filled in this job.
    facts: HashMap<ryo_operators::prepare::types::RelationInput, S::Table>,
    /// The request's host tables, filled into the job's store.
    hosted: Vec<S::Table>,
    /// No file is open after the last file.
    tree: ryo_tree::FileTree,
    /// The admitted file subjects of the request.
    admitted: Vec<CellWord>,
}

/// Review finding 2, ledgers L23 and L25: the private `PhaseInputs` of a cross-file job is written over the
/// listed `PlanInputs` (mirrors `frame.after_last_file = true;` @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:235).
impl<S: Tables> PlanInputs<S> for MovedPhaseInputs<S> {
    type Tree = ryo_tree::FileTree;
    fn facts(&self, relation: ryo_operators::prepare::types::RelationInput) -> ryo_operators::FactRows<S::Table> {
        match self.facts.get(&relation) {
            Some(table) => ryo_operators::FactRows::Lent(table.clone()),
            None => ryo_operators::FactRows::Refused,
        }
    }
    fn fill(
        &mut self,
        relation: ryo_operators::prepare::types::RelationInput,
        _demand: &ryo_operators::prepare::types::Demand,
        buffers: &mut FileBuffers<S>,
    ) {
        if let Some((shape, blocks)) = self.population.get(&relation) {
            let prepared = buffers.prepare(shape);
            let pieces: Vec<&S::Packed> = blocks.iter().collect();
            if let Ok(table) = buffers.population(&prepared, &pieces) {
                self.facts.insert(relation, table);
            }
        }
    }
    fn frontier(&self, place: ryo_operators::prepare::types::FrontierPlace) -> ryo_operators::HeldRows<S::Table> {
        match self.frontiers.get(&(place.rule, place.input)) {
            Some(table) => ryo_operators::HeldRows::Held(table.clone()),
            None => ryo_operators::HeldRows::Withheld(ryo_operators::WithheldInput(0)),
        }
    }
    fn hosted(&self, number: ryo_operators::prepare::types::HostedNumber) -> ryo_operators::HeldRows<S::Table> {
        match self.hosted.get(usize::try_from(number.0).unwrap_or(usize::MAX)) {
            Some(table) => ryo_operators::HeldRows::Held(table.clone()),
            None => ryo_operators::HeldRows::Withheld(ryo_operators::WithheldInput(number.0)),
        }
    }
    fn observation(&self, _place: ryo_operators::prepare::types::BoundObservationPlace) -> ryo_operators::HeldRows<S::Table> {
        ryo_operators::HeldRows::Withheld(ryo_operators::WithheldInput(0))
    }
    fn tree(&self) -> &Self::Tree {
        &self.tree
    }
    fn phase(&self) -> ryo_operators::RunPhase<'_> {
        ryo_operators::RunPhase::AfterLastFile(ryo_operators::AdmittedSubjects(&self.admitted))
    }
    fn kind_words(&self) -> &[CellWord] {
        &[]
    }
    fn field_words(&self) -> &[CellWord] {
        &[]
    }
}

/// The cross-file job's resources: the run's file paths and the job's dictionary; no file is open.
struct MovedPhaseResources {
    /// The run's file paths, indexed by the file cell.
    paths: Vec<FilePath>,
    /// The job's dictionary, seeded from the joined one.
    symbols: Dictionary,
}

/// Review finding 3: a path cell answers the request's path text, and the job interns into its own seeded dictionary
/// (mirrors `pub fn path(&self, file: u64) -> &str` of the closed run's paths,
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:263).
impl Resources for MovedPhaseResources {
    fn path(&self, file: CellWord) -> TextBytes<'_> {
        match self.paths.get(usize::try_from(file.0).unwrap_or(usize::MAX)) {
            Some(path) => TextBytes(path.0.as_bytes()),
            None => TextBytes(&[]),
        }
    }
    fn render(
        &mut self,
        requests: ryo_operators::run::types::RenderRequests<'_>,
    ) -> Result<ryo_operators::run::types::RenderOutcomes, ryo_operators::OperatorFault> {
        // No file is open after the last file: each request answers unsupported.
        let unsupported = |_: &ryo_operators::run::types::RenderRequest| {
            ryo_operators::run::types::RenderOutcome::Unsupported(ryo_operators::run::types::RenderReason(0))
        };
        Ok(ryo_operators::run::types::RenderOutcomes(requests.0.iter().map(unsupported).collect()))
    }
    fn source(&self) -> ryo_operators::OpenFileBytes<'_> {
        ryo_operators::OpenFileBytes(&[])
    }
    fn symbols(&mut self) -> &mut Dictionary {
        &mut self.symbols
    }
}

/// Review finding 2 and ledgers L24, L25: each rule runs its own load-time plan from a `FileBuffers` opened per job,
/// its emit step `n` being node `n` of that plan, and the request's memo is released after it (mirrors
/// `let plan = &self.schedule.programs[rule].as_ref().unwrap().plan;`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:782).
fn run_rule<S: Tables, R: Run<S>, F: StoreFactory<Store = S>>(
    run: &R,
    stores: &F,
    share: WorkerShare,
    programs: &ryo_programs::Programs,
    rule: RuleOrdinal,
    inputs: &mut MovedPhaseInputs<S>,
    resources: &mut MovedPhaseResources,
) -> Result<(), ryo_operators::OperatorFault> {
    let mut buffers = FileBuffers::open(stores, share);
    let node = PlanNodeId(u32::try_from(programs.emit(rule).step.0).unwrap_or(u32::MAX));
    let answered = run.run(programs.plan(rule), node, &mut buffers, inputs, resources);
    buffers.request_ended();
    answered
}

/// Ledger L24 (proof).
fn own_plan(p: &ryo_programs::Programs, o: RuleOrdinal) -> usize {
    p.plan(o).demands().len() + p.hosted(o).len()
}

/// Ledger L25 (proof).
fn ended<S: Tables>(b: &mut FileBuffers<S>) {
    b.request_ended()
}

/// Ledger L23 (proof).
fn words<S: Tables, P: PlanInputs<S>>(p: &P) -> usize {
    p.kind_words().len() + p.field_words().len()
}

/// Ledger L7 (proof).
fn population<S: Tables>(s: &mut S, sh: &S::Prepared, k: &[&S::Packed]) -> Result<S::Table, TableError> {
    s.population(sh, k)
}

/// Execute's R-EX-2: `file_tables` answers a file outside the inventory with build 139's text as a project refusal,
/// for every rule of the file (mirrors `.ok_or_else(|| format!("{path} is not in the project inventory"))?;`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:219).
fn not_in_inventory(inventory: &[FilePath], path: &FilePath) -> Result<usize, ryo_execute::FileRefusal> {
    inventory.iter().position(|listed| listed == path).ok_or_else(|| {
        ryo_execute::FileRefusal::Project(ryo_execute::ProjectRefusal(
            format!("{} is not in the project inventory", path.0).into(),
        ))
    })
}

/// Execute's R-EX-2 and PM ruling R3: a project refusal is every reading rule's answer (mirrors
/// `let population = project.map(|p| populations[&p].1.as_ref()).transpose();`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:797).
fn refused_rule<S: Tables>(refusal: &ryo_execute::FileRefusal) -> Option<RuleAnswer<S>> {
    match refusal {
        ryo_execute::FileRefusal::Project(text) => {
            Some(RuleAnswer::Refused(ryo_execute::FileRefusal::Project(text.clone())))
        }
        _ => None,
    }
}

/// Ledger L50 (proof): lint makes `RequestFile::Absent` only for a missing path, never for a non-file.
fn not_a_file(s: ryo_corpus::PathStat) -> bool {
    matches!(s, ryo_corpus::PathStat::NotAFile)
}

/// Lint's resident-memory budget as an implementer of this crate's `RuleBudget` writes it: a shared reading behind a
/// lock (mirrors `within(memory.resident_bytes()?, run.budget, ..)` @f4ae3bd802:crates/ryo/crates/core/src/application/cross_file/ordinary/service.rs:34).
struct ResidentBudget {
    /// The latest resident reading, shared with the edge that samples it.
    resident: Arc<Mutex<u64>>,
    /// The bytes a rule may start under.
    limit: u64,
}

impl RuleBudget for ResidentBudget {
    fn check(&self, _rule: RuleOrdinal) -> BudgetCheck {
        let resident = *self.resident.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if resident <= self.limit { BudgetCheck::Fits } else { BudgetCheck::Exceeds }
    }
}

/// Whether two remembered inputs hold the same rows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RowsMatch {
    /// Every piece has the same rows and cells.
    Same,
    /// A count, a piece or a cell differs, or no column reaches every piece.
    Differ,
}

/// Store request 1 and decision 23: the repeat check compares two joined inputs as build 139's `same_rows` does,
/// through the store's listed reads only: row counts, then each piece in order by rows and cells (mirrors
/// `pub fn same_rows(&self, other: &Self) -> bool {` @2a207464c:crates/ryo/crates/executor/src/finish/population.rs:430).
fn same_rows<S: Tables>(store: &S, a: &S::Table, b: &S::Table, width: ryo_table::Count) -> RowsMatch {
    let columns = || (0..u32::try_from(width.0).unwrap_or(u32::MAX)).map(ryo_table::ColumnNumber);
    let every = columns().find(|&column| {
        store.reach(a, column) == ryo_table::KeyReach::EveryPiece
            && store.reach(b, column) == ryo_table::KeyReach::EveryPiece
    });
    let Some(column) = every else { return RowsMatch::Differ };
    let mut left = store.pieces(a, column, CellWord(0));
    let mut right = store.pieces(b, column, CellWord(0));
    loop {
        match (left.next(), right.next()) {
            (None, None) => return RowsMatch::Same,
            (Some(x), Some(y)) => {
                if x.rows() != y.rows() {
                    return RowsMatch::Differ;
                }
                let rows = u32::try_from(x.rows().0).unwrap_or(u32::MAX);
                let equal = (0..rows).map(ryo_table::RowNumber).all(|row| {
                    columns().all(|c| x.cell(row, c) == y.cell(row, c))
                });
                if !equal {
                    return RowsMatch::Differ;
                }
            }
            (Some(_), None) | (None, Some(_)) => return RowsMatch::Differ,
        }
    }
}
