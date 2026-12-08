// Compile probes of inbound/lint: its listed interface used the way the moved session code uses it, and the listings of
// the crates it consumes pinned at the calls lint makes.
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use ryo_cache::outbound::cache::interface::CachePort;
use ryo_cache::{CacheError, KeptScope};
use ryo_corpus::outbound::corpus::interface::CorpusPort;
use ryo_corpus::{FileVersion, PathStat, RootState};
use ryo_cross_file::{CrossFileRequest, CrossFileRun, ProjectInputs, ProjectPopulation, ProjectRoot, RequestFile};
use ryo_execute::inbound::use_cases::scan::interface::ScanWorkers;
use ryo_execute::{EnabledRules, FileRefusal, HostTables, JobRules, ScanInputs, Selection};
use ryo_language::{
    FilePath, FileProject, ObservedEntryState, ProjectSearchScope, Repository, RootPath, SourcePath, ToolMessage,
};
use ryo_lint::inbound::use_cases::lint::interface::LintUseCase;
use ryo_lint::inbound::use_cases::lint::use_case::{LintEnv, LintUseCaseImpl};
use ryo_lint::inbound::use_cases::rows::interface::RowsUseCase;
use ryo_lint::{
    KeptLookup, KeptRunPort, LintError, LintReport, LintRequest, MemoryBytes, MemoryError, MemoryPort,
    Refusal, RefusalPort, RoundTally, RunError, RunReport, RunRequest, ScopeInputs, SessionReportPort,
};
use ryo_operators::RuleOrdinal;
use ryo_programs::{LoadedRules, Programs};
use ryo_relations::{FileId, HostedRelation};
use ryo_scheduler::SchedulerPort;
use ryo_screen::ScreenRequirements;
use ryo_table::{Tables, WorkerShare};

/// M3.46, session/entry.rs:44-60. Interleave two owned snapshots and publish them in reverse order.
fn interleaved(port: &dyn KeptRunPort, inputs: &ScopeInputs, scopes: [KeptScope; 2])
    -> Result<[KeptLookup; 2], CacheError>
{
    let mut first = port.lookup()?;
    let mut second = port.lookup()?;
    let slot = 0u32.into();
    let hits = [first.scope(slot, inputs), second.scope(slot, inputs)];
    let [a, b] = scopes;
    port.keep(second, &mut |put| put(slot, b.clone()));
    port.keep(first, &mut |put| put(slot, a.clone()));
    Ok(hits)
}

/// P3.5, kept.rs:677. A cold miss defers both file identity and answer encoding until the adapter needs them.
fn cold_port(port: &dyn KeptRunPort, inputs: &ScopeInputs, retained: bool, mut encode: impl FnMut() -> KeptScope)
    -> Result<(), CacheError>
{
    let mut call = port.lookup()?;
    let slot = 0u32.into();
    assert!(matches!(call.scope(slot, inputs), KeptLookup::Missing));
    assert!(matches!(call.file(slot, &mut || panic!("no file records")), KeptLookup::Missing));
    let mut encoded = 0;
    port.keep(call, &mut |put| { encoded += 1; put(slot, encode()); });
    assert_eq!(encoded, usize::from(retained));
    Ok(())
}

/// Ledger L79: a store that cannot be read refuses the request with the store's text, as build 139 refuses every
/// request of the call with `Execution` (mirrors `requests.into_iter().map(|_| Err(execution(reason.clone()))).collect()`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:52).
fn refused_by_store(error: &CacheError) -> LintError {
    LintError::Execution { reason: ryo_lint::Message::from(error.to_string()) }
}

/// The composing edge resolves build identity; the retained record boundary preserves its error.
fn build_identity(read: impl FnOnce() -> Result<ryo_cache::BuildIdentity, CacheError>)
    -> Result<ryo_cache::BuildIdentity, LintError> {
    read().map_err(|error| refused_by_store(&error))
}

/// M3.8, session/entry.rs:4. The session number build 139 gives each linter (mirrors `pub(super) static NEXT_SESSION: AtomicUsize = AtomicUsize::new(0);`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/executor.rs:20).
static NEXT_SESSION: AtomicUsize = AtomicUsize::new(0);

/// What one linter keeps between calls on the owner thread, beside each loaded `Programs` (findings 5 and 6, ledger
/// L45 items 2 to 5 and L85): the loaded rules of each host-declaration set with their requirement cache, and the
/// built populations, owned (mirrors `static SESSIONS: std::cell::RefCell<HashMap<usize, Live>> = Default::default();`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:4).
struct Live<S: Tables> {
    /// The loaded rules of each distinct host-declaration set, each with its screens' requirement cache (L85).
    loaded: HashMap<(Vec<u8>, HostSet), (LoadedRules, ScreenRequirements)>,
    /// The populations built per (root, repository, inventory), kept across calls (L45 item 2, L83).
    populations: HashMap<(RootPath, Repository, Vec<FilePath>, Vec<ryo_relations::Relation>), ProjectPopulation<S::Packed, LocalNoop>>,
}

/// A host-declaration set as the session keys it: each relation's name and its columns' names and kinds, in the
/// call's order (`HostedRelation` itself is compared through these, as build 139's `is_compatible` compares schemas).
#[derive(Clone, PartialEq, Eq, Hash)]
struct HostSet(Vec<(ryo_relations::HostRelationName, Vec<(ryo_relations::HostColumnName, ryo_relations::HostKind)>)>);

impl HostSet {
    /// The key of one request's declarations.
    fn of(hosted: &[HostedRelation]) -> Self {
        Self(
            hosted
                .iter()
                .map(|relation| {
                    let columns = relation.columns.iter().map(|column| (column.name.clone(), column.kind)).collect();
                    (relation.name.clone(), columns)
                })
                .collect(),
        )
    }
}

thread_local! {
    /// The owner thread's sessions, by linter.
    static SESSIONS: RefCell<HashMap<usize, Box<dyn std::any::Any>>> = RefCell::default();
}

/// Finding 5: the session is keyed per use case and released when it drops, through the owner thread (mirrors
/// `drop(Arc::clone(&self.engine().scheduler).on_owner(&mut || close(session)));`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:86).
struct SessionKey {
    /// The pool whose owner thread holds the session.
    scheduler: Arc<dyn SchedulerPort>,
    /// This linter's session number.
    number: usize,
}

impl SessionKey {
    /// Finding 21, executor.rs:20. Takes the next number, as `Linter::new` did.
    fn new(scheduler: Arc<dyn SchedulerPort>) -> Self {
        Self { scheduler, number: NEXT_SESSION.fetch_add(1, Ordering::Relaxed) }
    }
}

impl Drop for SessionKey {
    fn drop(&mut self) {
        let number = self.number;
        let mut close = move || SESSIONS.with(|sessions| drop(sessions.borrow_mut().remove(&number)));
        drop(self.scheduler.on_owner(&mut close));
    }
}

/// Lint's owner-thread probes use inline callbacks so a nested call can re-enter the same mock.
#[derive(Debug)]
struct LocalScheduler;

