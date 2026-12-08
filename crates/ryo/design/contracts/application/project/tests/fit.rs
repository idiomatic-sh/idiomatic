// Source references without another revision refer to 2a207464c, crates/ryo/crates/executor/src.
// Compile probes of application/project: its listed interface used the way the moved cross-file code uses it.
mod worker_transfer;
use carry_contract::{carried_word, pack_file};

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use instrumentation::Instruments;
use ryo_cross_file::domain::budget::interface::RuleBudget;
use ryo_cross_file::inbound::use_cases::cross_file::interface::CrossFileUseCase;
use ryo_cross_file::inbound::use_cases::cross_file::use_case::{CrossFileEnv, CrossFileUseCaseImpl};
use ryo_cross_file::inbound::use_cases::project_population::interface::ProjectPopulationUseCase;
use ryo_cross_file::{
    BudgetCheck, CrossFileAnswer, CrossFileAnswers, CrossFilePartial, PartialPlace, ProjectInputs, ProjectPopulation,
    ProjectRoot, RequestFile, RequestNumber,
};
use ryo_execute::{AnswerWord, CarriedInput, CutFrontier, PartialRead, RequestPlace, RuleAnswer};
use ryo_language::{FileNote, FilePath, LanguagePort, ManifestFile, ManifestText, Refused};
use ryo_operators::{FileBuffers, PlanInputs, PlanNodeId, Resources, Run, RuleOrdinal};
use ryo_symbols::{Dictionary, TextBytes, TextId};
use ryo_table::{CellWord, StoreFactory, TableError, Tables, WorkerShare};
use ryo_tree::{Locate, Place};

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
    fn locate_row<'a>(
        &self, coordinates: &mut HashMap<ryo_relations::FileId, E::Locate>,
        files: &[RequestFile<'_>], subject_path: Option<&str>,
        spans_in_key_then_subject_order: impl Iterator<Item = (&'a str, ryo_table::ByteSpan)> + Clone,
    ) -> Result<ryo_execute::AnswerPlace, ryo_execute::FileRefusal> {
        let version = files.iter().find_map(|slot| match slot {
            RequestFile::Read { file, version, path } if Some(path.as_ref()) == subject_path => Some((*file, version)),
            _ => None,
        });
        let location = version.map(|(file, version)| {
            let locate = coordinates.entry(file).or_insert_with(|| {
                let mut locate = clone_locate(&self.locate);
                locate.next_file();
                locate
            });
            (locate, <&[u8]>::from(version.bytes.bytes()))
        });
        closed_place(location, spans_in_key_then_subject_order)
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

/// The kept adapter supplies effective capacity to the closed scheduler (batch.rs:766).
fn worker_count(c: ryo_scheduler::WorkerCount) -> ryo_scheduler::WorkerCount {
    c
}

/// Cohort eligibility (batch.rs:766): `SpreadService` is built with the worker count, and a large cohort's rule groups
/// are `count` shards, `skip(shard).step_by(count)` (mirrors
/// `for (plan, jobs) in programs.iter().skip(shard).step_by(count) {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:272).
fn shards<'a, G>(
    scheduler: Arc<dyn ryo_scheduler::SchedulerPort>,
    workers: ryo_scheduler::WorkerCount,
    groups: &'a [G], run: &ryo_cross_file::CrossFileRun<'_>,
) -> (ryo_cross_file::domain::spread::service::SpreadService<PointLog>, Vec<Vec<&'a G>>) {
    let spread = ryo_cross_file::domain::spread::service::SpreadService::new(
        scheduler,
        worker_count(workers),
        PointLog::default(),
    );
    let parallel = u32::from(workers) > 1 && groups.len() > 1 && usize::from(run.registered_work) >= 128;
    let count = if groups.is_empty() { 0 } else if parallel { (u32::from(workers) as usize).min(groups.len()) } else { 1 };
    let split = (0..count).map(|shard| groups.iter().skip(shard).step_by(count).collect()).collect();
    (spread, split)
}

/// A deterministic local scheduler dispatches the submitted ordinals without starting threads.
#[derive(Debug)]
struct LocalScheduler;

impl ryo_scheduler::SchedulerPort for LocalScheduler {
    fn run(&self, workers: &mut [Box<dyn FnMut(ryo_scheduler::JobNumber) + Send + '_>], count: ryo_scheduler::JobCount)
        -> Result<(), ryo_scheduler::SchedulerError> {
        if workers.is_empty() { return Err(ryo_scheduler::SchedulerError::NoWorkers); }
        for ordinal in 0..u32::from(count) {
            let index = ordinal as usize % workers.len();
            workers[index](ordinal.into());
        }
        Ok(())
    }

    fn on_owner(&self, job: &mut (dyn FnMut() + Send)) -> Result<(), ryo_scheduler::SchedulerError> {
        job();
        Ok(())
    }
}

/// The same closed groups straddle batch.rs:766 when only non-closed registrations change.
fn registered_threshold(requests: &[ryo_cross_file::CrossFileRequest<'_>],
                        bindings: &[ryo_execute::ScanBinding]) {
    let scheduler: Arc<dyn ryo_scheduler::SchedulerPort> = Arc::new(LocalScheduler);
    let groups = [0, 1];
    let below = call_inputs(requests, bindings, 127usize.into());
    let above = call_inputs(requests, bindings, 128usize.into());
    let (_, serial) = shards(scheduler.clone(), 2u32.into(), &groups, &below);
    let (_, parallel) = shards(scheduler, 2u32.into(), &groups, &above);
    assert_eq!(serial, vec![vec![&0, &1]]);
    assert_eq!(parallel, vec![vec![&0], vec![&1]]);
}

/// Selected ordinals define the owned layout at batch.rs:293-295; no port borrow escapes.
fn read_and_keep<S: Tables, I: Instruments>(
    population: &dyn ProjectPopulationUseCase<S, I>,
    programs: &ryo_programs::Programs,
    selected: &[RuleOrdinal],
    inputs: ProjectInputs<'_>,
) -> ProjectPopulation<S::Packed, I> {
    population.project_population(programs, selected, inputs)
}

/// Layout ownership (batch.rs:294): the population has no lifetime, so it erases into a `'static` value.
fn population_is_owned<K: ryo_table::StoredRead + Send + Sync + 'static, I: Instruments>(p: ProjectPopulation<K, I>) -> Box<dyn std::any::Any + Send + Sync> {
    Box::new(p)
}

/// Preserve all four frontier outcomes and their load-qualified binding (closed_workers.rs:101-121).
fn handoff<S: Tables>(
    sink: &mut ryo_cross_file::FileHandover<'_, S>, file: ryo_relations::FileId,
    binding: ryo_execute::BindingPlace, request: RequestPlace, partial: &[PartialRead],
    inputs: &[CarriedInput], refused: &ryo_execute::FileRefusal, language: ryo_language::LanguageNumber,
    notes: ryo_language::Bytes, manifest: ManifestText,
) {
    use ryo_execute::CrossFileSink;
    for outcome in [CutFrontier::Rows { inputs, partial }, CutFrontier::Empty { partial },
                    CutFrontier::SyntaxRejected, CutFrontier::Refused(refused)] {
        sink.frontier(file, binding, request, outcome);
    }
    sink.notes(file, language, notes);
    sink.manifest(file, manifest);
}

/// Shard-end transfer: only the used transfer suffix remains (frontier.rs:449,484-490).
fn finish_shard<S: Tables>(
    receive: &dyn ryo_cross_file::inbound::use_cases::receive::interface::ReceiveUseCase<S>,
    mut shard: ryo_cross_file::Handover<S>,
) -> ryo_cross_file::Handovers<S> {
    receive.receive(&mut shard);
    ryo_cross_file::Handovers(vec![shard])
}

/// Lint lends the same resident collections on successive calls (batch.rs:498,702).
fn dispatch<S: Tables>(
    cross: &dyn CrossFileUseCase<Store = S>, run: ryo_cross_file::CrossFileRun<'_>,
    handovers: ryo_cross_file::Handovers<S>, resident: &mut ryo_cross_file::ClosedPopulations<S::Packed>,
) -> Result<CrossFileAnswers<S>, ryo_cross_file::CrossFileError> {
    cross.cross_file(run, handovers, resident)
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
    writer: &mut impl ryo_relations::RowWriter,
) -> Result<ryo_language::ProjectAnswer, ryo_execute::FileRefusal> {
    if let ProjectRoot::Refused(text) = &inputs.root_check {
        return Err(ryo_execute::FileRefusal::Project(ryo_execute::ProjectRefusal::from(String::from(text.as_ref()))));
    }
    let initial = ryo_language::ObservedEntries::new(inputs.given_inventory.entries.clone());
    let request = ryo_language::ProjectToRead {
        root: inputs.root,
        repository: match inputs.authority {
            ryo_cross_file::ProjectAuthority::Given => ryo_language::Repository::Given,
            ryo_cross_file::ProjectAuthority::Disk(_) => ryo_language::Repository::Disk,
        },
        search_scope: inputs.scope,
        given_inventory: inputs.given_inventory,
        observed_entries: &initial,
        manifests: held_manifests,
        files: inputs.inventory,
        notes: held_notes,
        wanted,
    };
    let observed = observations(language.project_entries(&request), inputs.observe);
    let request = ryo_language::ProjectToRead { observed_entries: &observed, ..request };
    let mut symbols = ryo_language::Symbols::default();
    let mut staged = ryo_language::ProjectFileRows::new();
    let answer = language.project(&request, &mut symbols, &mut staged)
        .map_err(|e| ryo_execute::FileRefusal::Project(ryo_execute::ProjectRefusal::from(e.to_string())))?;
    if answer.observed_entries != observed.as_slice() {
        return Err(ryo_execute::FileRefusal::Project(ryo_execute::ProjectRefusal::from(
            String::from("project observation receipt differs from its input")
        )));
    }
    staged.drain_into(writer);
    Ok(answer)
}

/// At replay/batch.rs:736-745 an unread input is refused with the reason lint's corpus answered; this crate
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

/// Inventory-only unknowns preserve prior attribution and have no rejected-syntax paths (report.rs:52-55).
fn withheld<S: Tables>(
    request: RequestNumber, rule: RuleOrdinal, inputs: &ProjectInputs<'_>,
    prior: Vec<CrossFilePartial>, emit: ryo_execute::PartialRelation,
) -> CrossFileAnswer<S> {
    let mut at = Vec::with_capacity(inputs.inventory.len() + prior.len());
    for path in inputs.inventory {
        at.push(CrossFilePartial { at: PartialPlace::File(path.clone()), read: PartialRead {
            relation: emit.clone(), lacking: ryo_relations::Missing::Any,
            cause: ryo_execute::PartialCause::from(
                String::from("project phase diagnostic emit: named producer is incomplete: every source partition was explicitly skipped")
            ),
        }});
    }
    at.extend(prior);
    CrossFileAnswer {
        request, rule, answer: RuleAnswer::Empty { partial: at.iter().map(|p| p.read.clone()).collect() },
        skipped: Box::new([]), partial: at.into_boxed_slice(),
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

/// Validate typed spans, then try ordered keys and subject in the selected file version (answer.rs:183-227).
fn closed_place<'a, L: Locate>(
    location: Option<(&mut L, &[u8])>, candidates: impl Iterator<Item = (&'a str, ryo_table::ByteSpan)> + Clone,
) -> Result<ryo_execute::AnswerPlace, ryo_execute::FileRefusal> {
    for (column, span) in candidates.clone() {
        if span.start > span.end {
            return Err(ryo_execute::FileRefusal::Answer(ryo_language::ToolMessage::from(
                format!("location column {column} has a reversed byte range")
            )));
        }
    }
    if let Some((locate, bytes)) = location {
        for (_, span) in candidates {
            if u32::from(span.end) as usize <= bytes.len() {
                if let Place::At { line, column } = locate.place_of(bytes.into(), span.start) {
                    return Ok(ryo_execute::AnswerPlace { line, column });
                }
            }
        }
    }
    Ok(ryo_execute::AnswerPlace { line: 0u32.into(), column: 0u32.into() })
}

/// Publish the materialized emit with the request's policy and shared run words (session.rs:264, answer.rs:51-54).
fn publish_answer<S: Tables, E: CrossFileEnv>(
    buffers: &mut FileBuffers<S>, programs: &ryo_programs::Programs, words: &ryo_execute::AnswerWords,
    rule: &ryo_cross_file::ClosedRule, resources: &MovedPhaseResources, admitted: &[ryo_relations::FileId],
    paths: &[ryo_language::SourcePath<'_>], partial: Vec<PartialRead>,
    locating: &MovedLocating<E>, coordinates: &mut HashMap<ryo_relations::FileId, E::Locate>, files: &[RequestFile<'_>],
) -> Result<RuleAnswer<S>, ryo_execute::FileRefusal> {
    let emit = ryo_programs::load::service::emit(programs, rule.rule);
    let plan = ryo_programs::load::service::plan(programs, rule.rule);
    let node = PlanNodeId::from(u32::try_from(usize::from(emit.step)).map_err(|_| ryo_execute::FileRefusal::IncompleteFill)?);
    let ryo_operators::NodeTable::Materialized(table) = ryo_operators::run::service::table(buffers, node) else {
        return Ok(RuleAnswer::Empty { partial });
    };
    let shape = ryo_operators::prepare::service::shape(plan, node);
    let key = emit.key.iter().map(|name| ryo_table::table::service::column_number(shape, name.as_ref().into())).collect::<Result<_, _>>()
        .map_err(ryo_execute::FileRefusal::Table)?;
    let bound = ryo_programs::BoundEmit { node, subject: emit.subject_column, key };
    let descriptor = ryo_execute::AnswerEmit { bound: &bound, rows: rule.rows,
        admitted: ryo_execute::AdmittedFiles::Listed(admitted), origin: ryo_execute::NodeOrigin::InCell };
    use ryo_table::StoredRead;
    let read = ryo_operators::run::service::read(buffers, &table);
    let place = |row| {
        let subject = read.cell(row, bound.subject);
        let subject_path = if read.kind(bound.subject) == ryo_table::CellKind::File {
            usize::try_from(u64::from(subject)).ok().and_then(|i| paths.get(i)).map(AsRef::as_ref)
        } else { None };
        let spans = bound.key.iter().chain(std::iter::once(&bound.subject)).filter_map(|&col| {
            if read.kind(col) != ryo_table::CellKind::Span { return None; }
            let word = u64::from(read.cell(row, col));
            if word == u64::MAX { return None; }
            let span = ryo_table::ByteSpan { start: ((word >> 32) as u32).into(), end: (word as u32).into() };
            (span != ryo_table::NO_SPAN).then(|| (ryo_table::table::service::columns(shape)[u32::from(col) as usize].name.as_ref(), span))
        });
        locating.locate_row(coordinates, files, subject_path, spans)
    };
    let rows = ryo_execute::AnswerTable::<S>::publish(words, buffers, plan, descriptor,
        ryo_execute::AbsentWord::Known(resources.absent), &JobLookup(&resources.symbols), paths, place)?;
    Ok(RuleAnswer::Rows { rows, words: words.clone(), partial })
}

/// The publication probe reads the same job dictionary through a test-local lookup adapter.
struct JobLookup<'a>(&'a Dictionary);

impl ryo_symbols::Lookup for JobLookup<'_> {
    fn count(&self) -> ryo_symbols::TextCount {
        self.0.count()
    }

    fn find(&self, bytes: TextBytes<'_>) -> ryo_symbols::TextLookup {
        self.0.find(bytes)
    }

    fn text(&self, id: TextId) -> TextBytes<'_> {
        self.0.text(id)
    }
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
    supplied: Vec<S::Table>,
    observations: HashMap<(RuleOrdinal, ryo_operators::ObservationBindingId), S::Table>,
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
            None => ryo_operators::FactRows::Refused(ryo_operators::OperatorFault::MissingInput),
        }
    }
    fn fill(
        &mut self,
        relation: ryo_operators::prepare::types::RelationInput,
        _demand: &ryo_operators::prepare::types::Demand,
        buffers: &mut FileBuffers<S>,
        _symbols: &mut Dictionary,
    ) -> Result<(), ryo_operators::OperatorFault> {
        if let Some((shape, blocks)) = self.population.get(&relation) {
            let prepared = ryo_operators::run::service::prepare(buffers, shape);
            let pieces: Vec<&S::Packed> = blocks.iter().collect();
            let table = ryo_operators::run::service::population(buffers, &prepared, &pieces).map_err(|e|
                ryo_operators::OperatorFault::Fill(ryo_operators::FillMessage::from(e.to_string())))?;
            self.facts.insert(relation, table);
        }
        Ok(())
    }
    fn frontier(&self, place: ryo_operators::prepare::types::FrontierPlace) -> ryo_operators::HeldRows<S::Table> {
        match self.frontiers.get(&(place.rule, place.input)) {
            Some(table) => ryo_operators::HeldRows::Held(table.clone()),
            None => ryo_operators::HeldRows::Withheld(ryo_operators::WithheldInput::from(0u32)),
        }
    }
    fn hosted(&self, number: ryo_operators::prepare::types::HostedNumber) -> ryo_operators::HeldRows<S::Table> {
        match self.hosted.get(usize::try_from(u32::from(number)).unwrap_or(usize::MAX)) {
            Some(table) => ryo_operators::HeldRows::Held(table.clone()),
            None => ryo_operators::HeldRows::Withheld(ryo_operators::WithheldInput::from(u32::from(number))),
        }
    }
    fn observation(&self, place: ryo_operators::prepare::types::BoundObservationPlace) -> ryo_operators::HeldRows<S::Table> {
        self.observations.get(&(place.rule, place.input)).cloned().map(ryo_operators::HeldRows::Held)
            .unwrap_or_else(|| ryo_operators::HeldRows::Withheld(u32::from(place.input).into()))
    }
    fn supplied(&self, at: ryo_operators::InputNumber) -> ryo_operators::HeldRows<S::Table> {
        self.supplied.get(usize::from(at)).cloned().map(ryo_operators::HeldRows::Held)
            .unwrap_or_else(|| ryo_operators::HeldRows::Withheld(0u32.into()))
    }
    fn native_extent(&self, _: ryo_operators::RelationInput) -> ryo_operators::NativeExtent {
        ryo_operators::NativeExtent::Filled
    }
    fn text_kinds(&self) -> &[ryo_operators::TextCarriage] { &[] }
    fn tree(&self) -> &Self::Tree {
        &self.tree
    }
    fn phase(&self) -> ryo_operators::RunPhase<'_> {
        ryo_operators::RunPhase::AfterLastFile(ryo_operators::AdmittedSubjects(&self.admitted))
    }
    fn kind_words(&self) -> &[CellWord] {
        &[]
    }
    fn field_words(&self) -> ryo_operators::FieldWords<'_> {
        ryo_operators::FieldWords::Fixed(&[])
    }
}

