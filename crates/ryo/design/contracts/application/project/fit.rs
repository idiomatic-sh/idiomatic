// Source references without another revision refer to 2a207464c, crates/ryo/crates/executor/src.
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
use ryo_symbols::{Dictionary, TextBytes, TextId};
use ryo_table::{CellWord, StoreFactory, TableError, TableRead, Tables, WorkerShare};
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
    fn locate_row(
        &self, coordinates: &mut HashMap<ryo_relations::FileId, E::Locate>,
        files: &[RequestFile<'_>], subject: Option<ryo_relations::FileId>,
        spans_in_key_then_subject_order: &[(&str, ryo_table::ByteSpan)],
    ) -> Result<ryo_execute::AnswerPlace, ryo_execute::FileRefusal> {
        let version = files.iter().find_map(|slot| match slot {
            RequestFile::Read { file, version, .. } if Some(*file) == subject => Some((*file, version)),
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
fn shards<G>(
    scheduler: Arc<dyn ryo_scheduler::SchedulerPort>,
    workers: ryo_scheduler::WorkerCount,
    groups: &[G], work: usize,
) -> (ryo_cross_file::domain::spread::service::SpreadService<ryo_measure::InstrumentsOff>, Vec<Vec<&G>>) {
    let spread = ryo_cross_file::domain::spread::service::SpreadService::new(
        scheduler,
        worker_count(workers),
        ryo_measure::InstrumentsOff::new(),
    );
    let parallel = u32::from(workers) > 1 && groups.len() > 1 && work >= 128;
    let count = if groups.is_empty() { 0 } else if parallel { (u32::from(workers) as usize).min(groups.len()) } else { 1 };
    let split = (0..count).map(|shard| groups.iter().skip(shard).step_by(count).collect()).collect();
    (spread, split)
}

/// Selected ordinals define the owned layout at batch.rs:293-295; no port borrow escapes.
fn read_and_keep<S: Tables>(
    population: &dyn ProjectPopulationUseCase<S>,
    programs: &ryo_programs::Programs,
    selected: &[RuleOrdinal],
    inputs: ProjectInputs<'_>,
) -> ProjectPopulation<S::Packed> {
    population.project_population(programs, selected, inputs)
}

/// Layout ownership (batch.rs:294): the population has no lifetime, so it erases into a `'static` value.
fn population_is_owned<K: TableRead + Send + Sync + 'static>(p: ProjectPopulation<K>) -> Box<dyn std::any::Any + Send + Sync> {
    Box::new(p)
}

/// Pack in the actual shard mapper's numbering; end its borrow before delivering the block (frontier.rs:304-405).
fn pack_file<S: Tables>(
    sink: &mut ryo_cross_file::FileHandover<'_, S>, buffers: &mut FileBuffers<S>, table: &S::Table,
    source: ryo_execute::CarrySource<'_>, origin: CellWord, columns: &[ryo_table::ColumnNumber],
    file: ryo_relations::FileId, block: CarriedBlock,
) -> Result<(), TableError> {
    use ryo_execute::CrossFileSink;
    let packed = buffers.pack(table, origin, columns, &mut sink.numbers(source))?;
    sink.rows(file, block, packed);
    Ok(())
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
    writer: &mut dyn ryo_relations::RowWriter,
) -> Result<ryo_language::ProjectAnswer, ryo_execute::FileRefusal> {
    if let ProjectRoot::Refused(text) = &inputs.root_check {
        return Err(ryo_execute::FileRefusal::Project(ryo_execute::ProjectRefusal(text.0.clone())));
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
    language
        .project(&request, &mut symbols, writer)
        .map_err(|fault| ryo_execute::FileRefusal::Project(ryo_execute::ProjectRefusal(fault.to_string().into())))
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
            cause: ryo_execute::PartialCause(
                "project phase diagnostic emit: named producer is incomplete: every source partition was explicitly skipped".into()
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
fn closed_place<L: Locate>(
    location: Option<(&mut L, &[u8])>, candidates: &[(&str, ryo_table::ByteSpan)],
) -> Result<ryo_execute::AnswerPlace, ryo_execute::FileRefusal> {
    for (column, span) in candidates {
        if span.start > span.end {
            return Err(ryo_execute::FileRefusal::Answer(ryo_language::ToolMessage(
                format!("location column {column} has a reversed byte range").into()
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
fn publish_answer<S: Tables>(
    buffers: &mut FileBuffers<S>, node: PlanNodeId, prepared: &S::Prepared, words: &ryo_execute::AnswerWords,
    rule: &ryo_cross_file::ClosedRule, mut emit: ryo_execute::AnswerEmit<'_>, dictionary: &Dictionary,
    paths: &[ryo_language::SourcePath<'_>], partial: Vec<PartialRead>,
    place: impl FnMut(ryo_table::RowNumber) -> Result<ryo_execute::AnswerPlace, ryo_execute::FileRefusal>,
) -> Result<RuleAnswer<S>, ryo_execute::FileRefusal> {
    let ryo_operators::NodeTable::Materialized(table) = buffers.table(node) else {
        return Ok(RuleAnswer::Empty { partial });
    };
    emit.rows = rule.rows;
    let rows = ryo_execute::AnswerTable { table: &table, prepared }
        .publish(words, buffers, emit, dictionary, paths, place)?;
    Ok(RuleAnswer::Rows { rows, words: words.clone(), partial })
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
            let prepared = buffers.prepare(shape);
            let pieces: Vec<&S::Packed> = blocks.iter().collect();
            let table = buffers.population(&prepared, &pieces).map_err(|e|
                ryo_operators::OperatorFault::Fill(ryo_operators::FillMessage(e.to_string().into())))?;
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
    paths: Vec<Arc<[u8]>>,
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
            Some(path) => TextBytes::from(path.as_ref()),
            None => TextBytes::from(&[][..]),
        }
    }
    fn capture_path(&self, file: CellWord) -> Result<ryo_operators::CapturePath, ryo_operators::OperatorFault> {
        usize::try_from(u64::from(file)).ok().and_then(|n| self.paths.get(n)).cloned()
            .map(ryo_operators::CapturePath::new).ok_or(ryo_operators::OperatorFault::UnboundCaptureFile)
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
    fn render(&mut self, _: ryo_operators::RenderRequest<'_>) -> Result<ryo_operators::RenderOutcome, ryo_operators::OperatorFault> {
        Ok(ryo_operators::RenderOutcome::Unsupported(0u8.into()))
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
    carried: &[PlanNodeId], missing: &[(ryo_relations::RelationName, ryo_execute::IncompleteScope)],
    inputs: &mut MovedPhaseInputs<S>,
    resources: &mut MovedPhaseResources,
) -> Result<(), ryo_operators::OperatorFault> {
    let mut buffers = FileBuffers::open(stores, share);
    let node = PlanNodeId::from(u32::try_from(usize::from(programs.emit(rule).step)).map_err(|_| ryo_operators::OperatorFault::MissingInput)?);
    let mut incomplete = Vec::new();
    for base in programs.bases(rule) {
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
    buffers.protect(carried);
    let answered = ryo_execute::restrict_uncertain(run, programs.plan(rule), node, &incomplete, &mut buffers, inputs, resources)
        .and_then(|()| run.run(programs.plan(rule), node, &mut buffers, inputs, resources));
    buffers.request_ended();
    answered
}

/// Each program supplies its own plan and host requirements (batch.rs:782-783).
fn own_plan(p: &ryo_programs::Programs, o: RuleOrdinal) -> usize {
    p.plan(o).demands().len() + p.hosted(o).len()
}

/// Release request-owned state after publication (batch.rs:857).
fn ended<S: Tables>(b: &mut FileBuffers<S>) {
    b.request_ended()
}

/// Closed inputs expose their kind and field words (finish/session.rs:235).
fn words<S: Tables, P: PlanInputs<S>>(p: &P) -> usize {
    p.kind_words().len() + match p.field_words() {
        ryo_operators::FieldWords::Fixed(w) | ryo_operators::FieldWords::File(w) => w.len(),
    }
}

/// Bind provider pieces to the prepared shape (finish/population.rs:403-428).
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
fn absent<'a>(s: ryo_corpus::PathStat, file: ryo_relations::FileId, path: &'a str) -> Result<RequestFile<'a>, Option<u64>> {
    match s {
        ryo_corpus::PathStat::Missing => Ok(RequestFile::Absent { file, path: path.into() }),
        ryo_corpus::PathStat::NotAFile(size) => Err(Some(u64::from(size))),
        ryo_corpus::PathStat::Found(_) => Err(None),
    }
}

/// Lint's resident-memory budget as an implementer of this crate's `RuleBudget` writes it: a shared reading behind a
/// lock (mirrors `within(memory.resident_bytes()?, run.budget, ..)` @f4ae3bd802:crates/ryo/crates/core/src/application/cross_file/ordinary/service.rs:34).
struct ResidentBudget {
    /// The latest resident reading, shared with the edge that samples it.
    resident: Arc<Mutex<Result<u64, ryo_language::ToolMessage>>>,
    /// The bytes a rule may start under.
    limit: u64,
}

impl RuleBudget for ResidentBudget {
    fn check(&self, _rule: RuleOrdinal) -> Result<BudgetCheck, ryo_language::ToolMessage> {
        let resident = self.resident.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()?;
        Ok(if resident <= self.limit { BudgetCheck::Fits } else { BudgetCheck::Exceeds })
    }
}

/// Delegate shared identity, schema and piece-owner comparisons and cost to the owning store (population.rs:430-446).
fn compare<S: Tables>(buffers: &FileBuffers<S>, a: &S::Table, b: &S::Table) -> (ryo_table::PopulationEquality, ryo_table::Count) {
    (buffers.same_rows(a, b), buffers.cells(a))
}

/// Observe exactly the paths requested by this provider (project.rs:220-233).
fn observations(entries: ryo_language::ProjectEntries, bridge: &dyn ryo_language::FileProject) -> ryo_language::ObservedEntries {
    ryo_language::ObservedEntries::new(entries.0.into_iter().map(|path| {
        let state = bridge.entry(std::path::Path::new(&*path.0));
        ryo_language::EntryObservation { path, state }
    }).collect())
}

/// The selected reader asks for entries using this scan's notes before reading rows (project.rs:217-233).
fn visit(reader: &dyn ryo_language::ProjectEngine, request: &ryo_language::ProjectRequest,
         path: &FilePath, bridge: &dyn ryo_language::FileProject, notes: &ryo_language::Bytes,
         symbols: &mut ryo_language::Symbols, writer: &mut impl ryo_relations::RowWriter)
    -> Result<ryo_language::Resolved, ryo_execute::FileRefusal> {
    let index = not_in_inventory(&request.files, path)?;
    let file = ryo_relations::FileId::from(u32::try_from(index).map_err(|_| ryo_execute::FileRefusal::IncompleteFill)?);
    let mut entries = ryo_language::ProjectEntries(Vec::new());
    reader.file_entries(request, file, notes, &mut entries);
    let mut rows = ryo_language::ProjectFileRows::new();
    let answer = reader.file_rows(request, file, notes, &observations(entries, bridge), symbols, &mut rows)
        .map_err(|e| ryo_execute::FileRefusal::Project(ryo_execute::ProjectRefusal(e.to_string().into())))?;
    rows.drain_into(writer);
    Ok(answer)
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
fn fill_host(hosts: &[&dyn ryo_execute::HostTables], source: &ryo_execute::HostSource, symbols: &mut Dictionary,
             writer: &mut dyn ryo_table::TableFill) -> Result<(), ryo_execute::FileRefusal> {
    hosts[usize::from(source.supplier)].fill(source.table, symbols, writer)
}

/// A stable capture subject survives interning through this job's dictionary (finish/capture.rs:181-205).
fn capture(resources: &mut impl Resources, file: CellWord) -> Result<TextId, ryo_operators::OperatorFault> {
    use ryo_symbols::Intern;
    let path = resources.capture_path(file)?;
    Ok(resources.symbols().intern(path.bytes()))
}

/// Observe the actual scan through the owned population's ProjectTables impl (project.rs:217-233).
fn visit_layout<K: TableRead + Send + Sync + 'static>(
    layout: &ProjectPopulation<K>, file: ryo_relations::FileId, path: &str,
    observer: &dyn ryo_language::FileProject, notes: &ryo_language::Bytes, lang: ryo_execute::FileLanguage,
    relations: &[ryo_relations::Relation], dictionary: &mut Dictionary, fills: &mut [&mut dyn ryo_table::TableFill],
) -> Result<ryo_execute::ProjectFileRead, ryo_execute::FileRefusal> {
    use ryo_execute::ProjectTables;
    layout.file_tables(file, ryo_language::SourcePath::from(path), observer, notes, lang, relations, dictionary, fills)
}

/// Constructors for the real execute fixture calls mirror project.rs:217 and frontier.rs:304.
fn contracts<S: Tables>(layout: &ProjectPopulation<S::Packed>, shard: &mut ryo_cross_file::Handover<S>, block: S::Packed) {
    use ryo_execute::inbound::use_cases::scan::fixtures::contract::{cross_file_sink_contract, project_tables_contract};
    project_tables_contract(layout);
    cross_file_sink_contract::<S>(&mut shard.file(), block);
}

/// The read error comes from the collection-time corpus probe, even for an inventory-only path (batch.rs:736-745).
fn missing_slots(req: &ryo_cross_file::CrossFileRequest<'_>, missing: &[usize]) -> Vec<ryo_corpus::InputReadFailure> {
    missing.iter().map(|&slot| req.inputs.corpus.missing_contribution(&req.inputs.inventory[slot])).collect()
}

/// Reserved identities are independent of equal ordinary spellings (frontier.rs:374-390).
fn carried_word(
    source: &ryo_execute::CarrySource<'_>, word: CellWord, dest: &mut Dictionary,
    public: &[TextId], absent: Option<TextId>,
) -> Result<CellWord, TableError> {
    use ryo_symbols::{Intern, Lookup};
    let raw = u32::try_from(u64::from(word)).map_err(|_| TableError::UnboundWord { word })?;
    if raw >= u32::from(source.symbols.count()) {
        return Err(TableError::UnboundWord { word });
    }
    let id = TextId::from(raw);
    let mapped = match source.absent {
        ryo_execute::AbsentWord::Known(special) if special == id => absent.ok_or(TableError::MissingPublicNull)?,
        _ => match source.reserved.iter().position(|&special| special == id) {
            Some(index) => *public.get(index).ok_or(TableError::UnboundWord { word })?,
            None => dest.intern(source.symbols.text(id)),
        },
    };
    Ok(u64::from(u32::from(mapped)).into())
}

/// Move a materialized producer handle into the retained node result (finish/session.rs:205-221).
fn seed<S: Tables>(buffers: &mut FileBuffers<S>, node: PlanNodeId, other: PlanNodeId) {
    if let ryo_operators::NodeTable::Materialized(t) = buffers.table(node) {
        buffers.seed(other, t);
    }
}

/// Preserve the cut's declared shape and admitted-subject scope in the logical plan (finish/session.rs:232-247).
fn crossing<'a>(logical: &mut ryo_operators::LogicalProgram, node: PlanNodeId,
                cut: &'a ryo_plan::Crossing) -> &'a ryo_table::Shape {
    let scope = match cut.subject {
        ryo_operators::SubjectScope::AllRows => ryo_operators::SubjectScope::AllRows,
        ryo_operators::SubjectScope::AdmittedBy(column) => ryo_operators::SubjectScope::AdmittedBy(column),
    };
    logical.subject(node, scope);
    &cut.shape
}

/// Fill against the same mutable job dictionary used by Resources (finish/session.rs:225-247).
fn fill_input<S: Tables>(inputs: &mut impl PlanInputs<S>, relation: ryo_operators::RelationInput,
                         demand: &ryo_operators::Demand, buffers: &mut FileBuffers<S>,
                         resources: &mut impl Resources) -> Result<(), ryo_operators::OperatorFault> {
    inputs.fill(relation, demand, buffers, resources.symbols())
}

/// Reuse the request's supplied table address in its plan (finish/session.rs:175-203).
fn supplied(address: ryo_operators::InputNumber) -> ryo_operators::PlanInput<'static> {
    ryo_operators::PlanInput::Supplied(address)
}

/// Keep load-owned coverage and absent identity (closed_workers.rs:25-38, frontier.rs:377).
fn coverage(programs: &ryo_programs::Programs, ordinal: RuleOrdinal,
            slice: ryo_plan::BindingSlice) -> (&ryo_programs::RuleCoverage, TextId) {
    (programs.coverage(ordinal, slice), programs.absent_word())
}

/// The store compares identity, schema and owner before examining cells (population.rs:431-441).
fn same_rows<S: Tables>(store: &S, left: &S::Table, right: &S::Table) -> ryo_table::PopulationEquality {
    store.same_rows(left, right)
}

/// Recorded points include every entered stage of finish_projects (batch.rs:675-885).
fn points(kit: &ryo_measure::RecordingInstruments, expected: &[ryo_measure::PointName]) {
    ryo_measure::reports_every_point(&kit.events(), expected);
}

/// A fixture can name a project path through the contract's constant constructor (project_test.rs).
const NAME: ryo_language::contract::ExpectedText =
    ryo_language::contract::name(ryo_language::contract::ExpectedName::literal(b"name"));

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
    (req.request, rule.binding, req.programs.plan(rule.rule), rule.rows)
}

/// The source slot has distinct row, empty, rejected and refused states (closed_workers.rs:102-121).
enum FrontierRecord<'a> {
    Rows(Vec<CarriedInput>, Vec<PartialRead>),
    Empty(Vec<PartialRead>),
    SyntaxRejected,
    Refused(&'a ryo_execute::FileRefusal),
}

/// Keep partials on both productive and empty slots; syntax rejection and refusal take different paths.
fn keep_frontier(cut: CutFrontier<'_>) -> FrontierRecord<'_> {
    match cut {
        CutFrontier::Rows { inputs, partial } => FrontierRecord::Rows(inputs.to_vec(), partial.to_vec()),
        CutFrontier::Empty { partial } => FrontierRecord::Empty(partial.to_vec()),
        CutFrontier::SyntaxRejected => FrontierRecord::SyntaxRejected,
        CutFrontier::Refused(reason) => FrontierRecord::Refused(reason),
    }
}

/// Resolve the selected loads' lowered names to project relations (replay/batch.rs:150-155).
fn layout_relations(programs: &ryo_programs::Programs, selected: &[RuleOrdinal], catalog: &impl ryo_relations::Catalog)
    -> Vec<ryo_relations::Relation> {
    let mut wanted = Vec::new();
    for &ordinal in selected {
        for base in programs.bases(ordinal) {
            if let ryo_relations::RelationLookup::Found(relation) = catalog.relation_named(base.name.0.as_ref().into()) {
                if matches!(catalog.scope_of(relation), ryo_relations::RowScope::Project) && !wanted.contains(&relation) {
                    wanted.push(relation);
                }
            }
        }
    }
    wanted
}

/// Number a referenced file from its borrowed source path in encounter order (frontier.rs:304-405).
fn transfer_file(source: &ryo_execute::CarrySource<'_>, file: CellWord,
                 numbers: &mut HashMap<Box<str>, u32>, paths: &mut Vec<Box<str>>) -> Result<CellWord, TableError> {
    let slot = usize::try_from(u64::from(file)).map_err(|_| TableError::UnboundFile { file })?;
    let path = source.paths.get(slot).ok_or(TableError::UnboundFile { file })?.as_ref();
    if let Some(&number) = numbers.get(path) {
        return Ok(u64::from(number).into());
    }
    let number = u32::try_from(paths.len()).map_err(|_| TableError::UnboundFile { file })?;
    paths.push(path.into());
    numbers.insert(path.into(), number);
    Ok(u64::from(number).into())
}

/// All three closed inventory cases lend the path for the request lookup (batch.rs:736-745).
fn request_path<'a>(file: &'a RequestFile<'_>) -> &'a str {
    match file {
        RequestFile::Read { path, .. } | RequestFile::Absent { path, .. } => path.as_ref(),
        RequestFile::Unread { refused, .. } => refused.path.as_ref(),
    }
}

/// Visit the selected packed pieces and match their local rows (finish/population.rs:490-525).
fn visit_key<S: Tables>(store: &S, table: &S::Table, column: ryo_table::ColumnNumber, key: CellWord,
                        mut visit: impl FnMut(&S::Reader<'_>, ryo_table::RowNumber)) {
    use ryo_table::TableRead;
    for piece in store.pieces(table, column, key) {
        for &row in piece.rows_of(column, key).0 {
            visit(&piece, row);
        }
    }
}