impl SchedulerPort for LocalScheduler {
    fn run(&self, workers: &mut [Box<dyn FnMut(ryo_scheduler::JobNumber) + Send + '_>],
           count: ryo_scheduler::JobCount) -> Result<(), ryo_scheduler::SchedulerError> {
        for number in 0..u32::from(count) {
            let slot = number as usize % workers.len();
            workers[slot](number.into());
        }
        Ok(())
    }

    fn on_owner(&self, visit: &mut (dyn FnMut() + Send)) -> Result<(), ryo_scheduler::SchedulerError> {
        visit();
        Ok(())
    }
}

/// A job can call the lint entry built with the same local scheduler and collect its ordered answers.
fn nested_job(scheduler: Arc<LocalScheduler>, build: impl FnOnce(Arc<dyn SchedulerPort>) -> Box<dyn LintUseCase>,
              requests: Vec<LintRequest>) {
    let lint = build(scheduler.clone());
    let count = requests.len();
    let mut batch = Some(requests);
    let mut answers = None;
    {
        let job = |_: ryo_scheduler::JobNumber| { answers = Some(lint.lint(batch.take().unwrap())); };
        scheduler.run(&mut [Box::new(job)], 1_u32.into()).unwrap();
    }
    assert_eq!(answers.unwrap().len(), count);
}

/// Finding 5 (the compiler's half): `LintUseCaseImpl` carries the `LintEnv` bound so its `Drop` can be written, and
/// an edge drops it like any value (mirrors `impl Drop for Linter {`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:82).
fn closes<E: LintEnv>(used: LintUseCaseImpl<E>) {
    let key = SessionKey::new(Arc::new(LocalScheduler));
    let number = key.number;
    let scheduler = Arc::clone(&key.scheduler);
    let mut insert = || SESSIONS.with(|s| { s.borrow_mut().insert(number, Box::new(())); });
    scheduler.on_owner(&mut insert).expect("fixture owner is active");
    drop(used);
    drop(key);
    let mut verify = || SESSIONS.with(|s| assert!(!s.borrow().contains_key(&number)));
    scheduler.on_owner(&mut verify).expect("fixture owner is active");
}

/// Finding 6 and ledger L85: the session keeps a `ScreenRequirements` beside each loaded `Programs` and hands it in
/// `ScanLoad.requirements` (mirrors `pub requirements: std::sync::Mutex<Vec<(Option<usize>, std::sync::Arc<Requirements>)>>,`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:65).
fn inputs_of<'p>(
    loads: &'p [ryo_execute::ScanLoad<'p>], bindings: &'p [ryo_execute::ScanBinding],
    targets: &'p [ryo_execute::ScanTarget<'p>], paths: &'p [SourcePath<'p>],
    languages: &'p [ryo_execute::ScanLanguage<'p>], hosted: &'p [&'p dyn HostTables],
) -> ScanInputs<'p> {
    ScanInputs { loads, bindings, targets, paths, languages, hosted }
}

/// M3.7, replay/batch.rs:265-273. Each independently numbered load retains precisely its own requirement cache.
fn scan_load(pair: &(LoadedRules, ScreenRequirements)) -> ryo_execute::ScanLoad<'_> {
    ryo_execute::ScanLoad { programs: &pair.0.programs, requirements: &pair.1 }
}

/// Finding 8 and the test `hosted_union_by_name`: one load per distinct host-declaration set of the call, each kept
/// with its own requirement cache (mirrors `let class = match self.admissions.get(&schema_key) {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:266).
fn load_per_set<'s, S: Tables>(
    live: &'s mut Live<S>,
    rule_identity: Vec<u8>,
    set: &[HostedRelation],
    load: impl FnOnce(&[HostedRelation]) -> LoadedRules,
) -> &'s (LoadedRules, ScreenRequirements) {
    live.loaded.entry((rule_identity, HostSet::of(set))).or_insert_with(|| (load(set), ScreenRequirements::default()))
}

/// Finding 6, ledger L45 item 2 and L83: a population the per-file route built is an owned value the session keeps
/// across calls (mirrors `if built(project, &state.populations) { continue; }`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:498).
fn keep_population<S: Tables>(live: &mut Live<S>, key: (RootPath, Repository, Vec<FilePath>, Vec<ryo_relations::Relation>), built: ProjectPopulation<S::Packed, LocalNoop>) {
    drop(live.populations.insert(key, built));
}

/// Finding 2 and ledger L24 (Proof line): lint dedupes a file's rules by the host relations each rule's load-time plan
/// names. This witnesses metadata access; evaluation multiplicity is counted in tests.tsv (mirrors `let referenced = program.bases.iter().any(|name| name == &host.name);`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:253).
fn r(p: &Programs, o: RuleOrdinal) -> usize {
    p.plan(o).demands().len() + p.hosted(o).len()
}

/// Ledgers L46 and L84: open takes only the qualified bindings selected by a homogeneous job (mirrors `let mut needed = vec![false; program_of.len()];`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:898).
fn open_job<'s, 'p, W: ScanWorkers>(w: &W, shared: &'s W::Shared<'p>, share: WorkerShare, rules: &'s [ryo_execute::BindingPlace]) {
    drop(w.open(shared, share, JobRules(rules)));
}

/// Ledger L46 (Proof line): each file's enabled rules carry the call's number of its distinct selection (mirrors
/// `let mut seen_selections = rustc_hash::FxHashSet::default();` @2a207464c:crates/ryo/crates/executor/src/check_session.rs:899).
fn n(e: &EnabledRules<'_>) -> Selection {
    e.selection
}

/// Ledger L84: a project read failure is printed with its own text; a job is one language's files (mirrors
/// `let readers = languages.iter().map(Some).chain([None]);` @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:599).
fn project_refusal(refusal: &FileRefusal) -> Result<ryo_lint::Message, &FileRefusal> {
    match refusal {
        FileRefusal::Project(text) => Ok(ryo_lint::Message::from(text.as_ref().to_owned())),
        other => Err(other),
    }
}

/// Finding 1 and ledger L44: the versions of the files a request with cross-file rules lists are held past the jobs and
/// lent to the cross-file request. This witnesses the borrow; the one-edit fixture counts reads and releases (mirrors `/// One epoch's reader scratch. Only the bytes a pending closed reader still needs`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:841).
fn read_files<'r>(held: &'r [(FileId, String, FileVersion)]) -> Vec<RequestFile<'r>> {
    held.iter().map(|(file, path, version)| RequestFile::Read { file: *file, path: SourcePath::from(path.as_ref()), version }).collect()
}

/// Ledger L80 (C1): the walk's bridge answers a given path first, then asks the corpus (mirrors
/// `if self.supplied.range(prefix.clone()..).next().is_some_and(|p| p.starts_with(&prefix)) {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:642).
struct WalkBridge<'c, C: CorpusPort> {
    /// The request's corpus value.
    corpus: &'c C,
    /// The paths given beside the disk, sorted.
    supplied: std::collections::BTreeSet<String>,
    /// The request's search scope.
    scope: ProjectSearchScope,
}

impl<C: CorpusPort> FileProject for WalkBridge<'_, C> {
    fn entry(&self, path: &Path) -> ObservedEntryState {
        let Some(text) = path.to_str() else { return self.corpus.observe_entry(path) };
        if self.supplied.contains(text) {
            return ObservedEntryState::File;
        }
        let prefix = format!("{text}/");
        if self.supplied.range(prefix.clone()..).next().is_some_and(|given| given.starts_with(&prefix)) {
            return ObservedEntryState::Directory;
        }
        self.corpus.observe_entry(path)
    }
    fn entries(&self, paths: &[FilePath]) -> ryo_language::ObservedEntries {
        ryo_language::ObservedEntries::new(paths.iter().map(|path| ryo_language::EntryObservation {
            path: path.clone(), state: self.entry(Path::new(path.as_ref())),
        }).collect())
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

/// Ledger L80 (C1): the collection's bridge asks the corpus alone (mirrors
/// `EntryObservation { state: env.physical(Path::new(path.0.as_ref())), path }`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:472).
struct CollectionBridge<'c, C: CorpusPort> {
    /// The request's corpus value.
    corpus: &'c C,
    /// The request's search scope.
    scope: ProjectSearchScope,
}