/// The cross-file job's resources: the run's file paths and the job's dictionary; no file is open.
struct MovedPhaseResources {
    /// The run's file paths, indexed by the file cell.
    paths: Vec<Arc<std::path::Path>>,
    absent: TextId,
    /// The job's dictionary, seeded from the joined one.
    symbols: Dictionary,
}

/// Review finding 3: a path cell answers the request's path text, and the job interns into its own seeded dictionary
/// (the closed shard installs its path set before evaluating requests,
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:262).
impl Resources for MovedPhaseResources {
    fn path(&self, file: CellWord) -> TextBytes<'_> {
        match self.paths.get(usize::try_from(u64::from(file)).unwrap_or(usize::MAX)) {
            Some(path) => TextBytes::from(path.as_os_str().as_encoded_bytes()),
            None => TextBytes::from(&[][..]),
        }
    }
    fn capture_path(&self, file: CellWord) -> Result<ryo_operators::CapturePath, ryo_operators::OperatorFault> {
        usize::try_from(u64::from(file)).ok().and_then(|n| self.paths.get(n)).cloned()
            .map(ryo_operators::run::service::capture_path).ok_or(ryo_operators::OperatorFault::UnboundCaptureFile)
    }
    fn absent_word(&self) -> TextId { self.absent }
    type Render<'a> = ClosedRenderer;
    fn renderer(&mut self) -> ClosedRenderer { ClosedRenderer }
    fn source(&self) -> ryo_operators::OpenFileBytes<'_> {
        ryo_operators::OpenFileBytes::from(&[][..])
    }
    fn symbols(&mut self) -> &mut Dictionary {
        &mut self.symbols
    }
}