impl<C: CorpusPort> FileProject for CollectionBridge<'_, C> {
    fn entry(&self, path: &Path) -> ObservedEntryState {
        self.corpus.observe_entry(path)
    }
    fn entries(&self, paths: &[FilePath]) -> ryo_language::ObservedEntries {
        ryo_language::ObservedEntries::new(paths.iter().map(|path| ryo_language::EntryObservation {
            path: path.clone(), state: self.entry(Path::new(path.as_ref())),
        }).collect())
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

/// PM ruling R3 and ledger L80 (C2): lint asks the corpus for its root before the run and hands build 139's refusal
/// text to project (mirrors `.map_err(|e| format!("unavailable project root {root}: {e}"))?;`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:415).
fn root_check(corpus: &dyn CorpusPort, root: &RootPath) -> ProjectRoot {
    match corpus.root() {
        RootState::Usable => ProjectRoot::Usable,
        RootState::NotADirectory => {
            ProjectRoot::Refused(ToolMessage::from(format!("project root is not a directory: {}", root.as_ref())))
        }
        RootState::Unavailable(reason) => {
            ProjectRoot::Refused(ToolMessage::from(format!("unavailable project root {}: {}", root.as_ref(), reason.as_ref())))
        }
    }
}

/// Ledger L50 (Proof line, with C3): only `Missing` makes a listed file absent; a non-file is present (mirrors
/// `.is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound),`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:34).
fn m(s: PathStat) -> bool {
    matches!(s, PathStat::NotAFile(_))
}

/// Ledger L50 and L37: the absent file the cross-file request names (mirrors
/// `Some(&id) => schedule.sources[id].is_absent(),` @2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:32).
fn absent<'r>(file: FileId, path: &'r str, stat: &PathStat) -> Vec<RequestFile<'r>> {
    match stat {
        PathStat::Missing => vec![RequestFile::Absent { file, path: SourcePath::from(path.as_ref()) }],
        PathStat::Found(_) | PathStat::NotAFile(_) => Vec::new(),
    }
}

/// Ledgers L83 and L37: lint builds each cross-file request with its project inputs with its own qualified
/// `Programs` (mirrors `.map_err(|e| format!("unavailable project root {root}: {e}"))?;`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:415).
fn cross_file_run<'r>(
    programs: &'r Programs, request: ryo_execute::RequestPlace, inputs: ProjectInputs<'r>,
    rules: &'r [ryo_cross_file::ClosedRule], files: &'r [RequestFile<'r>], inventory_files: &'r [RequestFile<'r>],
    hosted: &'r [&'r dyn HostTables],
) -> CrossFileRequest<'r> {
    CrossFileRequest { programs, request, inputs, rules, files, inventory_files, hosted }
}

/// M2.70 and M3.7, replay/batch.rs:552. Distinct loads share a closed call through qualified requests.
fn run_of<'r>(requests: &'r [CrossFileRequest<'r>], bindings: &'r [ryo_execute::ScanBinding], total_work: usize) -> CrossFileRun<'r> {
    CrossFileRun { requests, bindings, registered_work: total_work.into() }
}

/// Ledger L54: `RunError` prints and boxes as an error (mirrors `#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/errors.rs:6).
fn run_error_boxes(e: RunError) -> Box<dyn std::error::Error + Send + Sync> {
    Box::new(e)
}

/// Ledger L28 (Proof line): `LintError::Rule` prints "rule `{id}`: {error}" over the refusal's own text (mirrors
/// `LintError::Rule { id, error } => among(RunError::Query { reason: error.to_string() }, id.as_ref(), several),`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/schemas.rs:50).
fn d(id: ryo_plan::RuleId, error: ryo_ryoql::RefusedQuery) -> String {
    LintError::Rule { id, error }.to_string()
}

/// Ledger L72 (Proof line): the closed route's inventory fallback reads whether a host table the rule reads has a
/// `File` column (mirrors `(!class.file_cells && (!req.files.is_empty() || !class.file_inventory)).then(|| {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:319).
fn a(x: &ryo_programs::Admission) -> ryo_programs::HostFiles {
    x.file_cells
}

/// Finding 27: a refused pack uses the diagnostic port, retaining the original text for an unspanned refusal (mirrors
/// `return Err(reasons.join("\n").into());` @2a207464c:crates/ryo/crates/executor/src/lower.rs:216).
fn unplanned(id: ryo_plan::RuleId, error: &ryo_plan::PlanError, query: ryo_ryoql::RyoQlQuery,
             hosted: &[HostedRelation], port: &dyn RefusalPort) -> LintError {
    match port.refusal(query, hosted) {
        Refusal::Spanned(error) => LintError::Rule { id, error },
        Refusal::Unspanned => LintError::Unrunnable { id, reason: ryo_lint::Message::from(error.to_string()) },
    }
}

/// Ledger L76 (Proof line): the bind hands each rule its given bases (mirrors
/// `let mut given = Aliases::with_capacity(b.hosted.len());` @2a207464c:crates/ryo/crates/executor/src/check_session/shared.rs:18).
fn w(rules: &[ryo_plan::WorkerRule]) -> usize {
    rules.iter().map(|rule| rule.given.len()).sum()
}

/// Ledger L81 (Proof line): the render refusal keeps its reason wherever lint prints it (mirrors
/// `l::RenderOutcome::Unsupported(reason) => Err(format!("unresolved render in {context}: {}", reason.0)),`
/// @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:484).
fn render(o: &ryo_operators::run::types::RenderOutcome) -> Vec<u8> {
    match o {
        ryo_operators::run::types::RenderOutcome::Unsupported(reason) => vec![u8::from(*reason)],
        _ => Vec::new(),
    }
}

/// Replay the injected spread in job order with the worker operation supplied by lint.
struct LocalSpread;

impl ryo_scheduler::inbound::use_cases::spread::interface::SpreadUseCase for LocalSpread {
    fn spread<J: Send, T: Send>(&self, jobs: Vec<J>, visit: impl Fn(J) -> T + Sync)
        -> ryo_scheduler::Spread<T> {
        ryo_scheduler::Spread { values: jobs.into_iter().map(visit).collect() }
    }
}

/// Ledger L85 (Proof line `r` of requests/screen.md R-SCR-1; mirrors
/// `pub fn requirements(&self, reader: Option<usize>, make: impl FnOnce() -> Requirements) -> (std::sync::Arc<Requirements>, bool) {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:134).
fn screens(
    p: &impl ryo_screen::inbound::use_cases::prepare_screens::interface::PrepareScreensUseCase,
    q: &Programs,
    k: &ScreenRequirements,
    b: &ryo_programs::BoundPrograms,
    selected: &[RuleOrdinal],
    words: &mut impl ryo_symbols::Intern,
) -> ryo_screen::Screens {
    p.prepare_screens(q, k, b, selected, ryo_screen::ScreenTarget::Unclaimed, words)
}

/// Finding 21: this external fixture proves only that the listed port can emit build 139's event, so the crate depends on `tracing` (mirrors
/// `tracing::event!(name: "run", target: "ryo::node_counters", tracing::Level::INFO, runs = runs, nodes = nodes);`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:405).
struct NodeCountersEvent {
    /// The rounds reported so far, as a recording adapter counts them.
    rounds: AtomicUsize,
}

impl SessionReportPort for NodeCountersEvent {
    fn round(&self, tally: &RoundTally) {
        let _ = self.rounds.fetch_add(1, Ordering::Relaxed);
        let (runs, nodes) = (usize::from(tally.step_runs), usize::from(tally.nodes_made));
        tracing::event!(name: "run", target: "ryo::node_counters", tracing::Level::INFO, runs = runs, nodes = nodes);
    }
}

/// The ports another crate implements, in safe Rust: the edges' refusal port over their validate use case, which
/// remembers each refused text it was asked about (mirrors
/// `match validate(linked, ValidateRequest { query, hosted, observations: Vec::new() }) {`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:200).
struct RecordingRefusal {
    /// The queries asked about, in order.
    asked: Mutex<Vec<ryo_ryoql::RyoQlQuery>>,
}

impl RefusalPort for RecordingRefusal {
    fn refusal(&self, query: ryo_ryoql::RyoQlQuery, _hosted: &[HostedRelation]) -> Refusal {
        self.asked.lock().unwrap_or_else(PoisonError::into_inner).push(query);
        Refusal::Unspanned
    }
}

/// Main's memory fake, restored: a budget and a resident reading behind a lock (mirrors build 139's read of it,
/// `.map_err(|error| LintError::Io { what: Port::Corpus, reason: format!("memory: {error}") })?`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/rows.rs:36).
struct MemoryFake {
    /// What `budget` answers.
    budget: MemoryBytes,
    /// What `resident_bytes` answers, set by the test between calls.
    resident: Mutex<MemoryBytes>,
}

impl MemoryPort for MemoryFake {
    fn budget(&self) -> Result<MemoryBytes, MemoryError> {
        Ok(self.budget)
    }
    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        Ok(*self.resident.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// The SDK's measured wrapper implements `LintUseCase` around the composed one (ledger L49), and an edge holds both
/// use cases boxed across threads (mirrors `pub fn lint(&self, requests: Vec<LintRequest>) -> Vec<Result<LintReport, LintError>> {`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:31).
struct Measured<U: LintUseCase> {
    /// The composed use case.
    inner: U,
    /// Calls so far.
    calls: AtomicUsize,
}

impl<U: LintUseCase> LintUseCase for Measured<U> {
    fn lint(&self, requests: Vec<LintRequest>) -> Vec<Result<LintReport, LintError>> {
        let _ = self.calls.fetch_add(1, Ordering::Relaxed);
        self.inner.lint(requests)
    }
}

/// Finding 7: `rows` answers one result for the whole `query run`; a refused query refuses the run (mirrors
/// `headings.push(super::schemas::headings(&query).map_err(|error| super::schemas::among(error, &id, several))?);`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/entry.rs:34).
fn rows_refused(rows: &dyn RowsUseCase, request: RunRequest) -> Result<RunReport, RunError> {
    rows.rows(request)
}

/// The edges hold both use cases boxed and share them across threads (mirrors
/// `match Arc::clone(&engine.scheduler).on_owner(&mut job) {` @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:62).
fn boxed(lint: Box<dyn LintUseCase>, rows: Box<dyn RowsUseCase>) -> Arc<dyn Send + Sync> {
    Arc::new((lint, rows))
}

/// Findings 5 and 6: the session is taken out of the owner thread's map by number for the call (mirrors
/// `let mut session = SESSIONS.with(|sessions| sessions.borrow_mut().remove(&id)).unwrap_or_default();`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:46).
fn session_map<S: Tables + 'static>(number: usize) -> bool {
    SESSIONS.with(|sessions| {
        let mut sessions = sessions.borrow_mut();
        let live = sessions
            .entry(number)
            .or_insert_with(|| Box::new(Live::<S> { loaded: HashMap::new(), populations: HashMap::new() }));
        live.downcast_mut::<Live<S>>().is_some()
    })
}

/// M3.52, replay/batch.rs:205-238. Only missing groups enter the envelope and results retain group order.
fn load_groups<'p>(load: &dyn ryo_lint::LoadPort, groups: Vec<ryo_programs::LoadRequest<'p>>) -> Vec<LoadedRules> {
    if groups.is_empty() { return Vec::new(); }
    use ryo_lint::LoadGroups;
    let sets = load.load(LoadGroups { groups: &groups });
    assert_eq!(groups.len(), sets.len());
    sets
}

/// Findings 2/11, query/run/entry.rs:26-44. Short-circuit at the first heading refusal and retain all earlier headings.
fn headings<E: LintEnv>(ports: &ryo_lint::inbound::use_cases::rows::use_case::RowsPorts<E>,
    queries: &[ryo_ryoql::RyoQlQuery]) -> Result<Vec<Vec<ryo_lint::Heading>>, RunError> {
    queries.iter().enumerate().map(|(index, query)| {
        ports.headings.headings(query).map_err(|reason| RunError::Query {
            reason: if queries.len() == 1 { reason } else {
                ryo_lint::Message::from(format!("rule `{}`: {}", index + 1, reason.as_ref()))
            },
        })
    }).collect()
}

/// Findings 10/20, query/run/schemas.rs:56. Both actual errors print and the mapped scheduler error keeps its prefix.
fn printable(lint: &LintError, mem: &MemoryError) -> (String, String) {
    fn message(error: &dyn std::error::Error) -> String { error.to_string() }
    (message(lint), message(mem))
}

/// Findings 16-19, domain/capacity/types.rs:32-39. Copy a budget to both adapters and use named numeric conversions.
fn budget<I: instrumentation::Instruments>(kit: I, budget: ryo_lint::MemoryBudget, limit: usize) -> Result<usize, MemoryError> {
    let rows = ryo_lint::outbound::memory::factory::sysinfo(budget, kit.clone());
    let closed = ryo_lint::outbound::memory::factory::sysinfo(budget, kit.clone());
    let _guard = ryo_lint::outbound::budget::factory::resident_memory(closed, rows.budget()?, kit);
    Ok(usize::from(ryo_lint::RowLimit::from(limit)))
}

/// M2.96-99/102/106, replay.rs:85-115. Retain shared listings, native authority and actual inventory completeness.
fn inventory(paths: Arc<[FilePath]>, inventory: Arc<ryo_language::GivenProjectInventory>, size: ryo_corpus::FileSize,
             count: u32, base: &Path) -> (ryo_corpus::CorpusListing, ryo_language::GivenProjectInventory,
             u64, ryo_scheduler::JobCount, ryo_cross_file::RequestNumber, ryo_cross_file::ProjectAuthority<'_>) {
    let workers = ryo_scheduler::WorkerCount::from(count);
    (ryo_corpus::CorpusListing::Listed(Arc::clone(&paths)), inventory.as_ref().clone(), u64::from(size),
     ryo_scheduler::JobCount::from(u32::from(workers)), ryo_execute::RequestPlace::from(count),
     ryo_cross_file::ProjectAuthority::Disk(base))
}

/// M2.107, hosted.rs:91-130. Fill from the selected binding's actual supplier.
fn fill(source: &ryo_execute::HostSource, hosts: &[&dyn HostTables], symbols: &mut ryo_symbols::Dictionary,
        writer: &mut dyn ryo_table::TableFill) -> Result<(), FileRefusal> {
    hosts[usize::from(source.supplier)].fill(source.table, symbols, writer)
}

/// M3.40, session/entry.rs:319-336. Supply the fixture's recorded events and expected points in the specified order.
#[derive(Clone, Default)]
struct LocalInstruments(Arc<std::sync::Mutex<Vec<Event>>>);

#[derive(Clone)]
enum Event {
    Entered(instrumentation::PointName),
    Left(instrumentation::PointName, Vec<instrumentation::MeasurementCount>),
    Outcome(instrumentation::PointName, instrumentation::OutcomeName),
}

impl instrumentation::Instruments for LocalInstruments {
    type Start = instrumentation::PointName;

    fn enter(&self, point: Self::Start) -> Self::Start {
        self.0.lock().unwrap().push(Event::Entered(point));
        point
    }

    fn leave(&self, point: Self::Start, counts: &[instrumentation::MeasurementCount]) {
        self.0.lock().unwrap().push(Event::Left(point, counts.to_vec()));
    }

    fn outcome(&self, point: Self::Start, outcome: instrumentation::OutcomeName) {
        self.0.lock().unwrap().push(Event::Outcome(point, outcome));
    }
}