/// After-last-file rendering has no active file (finish/session.rs:235).
struct ClosedRenderer;
impl ryo_operators::RenderRows for ClosedRenderer {
    fn render<'a>(&mut self, requests: impl Iterator<Item = ryo_operators::RenderRequest<'a>>,
                  mut accept: impl FnMut(ryo_operators::RenderOutcome) -> Result<(), ryo_operators::OperatorFault>)
        -> Result<(), ryo_operators::OperatorFault> {
        for _ in requests { accept(ryo_operators::RenderOutcome::Unsupported(0u8.into()))?; }
        Ok(())
    }
}

/// Review finding 2 and ledgers L24, L25: each rule runs its own load-time plan from a `FileBuffers` opened per job,
/// its emit step `n` being node `n` of that plan, and the request's memo is released after it (mirrors
/// `let plan = &self.schedule.programs[rule].as_ref().unwrap().plan;`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:782).
fn run_rule<S: Tables, R: Run<S>>(
    run: &R,
    buffers: &mut FileBuffers<S>,
    programs: &ryo_programs::Programs,
    rule: RuleOrdinal,
    carried: &[PlanNodeId], missing: &[(ryo_relations::RelationName, ryo_execute::IncompleteScope)],
    inputs: &mut MovedPhaseInputs<S>,
    resources: &mut MovedPhaseResources,
) -> Result<(), ryo_operators::OperatorFault> {
    let node = PlanNodeId::from(u32::try_from(usize::from(ryo_programs::load::service::emit(programs, rule).step)).map_err(|_| ryo_operators::OperatorFault::MissingInput)?);
    let mut incomplete = Vec::new();
    for base in ryo_programs::load::service::bases(programs, rule) {
        for (name, scope) in missing {
            if name == &base.name {
                let scope = match scope {
                    ryo_execute::IncompleteScope::Repository => ryo_execute::IncompleteScope::Repository,
                    ryo_execute::IncompleteScope::File(file) => ryo_execute::IncompleteScope::File(*file),
                };
                incomplete.push(ryo_execute::IncompleteRead { input: base.node, scope });
            }
        }
    }
    ryo_operators::run::service::protect(buffers, carried);
    ryo_execute::restrict_uncertain(run, ryo_programs::load::service::plan(programs, rule), node, &incomplete, buffers, inputs, resources)
        .and_then(|()| run.run(ryo_programs::load::service::plan(programs, rule), node, buffers, inputs, resources))
}