/// Assert each expected point and outcome using only the locally recorded events.
fn points(kit: &LocalInstruments, expected: &[instrumentation::PointName],
          outcomes: &[(instrumentation::PointName, instrumentation::OutcomeName)]) {
    let events = kit.0.lock().unwrap();
    for point in expected {
        assert!(events.iter().any(|e| matches!(e, Event::Entered(p) if p == point)));
    }
    for (point, outcome) in outcomes {
        assert!(events.iter().any(|e| matches!(e, Event::Outcome(p, o) if p == point && o == outcome)));
    }
}

/// M1.67 and finding 6, kept.rs:353-357. Frame root and distinct module fields separately without copying text.
fn query_fields(query: &ryo_ryoql::RyoQlQuery,
                catalogs: &mut HashMap<ryo_ryoql::CatalogIdentity, ryo_cache::KeptKey>,
                writer: &mut ryo_cache::KeyWriter) {
    writer.field(<&str>::from(query.root_id().text()).as_bytes().into());
    writer.field(<&str>::from(query.root()).as_bytes().into());
    let catalog = query.modules();
    let digest = catalogs.entry(catalog.identity()).or_insert_with(|| {
        let mut modules = ryo_cache::KeyWriter::new();
        for source in catalog.sources() {
            for value in [source.name.text(), source.id.text(), source.text] {
                modules.field(<&str>::from(value).as_bytes().into());
            }
        }
        modules.key()
    });
    writer.field(digest.field());
}

/// M1.39/46/47, replay/batch.rs:319. A load supplies the frontier shape, bound node and selected admission coverage.
fn frontier<'a>(crossing: &'a ryo_plan::Crossing, bound: &ryo_programs::BoundPrograms, binding: ryo_plan::BindingNumber,
                programs: &'a Programs, rule: RuleOrdinal) -> (&'a ryo_table::Shape, u32, &'a ryo_programs::RuleCoverage) {
    let mapped = bound.node(binding, crossing.step);
    (&crossing.shape, u32::from(mapped), programs.coverage(rule, ryo_plan::BindingSlice::Ordinary))
}

/// M1.40/44, session/entry.rs:181-203. Preserve the actual fault and the public blank-rule error text.
fn refused(step: ryo_operators::StepNumber, origin: ryo_ryoql::Attribution, span: ryo_ryoql::QuerySpan, fault: ryo_operators::OperatorFault) -> (String, String) {
    let blank: &dyn std::error::Error = &ryo_plan::RuleIdSchemaError::Blank;
    (ryo_plan::PlanError::Admission { step, origin, span, fault }.to_string(), blank.to_string())
}

/// M1.55, query/run/schemas.rs:25-35. Read the checked query's summary through its owning checker.
fn checked(check: &impl ryo_ryoql::check::interface::Check, query: &ryo_ryoql::CheckedQuery) -> ryo_ryoql::QuerySummary {
    check.summary(query)
}

/// M1.5 and M2.113, session/entry.rs:405. Point and expected-name fixtures can be constructed in static context.
const REGISTER: instrumentation::PointName = instrumentation::point_literal(b"lint.lint.register");
/// Finding 21, replay/batch.rs:252-273. In a fresh session, repeated identities hit and changed rules load.
fn changed_rules<S: Tables>(live: &mut Live<S>, schema: &[HostedRelation], mut loader: impl FnMut() -> LoadedRules) {
    assert!(live.loaded.is_empty());
    let mut calls = 0;
    let mut count_load = |_: &[HostedRelation]| {
        calls += 1;
        loader()
    };
    for identity in [b"first".to_vec(), b"first".to_vec(), b"second".to_vec()] {
        load_per_set(live, identity, schema, &mut count_load);
    }
    assert_eq!(calls, 2);
}

/// Finding 21, replay/batch.rs:494-498. Within one authority and valid proof, distinguish two wanted sets.
fn changed_relations<S: Tables>(live: &mut Live<S>, root: RootPath, wanted: [ryo_relations::Relation; 2],
                                built: [ProjectPopulation<S::Packed, LocalNoop>; 2]) {
    assert_ne!(wanted[0], wanted[1]);
    let keys = wanted.map(|relation| (root.clone(), Repository::Given, Vec::new(), vec![relation]));
    for (key, population) in keys.iter().cloned().zip(built) {
        keep_population(live, key, population);
    }
    assert!(keys.iter().all(|key| live.populations.contains_key(key)));
}

/// M2.48/64/95, replay/batch.rs:552-554. Open typed scratch with a shared prefix and pack once after the final scan.
fn scan_shard<'p, W, R>(scan: &W, receive: &R, shared: &W::Shared<'p>, prefix: &Programs, absent: ryo_execute::AbsentWord,
    vocabularies: &[ryo_cross_file::TransferVocabulary<'_>], share: WorkerShare,
    bindings: &[ryo_execute::BindingPlace], files: Vec<ryo_execute::ScanFile<'_>>,
    answers: &mut ryo_execute::FileAnswers<W::Store>) -> (ryo_cross_file::Handover<W::Store>, Vec<ryo_execute::ScanResult>)
where
    W: ryo_execute::inbound::use_cases::scan::interface::ScanUseCase,
    R: ryo_cross_file::inbound::use_cases::receive::interface::ReceiveUseCase<W::Store>,
{
    let mut scratch = scan.open(shared, share, JobRules(bindings));
    let mut handover = ryo_cross_file::Handover::new(prefix.symbols(), absent, vocabularies);
    let results = files.into_iter().map(|file| scan.scan(file, &mut scratch, answers, &mut handover.file())).collect();
    receive.receive(&mut handover);
    (handover, results)
}

/// Findings 5/34, replay/batch.rs:552. Lend held versions and session populations to the actual closed call.
fn close_groups<C: ryo_cross_file::inbound::use_cases::cross_file::interface::CrossFileUseCase>(
    service: &C, requests: &[CrossFileRequest<'_>], bindings: &[ryo_execute::ScanBinding], total_work: usize, transfers: ryo_cross_file::Handovers<C::Store>,
    populations: &mut ryo_cross_file::ClosedPopulations<<C::Store as ryo_table::PackTables>::Packed>,
) -> Result<ryo_cross_file::CrossFileAnswers<C::Store>, ryo_cross_file::CrossFileError> {
    service.cross_file(run_of(requests, bindings, total_work), transfers, populations)
}

/// Findings 8/21, check_session.rs:518. Alias referring slots to one evaluation of each canonical source/binding.
fn deliver_pairs<K: std::hash::Hash + Eq + Clone, A: Clone>(
    known: &mut HashMap<K, A>, requested: &[K], mut evaluate: impl FnMut(&K) -> A,
) -> Vec<A> {
    requested.iter().map(|key| known.entry(key.clone()).or_insert_with(|| evaluate(key)).clone()).collect()
}

/// Finding 21, check_session.rs:522. Two references to A and a later overlapping batch evaluate A only once.
fn overlap() {
    let mut known = HashMap::new();
    let mut evaluations = 0;
    let mut evaluate = |pair: &(usize, usize)| { evaluations += 1; pair.1 };
    assert_eq!(deliver_pairs(&mut known, &[(0, 1), (0, 1)], &mut evaluate), [1, 1]);
    assert_eq!(deliver_pairs(&mut known, &[(0, 1), (0, 2)], &mut evaluate), [1, 2]);
    assert_eq!(evaluations, 2);
}

/// M3.11/46, session/entry.rs:51-58. A concrete call owns the one successful read and borrows its publication adapter.
struct Snapshot<'a, C, F> {
    /// The read visible to all lookups made through this handle.
    snapshot: ryo_cache::Kept,
    /// The store that merges changed scopes at publication.
    store: &'a C,
    /// Scope keys retained through the publication step, including misses.
    slots: HashMap<ryo_lint::ListedNumber, ryo_cache::KeptKey>,
    /// One encoder for the complete ordered scope evidence on lookup and publication.
    key: &'a F,
}

impl<C: CachePort, F: Fn(&ScopeInputs) -> ryo_cache::KeptKey> ryo_lint::KeptCall for Snapshot<'_, C, F> {
    fn scope(&mut self, slot: ryo_lint::ListedNumber, inputs: &ScopeInputs) -> KeptLookup {
        let key = (self.key)(inputs);
        assert!(self.slots.insert(slot, key).is_none());
        match self.snapshot.find(&key) {
            ryo_cache::ScopeLookup::Found(scope) => KeptLookup::Found(scope.whole.clone()),
            ryo_cache::ScopeLookup::Missing => KeptLookup::Missing,
        }
    }
    fn file(&self, slot: ryo_lint::ListedNumber, key: &mut dyn FnMut() -> ryo_cache::KeptKey) -> KeptLookup {
        match self.snapshot.find(&self.slots[&slot]) {
            ryo_cache::ScopeLookup::Found(scope) if !scope.files.is_empty() => {
                scope.files.get(&key()).cloned().map_or(KeptLookup::Missing, KeptLookup::Found)
            }
            _ => KeptLookup::Missing,
        }
    }
    fn publish(self: Box<Self>, changed: &mut dyn FnMut(&mut dyn FnMut(ryo_lint::ListedNumber, KeptScope))) {
        let mut updates = ryo_cache::Kept::default();
        changed(&mut |slot, scope| updates.put(self.slots[&slot], scope));
        if let Err(error) = self.store.keep(&updates) {
            eprintln!("publish completed session: {error}");
        }
    }
}

/// M3.46, session/entry.rs:44-60. Sharing an adapter shares its store and leaves each snapshot owned by its caller.
struct Cached<C, F> {
    /// The store composed at the edge.
    store: C,
    /// The same identity function for both halves of the round trip.
    key: F,
}

impl<C: CachePort, F: Fn(&ScopeInputs) -> ryo_cache::KeptKey + Send + Sync> KeptRunPort for Cached<C, F> {
    fn lookup(&self) -> Result<Box<dyn ryo_lint::KeptCall + '_>, CacheError> {
        Ok(Box::new(Snapshot { slots: HashMap::new(), snapshot: self.store.read()?, store: &self.store, key: &self.key }))
    }
    fn keep(&self, call: Box<dyn ryo_lint::KeptCall + '_>, changed: &mut dyn FnMut(&mut dyn FnMut(ryo_lint::ListedNumber, KeptScope))) {
        call.publish(changed);
    }
}

/// Finding 21, query/run/entry.rs:34. Compare the caller-visible first reason and the order of visits.
fn first_refusal(queries: &[ryo_ryoql::RyoQlQuery], checker: &dyn ryo_lint::QueryHeadingsPort,
                 expected: ryo_lint::Message, refused_index: usize) {
    let mut visits = 0;
    let actual: Result<Vec<_>, _> = queries.iter().map(|q| {
        visits += 1;
        checker.headings(q)
    }).collect();
    assert_eq!(actual.unwrap_err(), expected);
    assert_eq!(visits, refused_index + 1);
}

/// Finding 6, session/entry.rs:490–499,579–589. Preserve bytes and permission from the last source at each path.
fn effective_sources(inputs: &ryo_lint::RequestInputs)
    -> std::collections::BTreeMap<&FilePath, (&[u8], ryo_corpus::ExecutablePermission)> {
    inputs.given_sources.iter().chain(inputs.beside.iter()).map(|source| {
        (&source.path, (source.text.as_ref().as_bytes(), source.executable))
    }).collect()
}

/// M3.12, session/entry.rs:579–589. Propagate registration order and both supplied slices into the cached call.
fn scope_lookup<E: LintEnv>(ports: &ryo_lint::inbound::use_cases::lint::use_case::LintPorts<E>,
                            mut scope: ScopeInputs, given: Arc<[ryo_lint::CaseSource]>,
                            beside: Arc<[ryo_lint::CaseSource]>) -> Result<KeptLookup, CacheError> {
    scope.languages = Arc::clone(&ports.scope_languages);
    scope.inputs.given_sources = given;
    scope.inputs.beside = beside;
    if let Some(last) = scope.inputs.beside.last() {
        assert_eq!(effective_sources(&scope.inputs)[&last.path], (last.text.as_ref().as_bytes(), last.executable));
    }
    Ok(ports.kept_run.lookup()?.scope(0u32.into(), &scope))
}

/// Rows, SDK rows.rs:32–36. Close the outer measurement on early errors and give the walked inventory to the run.
fn rows_prefix<E: LintEnv, R>(
    ports: &ryo_lint::inbound::use_cases::rows::use_case::RowsPorts<E>, root: &RootPath,
    queries: &[ryo_ryoql::RyoQlQuery],
    run: impl FnOnce(ryo_lint::inbound::use_cases::lint::use_case::LintPorts<E>, ryo_corpus::CorpusInventory) -> R,
) -> Result<R, RunError> {
    use instrumentation::Instruments;
    let start = ports.instruments.enter(instrumentation::point_literal(b"lint.rows"));
    let answer = (|| {
        let _checked = headings(ports, queries)?;
        let inventory = (ports.disk)(root).inventory(ryo_corpus::CorpusListing::Walked)
            .map_err(|e| RunError::Io { what: ryo_lint::Port::Corpus, reason: e.to_string().into() })?;
        let bytes = ports.memory.budget().map_err(|e| RunError::Io {
            what: ryo_lint::Port::Corpus, reason: format!("memory: {e}").into(),
        })?;
        Ok(run((ports.lint)(bytes), inventory))
    })();
    ports.instruments.leave(start, &row_counts((queries.len() as u64).into(), u64::from(answer.is_ok()).into()));
    answer
}

/// SDK rows.rs:32–36. An early refusal balances the rows interval and leaves the captured-budget run unopened.
fn rows_refusal<E: LintEnv<Instruments = LocalInstruments>>(
    ports: &ryo_lint::inbound::use_cases::rows::use_case::RowsPorts<E>, root: &RootPath,
    queries: &[ryo_ryoql::RyoQlQuery],
) {
    let start = ports.instruments.0.lock().unwrap().len();
    assert!(rows_prefix(ports, root, queries, |_, _| panic!("refused request ran")).is_err());
    let events = ports.instruments.0.lock().unwrap();
    let point = instrumentation::point_literal(b"lint.rows");
    let slice = &events[start..];
    assert!(matches!(slice.first(), Some(Event::Entered(p)) if *p == point));
    assert!(matches!(slice.last(), Some(Event::Left(p, out)) if *p == point && out.as_slice() == row_counts((queries.len() as u64).into(), 0.into())));
}

/// Session/entry.rs:303–309. A caller can hold independent compiled sets indexed by the original sorted glob keys.
struct LiteralFilters;
impl ryo_lint::PathGlobsPort for LiteralFilters {
    type Compiled = Vec<String>;
    fn compile(&self, globs: &[ryo_lint::Glob]) -> Result<Self::Compiled, ryo_lint::PathGlobsError> {
        Ok(globs.iter().map(ToString::to_string).collect())
    }
    fn parse(&self, glob: &ryo_lint::Glob) -> Result<(), ryo_lint::PathGlobsError> {
        self.compile(std::slice::from_ref(glob)).map(drop)
    }
    fn select(&self, paths: &[FilePath], include: &[&Self::Compiled], exclude: &Self::Compiled,
              out: &mut Vec<ryo_lint::ListedNumber>) {
        out.extend(paths.iter().enumerate().filter_map(|(index, path)| {
            let matches = |s: &String| s == path.as_ref();
            (include.iter().any(|set| set.iter().any(matches)) && !exclude.iter().any(matches))
                .then(|| ryo_lint::ListedNumber::from(u32::try_from(index).unwrap()))
        }));
    }
}