/// Ledger L50 (proof): lint makes `RequestFile::Absent` only for a missing path, never for a non-file.
fn absent<'a>(s: ryo_corpus::PathStat, file: ryo_relations::FileId, path: &'a str) -> Result<RequestFile<'a>, Option<u64>> {
    match s {
        ryo_corpus::PathStat::Missing => Ok(RequestFile::Absent { file, path: path.into() }),
        ryo_corpus::PathStat::NotAFile(size) => Err(Some(u64::from(size))),
        ryo_corpus::PathStat::Found(_) => Err(None),
    }
}

/// Lint's resident-memory budget as an implementer of this crate's `RuleBudget` writes it: a shared reading behind a
/// lock (mirrors `within(memory.resident_bytes()?, run.budget, ..)` @f4ae3bd802:crates/ryo/crates/core/src/application/cross_file/ordinary/service.rs:34).
struct ResidentBudget<I> {
    /// Records one check and one outcome per rule.
    kit: I,
    /// The latest resident reading, shared with the edge that samples it.
    resident: Arc<Mutex<Result<u64, ryo_language::ToolMessage>>>,
    /// The bytes a rule may start under.
    limit: u64,
}

impl<I: Instruments> RuleBudget for ResidentBudget<I> {
    fn check(&self, _rule: RuleOrdinal) -> Result<BudgetCheck, ryo_language::ToolMessage> {
        let point = "cross_file.budget.check".into();
        let start = self.kit.enter(point);
        let result = self.resident.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
            .map(|bytes| if bytes <= self.limit { BudgetCheck::Fits } else { BudgetCheck::Exceeds });
        let outcome = match &result { Ok(BudgetCheck::Fits) => "fits", Ok(BudgetCheck::Exceeds) => "exceeds",
                                      Err(_) => "read_error" };
        self.kit.outcome(point, outcome.into());
        self.kit.leave(start, &row_counts(1.into(), 1.into()));
        result
    }
}

/// Observe exactly the paths requested by this provider (project.rs:220-233).
fn observations(mut entries: ryo_language::ProjectEntries, bridge: &dyn ryo_language::FileProject) -> ryo_language::ObservedEntries {
    entries.0.sort_unstable();
    entries.0.dedup();
    bridge.entries(&entries.0)
}

/// Inventory errors, consulted names and entry observations belong to the original request (batch.rs:717-745, stored.rs:1474).
fn evidence(req: &ryo_cross_file::CrossFileRequest<'_>, answer: ryo_language::ProjectAnswer)
    -> (Box<[Refused]>, ryo_cross_file::RequestDependencies) {
    (unread_of(req.inventory_files), ryo_cross_file::RequestDependencies {
        request: req.request, consulted: answer.consulted, observed: answer.observed_entries,
    })
}

/// Original position is independent of the compact dispatch index (replay/batch.rs:786).
fn original_position() -> RequestNumber { RequestPlace::from(3_u32) }

/// The physical base may differ from the request root (project.rs:283-295).
fn disk_base(base: &std::path::PathBuf) -> ryo_cross_file::ProjectAuthority<'_> {
    ryo_cross_file::ProjectAuthority::Disk(base.as_path())
}

/// Each request fills only the identified host's local table (hosted.rs:162-171).
fn fill_host(run: &ryo_cross_file::CrossFileRun<'_>, req: &ryo_cross_file::CrossFileRequest<'_>,
             rule: &ryo_cross_file::ClosedRule, symbols: &mut Dictionary, writers: &mut [&mut dyn ryo_table::TableFill])
    -> Result<(), ryo_execute::FileRefusal> {
    let binding = &run.bindings[usize::from(rule.binding.0)];
    assert_eq!(binding.hosted.len(), writers.len());
    for (source, writer) in binding.hosted.iter().zip(writers) {
        req.hosted[usize::from(source.supplier)].fill(source.table, symbols, *writer)?;
    }
    Ok(())
}