/// Session/entry.rs:308. Lookup by borrowed names and keep two ordinal/filter associations concurrently.
fn memo(globs: &LiteralFilters, first: &[ryo_lint::Glob], second: &[ryo_lint::Glob])
    -> Result<(), ryo_lint::PathGlobsError> {
    use ryo_lint::PathGlobsPort;
    assert_ne!(first, second);
    let mut sets = HashMap::new();
    for (index, names) in [first, second].into_iter().enumerate() {
        sets.insert(names.to_vec(), (index, globs.compile(names)?));
    }
    assert_ne!(sets[first], sets[second]);
    Ok(())
}

/// Closed guard, ordinary/service.rs:34. Preserve the memory failure origin even when ordinary answer text matches.
fn guard_error(error: ryo_cross_file::CrossFileError) -> RunError {
    match error {
        ryo_cross_file::CrossFileError::MemoryRead(message) => RunError::Io {
            what: ryo_lint::Port::Corpus, reason: format!("memory: {}", message.as_ref()).into(),
        },
        ryo_cross_file::CrossFileError::WorkersFailed => RunError::Evaluate {
            reason: String::from("workers failed").into(),
        },
    }
}

/// Kept session/entry.rs:477–498. Compare original content and absence at both publication and replay.
fn deps_match(dependencies: &ryo_cross_file::RequestDependencies,
              mut observe: impl FnMut(&FilePath) -> ryo_language::ProjectDependencyState) -> bool {
    dependencies.consulted.iter().all(|entry| entry.state == observe(&entry.path))
}

/// SDK session/entry.rs:173. An injected load fixture preserves the refused rule's input ordinal.
struct FixtureLoad(ryo_programs::RuleRefusal, std::sync::Mutex<std::collections::VecDeque<Programs>>);

impl ryo_programs::Load for FixtureLoad {
    fn load(&self, request: ryo_programs::LoadRequest<'_>) -> LoadedRules {
        let ordinal = request.packs[0].rules[0].ordinal;
        LoadedRules { programs: self.1.lock().unwrap().pop_front().unwrap(),
                      refused: vec![ryo_programs::RefusedRule { rule: ordinal, refusal: self.0.clone() }] }
    }
}

/// SDK session/entry.rs:173. Inject the fixture through the production adapter and retain each group's result.
fn fake_load<I: instrumentation::Instruments>(
    refusal: ryo_programs::RuleRefusal, programs: Vec<Programs>, groups: Vec<ryo_programs::LoadRequest<'_>>, kit: I,
) -> Vec<LoadedRules> {
    let expected = groups.len();
    let adapter = ryo_lint::outbound::load::factory::programs(FixtureLoad(refusal, std::sync::Mutex::new(programs.into())), kit);
    let loaded = load_groups(&adapter, groups);
    assert_eq!(loaded.len(), expected);
    loaded
}

/// SDK lint/types.rs:168,279. The public request and answer retain structural equality on repeated calls.
fn same_inputs_and_answers(request: &LintRequest, report: &LintReport) {
    assert_eq!(request.clone(), *request);
    assert_eq!(report.clone(), *report);
}

/// SDK entry.rs:51. Retained scopes distinguish parser configurations with the same provider name and build.
fn configuration(connection: &ryo_language::LanguageConnection) -> ryo_lint::ScopeConfiguration {
    ryo_lint::ScopeConfiguration::from(<&str>::from(connection.walk().configuration_identity()).to_owned())
}

/// Finish/answer.rs:232–260. Read both trailing location cells in place with their answer-local reader.
fn positions(rows: &impl ryo_table::StoredRead) -> Vec<[u64; 2]> {
    let width = u32::try_from(usize::from(rows.width())).unwrap();
    (0..u32::try_from(usize::from(rows.rows())).unwrap()).map(|row| {
        [width - 2, width - 1].map(|col| u64::from(rows.cell(row.into(), col.into())))
    }).collect()
}

/// SDK session/entry.rs:405. Keep counters for distinct pairs separate from literal positions.
fn screening(tally: &mut RoundTally, scratch: &ryo_screen::ScreenScratch) {
    tally.distinct_pairs = scratch.distinct_pairs();
    tally.literal_positions = scratch.literal_positions();
}

/// Executor project.rs:470–473. Use the corpus visitor on the concrete reader, keeping native names and states.
fn receipt(corpus: &impl CorpusPort) -> Vec<(std::path::PathBuf, ObservedEntryState)> {
    let mut entries = Vec::new();
    corpus.observed(|path, state| entries.push((path.to_owned(), state)));
    entries
}

/// SDK session/entry.rs:51. When both walks fail, neither request enters catalog or cache dispatch.
fn scatter<T, E>(listed: Vec<Result<T, E>>, dispatch: impl FnOnce(Vec<T>) -> Vec<Result<T, E>>) -> Vec<Result<T, E>> {
    let mut runnable = Vec::new();
    let slots = listed.into_iter().map(|item| match item {
        Ok(value) => { runnable.push(value); Ok(()) }
        Err(error) => Err(error),
    }).collect::<Vec<_>>();
    let mut answers = if runnable.is_empty() { Vec::new() } else { dispatch(runnable) }.into_iter();
    let ordered = slots.into_iter().map(|slot| slot.and_then(|()| answers.next().unwrap())).collect();
    assert!(answers.next().is_none());
    ordered
}

/// Retained fork kept.rs:352. A repeated backing still contributes its digest at the referring rule.
fn catalog_associations(a: &ryo_ryoql::RyoQlQuery, b: &ryo_ryoql::RyoQlQuery) {
    let key = |queries: [&ryo_ryoql::RyoQlQuery; 3]| {
        let mut backings = HashMap::new();
        let mut writer = ryo_cache::KeyWriter::new();
        for query in queries { query_fields(query, &mut backings, &mut writer); }
        assert_eq!(backings.len(), 2);
        writer.key()
    };
    assert_ne!(key([a, b, a]), key([a, b, b]));
}

/// A cold store records each publication made by the retaining adapter.
#[derive(Default)]
struct LocalCache(AtomicUsize);

impl CachePort for LocalCache {
    fn read(&self) -> Result<ryo_cache::Kept, CacheError> {
        Ok(ryo_cache::Kept::default())
    }

    fn keep(&self, _: &ryo_cache::Kept) -> Result<(), CacheError> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
}

/// Use a zero-sized local kit when the test observes answers and encoding counts.
#[derive(Clone, Copy)]
struct LocalNoop;

impl instrumentation::Instruments for LocalNoop {
    type Start = ();
    fn enter(&self, _: instrumentation::PointName) {}
    fn leave(&self, _: (), _: &[instrumentation::MeasurementCount]) {}
    fn outcome(&self, _: instrumentation::PointName, _: instrumentation::OutcomeName) {}
}

/// Retained fork kept.rs:333–369. Count scope framing separately from file encoding for each adapter on a cold call.
fn cold_encoders(inputs: &ScopeInputs, encode: impl FnMut() -> KeptScope + Clone) -> Result<(), CacheError> {
    let off = ryo_lint::outbound::kept_run::factory::off(LocalNoop);
    cold_port(&off, inputs, false, encode.clone())?;
    let keys = AtomicUsize::new(0);
    let retained = Cached {
        store: LocalCache::default(),
        key: |scope: &ScopeInputs| {
            keys.fetch_add(1, Ordering::Relaxed);
            let mut key = ryo_cache::KeyWriter::new();
            for language in scope.languages.iter() {
                key.field(language.name.as_ref().as_bytes().into());
                key.field(language.build.as_ref().as_bytes().into());
                key.field(language.configuration.as_ref().as_bytes().into());
            }
            key.key()
        },
    };
    cold_port(&retained, inputs, true, encode)?;
    assert_eq!(retained.store.0.load(Ordering::Relaxed), 1);
    assert_eq!(keys.load(Ordering::Relaxed), 1);
    Ok(())
}