/// Observe the actual scan through the owned population's ProjectTables impl (project.rs:217-233).
fn visit_layout<K: ryo_table::StoredRead + Send + Sync + 'static, I: Instruments>(
    layout: &ProjectPopulation<K, I>, file: ryo_relations::FileId, path: &str,
    observer: &dyn ryo_language::FileProject, notes: &ryo_language::Bytes, lang: ryo_execute::FileLanguage,
    relations: &[ryo_relations::Relation], dictionary: &mut Dictionary, fills: &mut [&mut dyn ryo_table::TableFill],
) -> Result<ryo_execute::ProjectFileRead, ryo_execute::FileRefusal> {
    use ryo_execute::ProjectTables;
    layout.file_tables(file, ryo_language::SourcePath::from(path), observer, notes, lang, relations, dictionary, fills)
}

/// The local adapter test exercises execute's production interfaces (project.rs:217, frontier.rs:304).
fn contracts<'t, S: Tables, I: Instruments>(
    layout: &ProjectPopulation<S::Packed, I>, shard: &mut ryo_cross_file::Handover<S>,
    source: ryo_execute::CarrySource<'_>, buffers: &mut FileBuffers<S>,
    file: ryo_relations::FileId, tables: impl IntoIterator<Item = ryo_execute::CarryTable<'t, S::Table>>,
    expected: ryo_language::NoteRequest,
) -> Result<(), TableError> where S::Table: 't {
    use ryo_execute::ProjectTables;
    assert_eq!(layout.reads_in_visit(), expected);
    pack_file(&mut shard.file(), buffers, source, file, tables)
}

/// The read error comes from the collection-time corpus probe, even for an inventory-only path (batch.rs:736-745).
fn missing_slots(req: &ryo_cross_file::CrossFileRequest<'_>, missing: &[usize]) -> Vec<Refused> {
    missing.iter().map(|&slot| {
        if let RequestFile::Unread { refused, .. } = &req.inventory_files[slot] {
            return Refused { path: refused.path.clone(), reason: refused.reason.clone() };
        }
        let path = &req.inputs.inventory[slot];
        let failure = req.inputs.corpus.missing_contribution(req.inputs.root, path);
        let reason: String = failure.into();
        Refused { path: path.clone(), reason: ryo_language::ToolMessage::from(reason) }
    }).collect()
}

/// The project-side consumer of execute's source stream.
mod carry_contract {
    use crate::worker_transfer;
    use ryo_execute::{CarriedBlock, CutFrontier, RequestPlace};
    use ryo_language::ManifestText;
    use ryo_operators::FileBuffers;
    use ryo_symbols::{Dictionary, TextId};
    use ryo_table::{CellWord, TableError, Tables};
    use std::collections::HashMap;

    /// The project accepts the evaluator's existing crossings as one lazy source stream.
    pub(super) fn pack_file<'t, S: Tables>(
        sink: &mut impl ryo_execute::CrossFileSink<S>, buffers: &mut FileBuffers<S>,
        source: ryo_execute::CarrySource<'_>, file: ryo_relations::FileId,
        tables: impl IntoIterator<Item = ryo_execute::CarryTable<'t, S::Table>>,
    ) -> Result<(), TableError> where S::Table: 't {
        sink.carry(source, buffers, file, tables)
    }

    /// One source's identities and the destination tables shared by its successive carried blocks.
    struct SourceNumbers<'a, 'source> {
        source: &'a ryo_execute::CarrySource<'source>,
        files: &'a mut HashMap<Box<str>, CellWord>,
        paths: &'a mut Vec<Box<str>>,
        words: &'a mut Dictionary,
        public: &'a HashMap<u32, Vec<TextId>>,
        absent: &'a ryo_execute::AbsentWord,
        translated: HashMap<u64, CellWord>,
    }

    impl worker_transfer::CarryNumbers for SourceNumbers<'_, '_> {
        fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
            let ordinal = usize::try_from(u64::from(file)).map_err(|_| TableError::UnboundFile { file })?;
            let spelling: &str = self.source.paths.get(ordinal).ok_or(TableError::UnboundFile { file })?.as_ref();
            if let Some(&number) = self.files.get(spelling) {
                return Ok(number);
            }
            let next = u64::try_from(self.paths.len()).map_err(|_| TableError::UnboundFile { file })?;
            let number = CellWord::from(next);
            self.paths.push(spelling.into());
            self.files.insert(spelling.into(), number);
            Ok(number)
        }

        fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
            if let Some(&number) = self.translated.get(&u64::from(word)) {
                return Ok(number);
            }
            let number = carried_word(self.source, word, self.words, self.public, self.absent)?;
            self.translated.insert(u64::from(word), number);
            Ok(number)
        }
    }

    /// Project-side composition probe. A shard keeps destination identities across source streams.
    struct TransferWorld<S: Tables, X> {
        events: X,
        files: HashMap<Box<str>, CellWord>,
        paths: Vec<Box<str>>,
        words: Dictionary,
        public: HashMap<u32, Vec<TextId>>,
        absent: ryo_execute::AbsentWord,
        blocks: HashMap<(ryo_relations::FileId, CarriedBlock), S::Packed>,
    }

    impl<S: Tables, X: ryo_execute::CrossFileSink<S>> ryo_execute::CrossFileSink<S> for TransferWorld<S, X> {
        fn carry<'t>(&mut self, source: ryo_execute::CarrySource<'_>, buffers: &mut FileBuffers<S>,
                     file: ryo_relations::FileId, tables: impl IntoIterator<Item = ryo_execute::CarryTable<'t, S::Table>>)
                     -> Result<(), TableError> where S::Table: 't {
            let mut numbers = SourceNumbers {
                source: &source, files: &mut self.files, paths: &mut self.paths,
                words: &mut self.words, public: &self.public, absent: &self.absent, translated: HashMap::new(),
            };
            let mut worker = worker_transfer::WorkerTransfer::new(buffers, &mut numbers);
            let home = CellWord::from(u64::from(u32::from(file)));
            let blocks = tables.into_iter().map(|entry| (entry.block, entry.table, entry.retained));
            worker.carry(home, blocks, |block, packed| {
                self.blocks.insert((file, block), packed);
            })
        }

        fn frontier(&mut self, file: ryo_relations::FileId, binding: ryo_execute::BindingPlace,
                    request: RequestPlace, frontier: CutFrontier<'_>) {
            self.events.frontier(file, binding, request, frontier);
        }

        fn notes(&mut self, file: ryo_relations::FileId, language: ryo_language::LanguageNumber, notes: ryo_language::Bytes) {
            self.events.notes(file, language, notes);
        }

        fn manifest(&mut self, file: ryo_relations::FileId, text: ManifestText) {
            self.events.manifest(file, text);
        }
    }

    /// Drive the same signed source call used by FileHandover with its concrete composition probe.
    /// Both heads are already-present evaluator outputs; the tail remains lazy.
    pub fn two_blocks_from_one_source<'t, S: Tables, X: ryo_execute::CrossFileSink<S>>(
        buffers: &mut FileBuffers<S>, events: X, identity: ryo_execute::CarrySource<'_>,
        file: ryo_relations::FileId, words: Dictionary, public: HashMap<u32, Vec<TextId>>,
        absent: ryo_execute::AbsentWord, first: ryo_execute::CarryTable<'t, S::Table>,
        second: ryo_execute::CarryTable<'t, S::Table>,
        tail: impl IntoIterator<Item = ryo_execute::CarryTable<'t, S::Table>>,
    ) -> Result<(), TableError> where S::Table: 't {
        let mut world = TransferWorld::<S, X> {
            events, words, public, absent, files: HashMap::new(), paths: Vec::new(), blocks: HashMap::new(),
        };
        let ids = [first.block, second.block];
        let source_tables = std::iter::once(first).chain(std::iter::once(second)).chain(tail);
        pack_file(&mut world, buffers, identity, file, source_tables)?;
        assert!(ids.into_iter().all(|block| world.blocks.contains_key(&(file, block))));
        Ok(())
    }

    /// Reserved identities are independent of equal ordinary spellings (frontier.rs:374-390).
    pub(super) fn carried_word(
        source: &ryo_execute::CarrySource<'_>, word: CellWord, dest: &mut Dictionary,
        public: &HashMap<u32, Vec<TextId>>, absent: &ryo_execute::AbsentWord,
    ) -> Result<CellWord, TableError> {
        use ryo_symbols::{Intern, Lookup};
        let raw = u32::try_from(u64::from(word)).map_err(|_| TableError::UnboundWord { word })?;
        if u64::from(raw) >= u64::from(source.symbols.count()) {
            return Err(TableError::UnboundWord { word });
        }
        let id = TextId::from(raw);
        let mapped = match source.absent {
            ryo_execute::AbsentWord::Known(special) if special == id => match absent {
                ryo_execute::AbsentWord::Known(id) => *id,
                ryo_execute::AbsentWord::Missing => return Err(TableError::MissingPublicNull),
            },
            _ => match source.reserved.iter().position(|&special| special == id) {
                Some(index) => match source.language {
                    ryo_execute::FileLanguage::Claimed(language) => *public.get(&u32::from(language))
                        .and_then(|ids| ids.get(index)).ok_or(TableError::UnboundWord { word })?,
                    ryo_execute::FileLanguage::Unclaimed => return Err(TableError::UnboundWord { word }),
                },
                None => dest.intern(source.symbols.text(id)),
            },
        };
        Ok(u64::from(u32::from(mapped)).into())
    }
}