/// Replay/stored.rs:1472. Keep the exact observed permission independently of a failed content read.
fn read_listed(corpus: &impl CorpusPort, path: &FilePath)
    -> (Result<FileVersion, ryo_corpus::CorpusError>, Result<ryo_corpus::ExecutablePermission, ryo_corpus::InputReadFailure>) {
    let version = corpus.read(ryo_corpus::CorpusEntry::Listed(path));
    let permission = match &version {
        Ok(found) => Ok(found.stamp.executable),
        Err(_) => corpus.executable(path),
    };
    (version, permission)
}

/// Closed workers, replay/closed_workers.rs:32. Ask the originating root for the actual missing file diagnostic.
fn missing(inputs: &ProjectInputs<'_>, path: &FilePath) -> RunError {
    let failure = inputs.corpus.missing_contribution(inputs.root, path);
    RunError::Io { what: ryo_lint::Port::Corpus, reason: String::from(failure).into() }
}

/// SDK session/entry.rs:51. Install linked shapes in the language-specific declaration list used by admission.
fn link_decl(linked: &mut ryo_programs::LinkedLanguage, name: ryo_relations::RelationName, shape: ryo_table::Shape) {
    linked.declares.push(ryo_plan::DeclaredShape { name, shape });
    let declared: &[ryo_plan::DeclaredShape] = &linked.declares;
    assert!(!declared.is_empty());
}

/// Replay/batch.rs:552. Supply the chosen layouts to screening even when survivor selection has not finished.
fn previsit<'f>(file: &mut ryo_execute::ScanFile<'f>, layouts: &'f [&'f dyn ryo_execute::ProjectTables]) -> bool {
    file.project_tables = layouts;
    layouts.iter().any(|layout| matches!(layout.reads_in_visit(), ryo_language::NoteRequest::Wanted))
}

/// Session/entry.rs:715. The original work total is independent of the number of remaining closed groups.
fn threshold(requests: &[CrossFileRequest<'_>], bindings: &[ryo_execute::ScanBinding]) {
    assert_eq!(requests.len(), 2);
    for total in [127, 128] {
        let run = run_of(requests, bindings, total);
        assert_eq!(usize::from(run.registered_work), total);
        assert_eq!(run.requests.len(), 2);
    }
}

/// A local budget records the rule before returning the configured budget result.
struct LocalBudget(std::sync::Mutex<Vec<RuleOrdinal>>, ryo_cross_file::BudgetCheck);

impl ryo_cross_file::domain::budget::interface::RuleBudget for LocalBudget {
    fn check(&self, rule: RuleOrdinal) -> Result<ryo_cross_file::BudgetCheck, ToolMessage> {
        self.0.lock().unwrap().push(rule);
        Ok(self.1)
    }
}

/// The two public entries preserve request cardinality and the displayed row count.
fn entry_results(lint: &impl LintUseCase, rows: &impl RowsUseCase, batch: Vec<LintRequest>, request: RunRequest) -> Result<(), RunError> {
    let count = batch.len();
    assert_eq!(lint.lint(batch).len(), count);
    let report = rows.rows(request)?;
    assert_eq!(usize::from(report.shown), report.rows.len());
    assert!(report.shown <= report.total);
    Ok(())
}

/// Session/entry.rs:319–336. Emit the typed completion only when a nonempty epoch has published its own tally.
const EPOCH_COMPLETE: instrumentation::OutcomeName = instrumentation::outcome_literal(b"epoch_complete");
/// Publish the actual epoch input-rule count before signaling completion to the composing adapter.
fn completed(inputs: &[LintRequest], tally: &RoundTally, report: &impl SessionReportPort, kit: &impl instrumentation::Instruments) {
    if inputs.is_empty() { return; }
    assert_eq!(usize::from(tally.requests), inputs.iter().map(|r| r.rules.len()).sum::<usize>());
    report.round(tally);
    kit.outcome(instrumentation::point_literal(b"lint.lint"), EPOCH_COMPLETE);
}

/// Replay/batch.rs:253. Resolve the supplied table alias against the current binding's actual lowered base.
fn given_bases(binding: &mut ryo_execute::ScanBinding, programs: &Programs,
               mut supplied: impl FnMut(&ryo_relations::RelationName) -> Option<ryo_plan::BaseAlias>) {
    binding.given = programs.bases(binding.rule).iter().filter_map(|base| {
        let alias = supplied(&base.name)?;
        let ryo_operators::OperatorCall::Base(relation) = programs.plan(binding.rule).call(base.node) else {
            panic!("a declared base must reference a base call");
        };
        Some(ryo_plan::GivenBase { relation: *relation, alias })
    }).collect();
    let given: &[ryo_plan::GivenBase] = &binding.given;
    assert!(given.len() <= programs.bases(binding.rule).len());
}

/// Finish/answer.rs:107–198. Publish with the bound emit and carry exactly its answer-local words into delivery.
fn publish_rows<S: Tables>(words: ryo_execute::AnswerWords, buffers: &mut ryo_operators::FileBuffers<S>,
    plan: &ryo_operators::PreparedProgram, emit: ryo_execute::AnswerEmit<'_>, absent: ryo_execute::AbsentWord,
    dictionary: &impl ryo_symbols::Lookup, paths: &[SourcePath<'_>],
    locate: impl FnMut(ryo_table::RowNumber) -> Result<ryo_execute::AnswerPlace, FileRefusal>)
    -> Result<ryo_execute::RuleAnswer<S>, FileRefusal> {
    let rows = ryo_execute::AnswerTable::<S>::publish(&words, buffers, plan, emit, absent, dictionary, paths, locate)?;
    Ok(ryo_execute::RuleAnswer::Rows { rows, words, partial: Vec::new() })
}

/// Replay/batch.rs:494–498. The local population mock checks the requested selection before returning its result.
struct LocalPopulation<F>(F);

impl<S, I, F> ryo_cross_file::inbound::use_cases::project_population::interface::ProjectPopulationUseCase<S, I>
    for LocalPopulation<F>
where
    S: Tables,
    I: instrumentation::Instruments,
    F: Fn(&Programs, &[RuleOrdinal], ProjectInputs<'_>) -> ProjectPopulation<S::Packed, I> + Send + Sync,
{
    fn project_population(&self, programs: &Programs, selected: &[RuleOrdinal], inputs: ProjectInputs<'_>)
        -> ProjectPopulation<S::Packed, I> {
        (self.0)(programs, selected, inputs)
    }
}

/// Replay/batch.rs:552. A caller-local receiver observes the worker's actual handover on each call.
struct LocalReceive<F>(F);

impl<S: Tables, F: Fn(&mut ryo_cross_file::Handover<S>) + Send + Sync>
    ryo_cross_file::inbound::use_cases::receive::interface::ReceiveUseCase<S> for LocalReceive<F> {
    fn receive(&self, handover: &mut ryo_cross_file::Handover<S>) { (self.0)(handover); }
}

/// The two counters this Ryo operation reports.
fn row_counts(input: instrumentation::CountAmount, output: instrumentation::CountAmount) -> [instrumentation::MeasurementCount; 2] {
    use instrumentation::count_literal;
    [
        instrumentation::MeasurementCount { name: count_literal(b"rows_in"), value: input },
        instrumentation::MeasurementCount { name: count_literal(b"rows_out"), value: output },
    ]
}