/// Keep load-owned coverage and absent identity (closed_workers.rs:25-38, frontier.rs:377).
fn coverage<'a>(run: &ryo_cross_file::CrossFileRun<'_>, request: &'a ryo_cross_file::CrossFileRequest<'_>,
                rule: &ryo_cross_file::ClosedRule) -> (&'a ryo_programs::RuleCoverage, TextId) {
    let binding = &run.bindings[usize::from(rule.binding.0)];
    (ryo_programs::load::service::coverage(request.programs, rule.rule, binding.slice), ryo_programs::load::service::absent_word(request.programs))
}

/// Project's point assertions share counters across retained layouts and closed workers.
#[derive(Clone, Default)]
struct PointLog(Arc<Mutex<HashMap<instrumentation::PointName, PointCounts>>>);

/// Counts the calls, rows and named outcomes observed at a single point.
#[derive(Default)]
struct PointCounts {
    /// Starts observed at this point, used to reject missing work.
    enters: u64,
    /// Completions compared with starts to detect an unfinished operation.
    leaves: u64,
    /// Reported counters summed by the producing operation’s label.
    named: Vec<instrumentation::MeasurementCount>,
    /// Occurrences by stable outcome name, so tests can distinguish branch results.
    outcomes: HashMap<&'static str, u64>,
}

impl Instruments for PointLog {
    type Start = instrumentation::PointName;

    fn enter(&self, point: Self::Start) -> Self::Start {
        self.0.lock().unwrap().entry(point).or_default().enters += 1;
        point
    }

    fn leave(&self, point: Self::Start, supplied: &[instrumentation::MeasurementCount]) {
        let mut log = self.0.lock().unwrap();
        let counts = log.entry(point).or_default();
        counts.leaves += 1;
        for count in supplied {
            if let Some(total) = counts.named.iter_mut().find(|total| total.name == count.name) {
                total.value = (u64::from(total.value) + u64::from(count.value)).into();
            } else {
                counts.named.push(*count);
            }
        }
    }

    fn outcome(&self, point: Self::Start, name: instrumentation::OutcomeName) {
        let mut log = self.0.lock().unwrap();
        *log.entry(point).or_default().outcomes.entry(name.into()).or_default() += 1;
    }
}

impl PointLog {
    fn enters(&self, point: instrumentation::PointName) -> u64 {
        self.0.lock().unwrap().get(&point).map_or(0, |counts| counts.enters)
    }
}

/// Every expected stage of finish_projects must run and leave as often as it entered (batch.rs:675-885).
fn points(kit: &PointLog, expected: &[instrumentation::PointName]) {
    let log = kit.0.lock().unwrap();
    assert_eq!(log.len(), expected.len());
    for point in expected {
        let counts = &log[point];
        assert!(counts.enters > 0);
        assert_eq!(counts.enters, counts.leaves);
    }
}

/// Scope identity distinguishes a supplied empty search list from an undeclared one (project.rs:283-295).
#[derive(PartialEq, Eq)]
struct CollectionKey {
    root: ryo_language::RootPath,
    disk: Option<std::path::PathBuf>,
    search: Option<Vec<FilePath>>,
    inventory: Vec<FilePath>,
}

/// Build the coordinator's owned collection identity before storing any retained result (batch.rs:332).
fn collection_key(inputs: &ProjectInputs<'_>) -> CollectionKey {
    let disk = match inputs.authority {
        ryo_cross_file::ProjectAuthority::Given => None,
        ryo_cross_file::ProjectAuthority::Disk(path) => Some(path.to_owned()),
    };
    let search = match inputs.scope {
        ryo_language::ProjectSearchScope::Undeclared => None,
        ryo_language::ProjectSearchScope::Declared(roots) => Some(roots.clone()),
    };
    CollectionKey { root: inputs.root.clone(), disk, search, inventory: inputs.inventory.to_vec() }
}

/// Close requests from different loads in one dispatch and retain each original publication policy (batch.rs:781-797).
fn closed_rule<'a>(req: &'a ryo_cross_file::CrossFileRequest<'a>, rule: &ryo_cross_file::ClosedRule)
    -> (RequestPlace, ryo_execute::BindingPlace, &'a ryo_operators::PreparedProgram, ryo_execute::RowKeeping) {
    (req.request, rule.binding, ryo_programs::load::service::plan(req.programs, rule.rule), rule.rows)
}

/// Resolve the selected loads' lowered names to project relations (replay/batch.rs:150-155).
fn layout_relations(programs: &ryo_programs::Programs, selected: &[RuleOrdinal], catalog: &impl ryo_relations::Catalog)
    -> Vec<(RuleOrdinal, Vec<ryo_relations::Relation>)> {
    selected.iter().map(|&ordinal| {
        let mut wanted = Vec::new();
        for base in ryo_programs::load::service::bases(programs, ordinal) {
            if let ryo_relations::RelationLookup::Found(relation) = catalog.relation_named(base.name.as_ref().into()) {
                if matches!(catalog.scope_of(relation), ryo_relations::RowScope::Project) && !wanted.contains(&relation) {
                    wanted.push(relation);
                }
            }
        }
        (ordinal, wanted)
    }).collect()
}

/// All three closed inventory cases lend the path for the request lookup (batch.rs:736-745).
fn request_path<'a>(file: &'a RequestFile<'_>) -> &'a str {
    match file {
        RequestFile::Read { path, .. } | RequestFile::Absent { path, .. } => path.as_ref(),
        RequestFile::Unread { refused, .. } => refused.path.as_ref(),
    }
}

/// Reuse each plan's worker buffers across requests; publish before releasing even on refusal (batch.rs:783-857).
fn finish_group<S: Tables, R: Run<S>, E: CrossFileEnv>(
    stores: &impl StoreFactory<Store = S>, share: WorkerShare, run: &R, locating: &MovedLocating<E>,
    group: &[(&ryo_cross_file::CrossFileRequest<'_>, &ryo_cross_file::ClosedRule)],
    resources: &mut MovedPhaseResources, inputs: &mut MovedPhaseInputs<S>, carried: &[PlanNodeId],
    missing: &[(ryo_relations::RelationName, ryo_execute::IncompleteScope)],
    joined_paths: &[ryo_language::SourcePath<'_>],
) -> Vec<Result<RuleAnswer<S>, ryo_execute::FileRefusal>> {
    let mut buffers = ryo_operators::run::service::open(stores, share);
    let words = ryo_execute::AnswerWords::new();
    let mut coordinates = HashMap::new();
    group.iter().map(|&(req, rule)| {
        let admitted: Vec<_> = req.files.iter().filter_map(|f| match f {
            RequestFile::Read { file, .. } => Some(*file), _ => None,
        }).collect();
        let answer = run_rule(run, &mut buffers, req.programs, rule.rule, carried, missing, inputs, resources)
            .map_err(ryo_execute::FileRefusal::Operator).and_then(|()| {
                publish_answer(&mut buffers, req.programs, &words, rule, resources, &admitted, joined_paths,
                               Vec::new(), locating, &mut coordinates, req.files)
            });
        ryo_operators::run::service::request_ended(&mut buffers);
        answer
    }).collect()
}

/// Replacement executes every tagged group once in interleaved shards (closed_workers.rs:272).
struct Replacement;
impl<S: Tables> ryo_cross_file::domain::spread::interface::CrossFileSpread<S> for Replacement {
    fn spread(&self, jobs: ryo_cross_file::CrossFileJobs<'_, S>)
        -> Result<ryo_cross_file::JobAnswers<S>, ryo_cross_file::CrossFileError> {
        let groups = usize::from(jobs.group_count());
        let count = if usize::from(jobs.registered_work()) >= 128 && groups > 1 { 2 } else { 1 };
        let mut answers = ryo_cross_file::JobAnswers::new();
        for shard in 0..count {
            answers.append(jobs.run_shard(shard.into(), count.into())?);
        }
        Ok(answers)
    }
}

/// Mirror per-reader public_words at project.rs:291 and map through the language selected by CarrySource.
fn seeded_word(seed: &ryo_symbols::FrozenDictionary, absent: ryo_execute::AbsentWord,
               vocabularies: &[ryo_cross_file::TransferVocabulary<'_>],
               source: &ryo_execute::CarrySource<'_>, word: CellWord) -> Result<CellWord, TableError> {
    use ryo_symbols::Intern;
    let mut dest = ryo_symbols::intern::service::seeded(seed);
    let ids = vocabularies.iter().map(|v| (u32::from(v.language), v.reasons.iter().map(|r| {
        let spelling: &'static str = r.text.into();
        dest.reserve(spelling.as_bytes().into())
    }).collect())).collect();
    carried_word(source, word, &mut dest, &ids, &absent)
}

/// A supported ordinal and a fallback share only equal sets (project.rs:52-119, batch.rs:150).
fn layouts<E: ryo_cross_file::inbound::use_cases::project_population::use_case::ProjectPopulationEnv>(
    language: Arc<dyn LanguagePort>, stores: E::Stores, catalog: E::Catalog, description: E::Description,
    kit: E::Instruments, programs: &ryo_programs::Programs, selected: [RuleOrdinal; 2], inputs: ProjectInputs<'_>,
) {
    use ryo_relations::Description;
    use ryo_cross_file::inbound::use_cases::project_population::use_case::ProjectPopulationUseCaseImpl;
    let sets = layout_relations(programs, &selected, &catalog);
    let needs_visit = sets[0].1.iter().any(|&relation| {
        description.needs_notes(relation) == ryo_relations::RelationNotes::Needed
    });
    let population = ProjectPopulationUseCaseImpl::<E>::new(language, stores, catalog, description, kit);
    let layout = population.project_population(programs, &selected, inputs);
    assert_eq!(layout.per_file(selected[0]), ryo_cross_file::ProjectReach::PerFile);
    assert_eq!(layout.per_file(selected[1]), ryo_cross_file::ProjectReach::WholeProject);
    use ryo_execute::ProjectTables;
    assert_eq!(layout.reads_in_visit() == ryo_language::NoteRequest::Wanted, needs_visit);
}

/// A second visit uses the retained measuring kit and reads precollected witness rows (project.rs:136-158).
fn retained<K: ryo_table::StoredRead + Send + Sync + 'static>(
    layout: &ProjectPopulation<K, PointLog>, kit: &PointLog,
    file: ryo_relations::FileId, path: &str, observer: &dyn ryo_language::FileProject,
    notes: &ryo_language::Bytes, relations: &[ryo_relations::Relation], dictionary: &mut Dictionary,
    fills: &mut [&mut dyn ryo_table::TableFill],
) -> Result<(), ryo_execute::FileRefusal> {
    use ryo_execute::ProjectTables;
    let point = "cross_file.population.file_tables".into();
    let before = kit.enters(point);
    let in_visit = layout.reads_in_visit() == ryo_language::NoteRequest::Wanted;
    let _availability = layout.witness(relations[0], path.into(), file, dictionary, fills[0]);
    for _ in 0..2 {
        let read = visit_layout(layout, file, path, observer, notes, ryo_execute::FileLanguage::Unclaimed,
                                relations, dictionary, fills)?;
        assert_eq!(usize::from(read.visit_projects), usize::from(in_visit));
    }
    assert_eq!(kit.enters(point), before + 2);
    Ok(())
}

/// Finalize a seeded shard after the sink's mapper expires (frontier.rs:304-406,449).
fn receive_contract<'t, S: Tables>(
    service: &impl ryo_cross_file::inbound::use_cases::receive::interface::ReceiveUseCase<S>,
    seed: &ryo_symbols::FrozenDictionary, absent: ryo_execute::AbsentWord,
    vocabularies: &[ryo_cross_file::TransferVocabulary<'_>], buffers: &mut FileBuffers<S>,
    source: ryo_execute::CarrySource<'_>, file: ryo_relations::FileId,
    tables: impl IntoIterator<Item = ryo_execute::CarryTable<'t, S::Table>>,
) -> Result<(), TableError> where S::Table: 't {
    let mut handover = ryo_cross_file::Handover::<S>::new(seed, absent, vocabularies);
    pack_file(&mut handover.file(), buffers, source, file, tables)?;
    service.receive(&mut handover);
    Ok(())
}

/// Check the unbounded policy through its public constructor (ordinary/service.rs:34).
fn fits<I: Instruments>(kit: I, rule: RuleOrdinal) {
    let budget = ryo_cross_file::domain::budget::service::UnboundedBudget::new(kit);
    assert_eq!(budget.check(rule), Ok(BudgetCheck::Fits));
}

/// A registered call retains the original total and each load-qualified binding (batch.rs:660,682,805).
fn call_inputs<'a>(requests: &'a [ryo_cross_file::CrossFileRequest<'a>], bindings: &'a [ryo_execute::ScanBinding],
                   registered_work: ryo_table::Count) -> ryo_cross_file::CrossFileRun<'a> {
    let run = ryo_cross_file::CrossFileRun { requests, bindings, registered_work };
    for req in run.requests {
        for rule in req.rules {
            let mapping = &run.bindings[usize::from(rule.binding.0)];
            assert_eq!(mapping.rule, rule.rule);
            for source in &mapping.hosted {
                assert!(usize::from(source.supplier) < req.hosted.len());
            }
        }
    }
    run
}

/// Consume actual budget failure by variant, preserving the owner's reason (ordinary/service.rs:34).
fn guard<S: Tables>(budget: &impl RuleBudget, rule: RuleOrdinal) -> Result<Option<RuleAnswer<S>>, ryo_cross_file::CrossFileError> {
    Ok(match budget.check(rule).map_err(ryo_cross_file::CrossFileError::MemoryRead)? {
        BudgetCheck::Fits => None,
        BudgetCheck::Exceeds => Some(RuleAnswer::Refused(ryo_execute::FileRefusal::OverBudget)),
    })
}

/// The coordinator collects on a closed miss using its own measuring kit (batch.rs:702-751).
fn closed_miss<S: Tables>(
    service: &impl CrossFileUseCase<Store = S>, run: ryo_cross_file::CrossFileRun<'_>,
    handovers: ryo_cross_file::Handovers<S>, kit: &PointLog,
) -> Result<Vec<ryo_language::ProjectDependency>, ryo_cross_file::CrossFileError> {
    let point = "cross_file.population.provider".into();
    let before = kit.enters(point);
    let mut retained = ryo_cross_file::ClosedPopulations::new();
    let answers = service.cross_file(run, handovers, &mut retained)?;
    assert!(kit.enters(point) > before);
    Ok(answers.dependencies.into_iter().flat_map(|dependencies| dependencies.consulted).collect())
}


/// The project layout routes each selected ordinal by its own relation set (project.rs:52-119).
fn population_contract<S: Tables, I: Instruments>(
    service: &impl ProjectPopulationUseCase<S, I>, programs: &ryo_programs::Programs,
    selected: [RuleOrdinal; 2], inputs: ProjectInputs<'_>,
) {
    let layout = service.project_population(programs, &selected, inputs);
    assert_eq!(layout.per_file(selected[0]), ryo_cross_file::ProjectReach::PerFile);
    assert_eq!(layout.per_file(selected[1]), ryo_cross_file::ProjectReach::WholeProject);
}

/// The two counters this Ryo operation reports.
fn row_counts(input: instrumentation::CountAmount, output: instrumentation::CountAmount) -> [instrumentation::MeasurementCount; 2] {
    use instrumentation::count_literal;
    [
        instrumentation::MeasurementCount { name: count_literal(b"rows_in"), value: input },
        instrumentation::MeasurementCount { name: count_literal(b"rows_out"), value: output },
    ]
}

/// Contract for the cross-file memo in check_session/replay/readers.rs:280–295.
/// Production repeat admission applies this charge to input populations and project tables alike.
mod repeat_retention {
    use ryo_table::{CellKind, CellWord, ColumnNumber, Count, RowCount, RowNumber, StoredRead, Tables};

    fn charge(reader: &impl StoredRead) -> usize {
        usize::from(reader.rows()).saturating_mul(usize::from(reader.width()).max(1))
    }

    fn population_charge<S: Tables>(store: &S, table: &S::Table) -> usize {
        let reader = store.read(table);
        charge(&reader)
    }

    fn charge_after(
        already_retained: usize,
        input_charges: &[usize],
        project_charges: &[usize],
        answer_rows: usize,
    ) -> Option<usize> {
        let entry = input_charges.iter().chain(project_charges).copied().fold(0_usize, usize::saturating_add);
        let total = already_retained.saturating_add(entry.max(1));
        (entry <= 4096 && total <= 16384 && answer_rows <= 32).then_some(total)
    }

    /// The memo needs only these two dimensions. Any payload access fails the proof.
    struct Dimensions(usize, usize);

    impl StoredRead for Dimensions {
        fn rows(&self) -> RowCount { self.0.into() }
        fn width(&self) -> Count { self.1.into() }
        fn kind(&self, _: ColumnNumber) -> CellKind { unreachable!() }
        fn cell(&self, _: RowNumber, _: ColumnNumber) -> CellWord { unreachable!() }
    }

    #[test]
    fn retention_charge_saturates() {
        assert_eq!(charge(&Dimensions(0, 4)), 0);
        assert_eq!(charge(&Dimensions(7, 0)), 7);
        assert_eq!(charge(&Dimensions(7, 3)), 21);
        assert_eq!(charge(&Dimensions(usize::MAX, 2)), usize::MAX);
        assert_eq!(charge_after(0, &[], &[], 0), Some(1));
        assert_eq!(charge_after(12288, &[charge(&Dimensions(1024, 3))], &[charge(&Dimensions(1024, 0))], 32), Some(16384));
        assert_eq!(charge_after(0, &[4096], &[1], 32), None);
        assert_eq!(charge_after(12289, &[4096], &[], 32), None);
        assert_eq!(charge_after(0, &[], &[], 33), None);
        assert_eq!(charge_after(0, &[usize::MAX], &[1], 0), None);
    }
}
