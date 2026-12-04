// Compile probes of inbound/lint: its listed interface used the way the moved session code uses it, and the listings of
// the crates it consumes pinned at the calls lint makes.
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use ryo_cache::outbound::cache::interface::CachePort;
use ryo_cache::{CacheError, KeyField, KeyWriter, Kept, KeptKey, KeptScope, ScopeLookup};
use ryo_corpus::outbound::corpus::interface::CorpusPort;
use ryo_corpus::{FileVersion, PathStat, RootState};
use ryo_cross_file::{CrossFileRequest, CrossFileRun, ProjectInputs, ProjectPopulation, ProjectRoot, RequestFile};
use ryo_execute::inbound::use_cases::scan::interface::ScanWorkers;
use ryo_execute::{EnabledRules, FileRefusal, HostTables, JobRules, ScanInputs, SelectionNumber};
use ryo_language::{
    FilePath, FileProject, ObservedEntryState, ProjectSearchScope, Repository, RootPath, SourcePath, ToolMessage,
};
use ryo_lint::inbound::use_cases::lint::interface::LintUseCase;
use ryo_lint::inbound::use_cases::lint::use_case::{LintEnv, LintUseCaseImpl};
use ryo_lint::inbound::use_cases::rows::interface::RowsUseCase;
use ryo_lint::{
    KeptLookup, KeptRound, KeptRunPort, LintError, LintReport, LintRequest, MemoryBytes, MemoryError, MemoryPort,
    QueryPlurality, Refusal, RefusalPort, RoundTally, RunError, RunReport, RunRequest, ScopeInputs, SessionReportPort,
};
use ryo_operators::RuleOrdinal;
use ryo_programs::{LoadedRules, Programs};
use ryo_relations::{FileId, HostedRelation};
use ryo_scheduler::SchedulerPort;
use ryo_screen::ScreenRequirements;
use ryo_table::{Tables, WorkerShare};

/// Finding 3 and ledger L45 (with L79): the `cached` adapter reads its store once per call into a snapshot behind a
/// lock, makes the scope key from the inputs with the cache's `KeyWriter`, and answers an owned clone, so nothing
/// borrows past the call; a store that cannot be read refuses the lookup with its error (mirrors
/// `self.store=directory.map(|p|replay::stored::Store::directory(p.to_owned(), &self.languages)).transpose().map_err(|e|e.to_string())?;`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:297).
struct KeptRunCached<C: CachePort> {
    /// The store the edge composed: `memory` or `file`.
    store: C,
    /// The call's snapshot, read at its first look-up and dropped at `keep`.
    snapshot: Mutex<HashMap<CallSlot, Kept>>,
}

/// The one snapshot slot an adapter holds per call.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct CallSlot;

/// The scope key of one request: the request's globs and listed paths, through the cache's one key writer (mirrors
/// `let scope: Key = hasher.finalize().as_bytes()[..16].try_into().ok()?;`
/// @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:374).
fn scope_key(inputs: &ScopeInputs) -> KeptKey {
    let mut writer = KeyWriter::default();
    for glob in inputs.globs.iter() {
        writer.field(KeyField(glob.to_string().as_bytes()));
    }
    for path in inputs.inputs.listed.iter() {
        writer.field(KeyField(path.0.as_bytes()));
    }
    writer.field(KeyField(inputs.inputs.root.0.as_bytes()));
    writer.key()
}

impl<C: CachePort> KeptRunPort for KeptRunCached<C> {
    fn lookup(&self, inputs: &ScopeInputs) -> Result<KeptLookup, CacheError> {
        let mut held = self.snapshot.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = match held.entry(CallSlot) {
            std::collections::hash_map::Entry::Occupied(found) => found.into_mut(),
            std::collections::hash_map::Entry::Vacant(empty) => empty.insert(self.store.read()?),
        };
        Ok(match kept.find(&scope_key(inputs)) {
            ScopeLookup::Found(scope) => KeptLookup::Found(scope.clone()),
            ScopeLookup::Missing => KeptLookup::Missing,
        })
    }
    fn keep(&self, round: KeptRound) {
        let mut held = self.snapshot.lock().unwrap_or_else(PoisonError::into_inner);
        let mut kept = held.remove(&CallSlot).unwrap_or_default();
        for scope in round.scopes {
            kept.put(scope_key(&scope.inputs), scope.scope);
        }
        // Build 139 writes a failed publish to standard error and the answers stand (mirrors
        // `if let Some(store)=&mut self.store { if let Err(e)=store.publish(){eprintln!("publish completed session: {e}");} }`
        // @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:114).
        if let Err(error) = self.store.keep(&kept) {
            eprintln!("publish completed session: {error}");
        }
    }
}

/// Ledger L45 (Proof line, with L79's error): every adapter is asked the same way, `off()` among them; a hit is an owned
/// clone (mirrors `.map(|(_, held)| held.clone())` @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:380).
fn l<K: KeptRunPort + ?Sized>(k: &K, i: &ScopeInputs) -> Result<KeptLookup, CacheError> {
    k.lookup(i)
}

/// Ledger L45: one path; lint holds the port as `Arc<dyn KeptRunPort>` whichever adapter the edge chose, and calls
/// `lookup` then `keep` on every call (mirrors `session.publish();`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:58).
fn one_path(store: impl CachePort + 'static, inputs: &ScopeInputs) -> [Result<KeptLookup, CacheError>; 2] {
    let ports: [Arc<dyn KeptRunPort>; 2] =
        [Arc::new(ryo_lint::outbound::kept_run::factory::off()), Arc::new(KeptRunCached { store, snapshot: Mutex::default() })];
    ports.map(|port| {
        let found = l(&*port, inputs);
        port.keep(KeptRound { scopes: Vec::new() });
        found
    })
}

/// Ledger L45: a kept scope goes back to the store owned, with the inputs it was looked up by (mirrors
/// `scope.files.insert(file.try_into().ok()?, read_answer(&mut input)?);`
/// @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:677).
fn round_of(inputs: ScopeInputs, scope: KeptScope) -> KeptRound {
    KeptRound { scopes: vec![ryo_lint::RoundScope { inputs, scope }] }
}

/// Ledger L79: a store that cannot be read refuses the request with the store's text, as build 139 refuses every
/// request of the call with `Execution` (mirrors `requests.into_iter().map(|_| Err(execution(reason.clone()))).collect()`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:52).
fn refused_by_store(error: &CacheError) -> LintError {
    LintError::Execution { reason: ryo_lint::Message(error.to_string().into()) }
}

/// Ledger L79 (Proof line): the edge reads the build identity before it composes `file` (mirrors
/// `let executable = std::env::current_exe()?;` @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:447).
fn b() -> Result<ryo_cache::BuildIdentity, CacheError> {
    ryo_cache::outbound::cache::factory::running_build()
}

/// The session number build 139 gives each linter (mirrors `pub(super) static NEXT_SESSION: AtomicUsize = AtomicUsize::new(0);`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/executor.rs:20).
static NEXT_SESSION: AtomicUsize = AtomicUsize::new(0);

/// What one linter keeps between calls on the owner thread, beside each loaded `Programs` (findings 5 and 6, ledger
/// L45 items 2 to 5 and L85): the loaded rules of each host-declaration set with their requirement cache, and the
/// built populations, owned (mirrors `static SESSIONS: std::cell::RefCell<HashMap<usize, Live>> = Default::default();`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:4).
struct Live<S: Tables> {
    /// The loaded rules of each distinct host-declaration set, each with its screens' requirement cache (L85).
    loaded: HashMap<HostSet, (LoadedRules, ScreenRequirements)>,
    /// The populations built per (root, repository, inventory), kept across calls (L45 item 2, L83).
    populations: HashMap<(RootPath, Repository, Vec<FilePath>), ProjectPopulation<S::Packed>>,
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
    /// Takes the next number, as `Linter::new` did.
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

/// Finding 5 (the compiler's half): `LintUseCaseImpl` carries the `LintEnv` bound so its `Drop` can be written, and
/// an edge drops it like any value (mirrors `impl Drop for Linter {`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:82).
fn closes<E: LintEnv>(used: LintUseCaseImpl<E>, key: SessionKey) {
    drop(used);
    drop(key);
}

/// Finding 6 and ledger L85: the session keeps a `ScreenRequirements` beside each loaded `Programs` and hands it in
/// `ScanInputs.requirements` (mirrors `pub requirements: std::sync::Mutex<Vec<(Option<usize>, std::sync::Arc<Requirements>)>>,`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:65).
fn inputs_of<'p>(
    loaded: &'p (LoadedRules, ScreenRequirements),
    rules: &'p [RuleOrdinal],
    paths: &'p [SourcePath<'p>],
    hosted: &'p [&'p dyn HostTables],
) -> ScanInputs<'p> {
    ScanInputs { programs: &loaded.0.programs, requirements: &loaded.1, rules, languages: &[], paths, hosted }
}

/// Finding 8 and the test `hosted_union_by_name`: one load per distinct host-declaration set of the call, each kept
/// with its own requirement cache (mirrors `let class = match self.admissions.get(&schema_key) {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:266).
fn load_per_set<'s, S: Tables>(
    live: &'s mut Live<S>,
    set: &[HostedRelation],
    load: impl FnOnce(&[HostedRelation]) -> LoadedRules,
) -> &'s (LoadedRules, ScreenRequirements) {
    live.loaded.entry(HostSet::of(set)).or_insert_with(|| (load(set), ScreenRequirements::default()))
}

/// Finding 6, ledger L45 item 2 and L83: a population the per-file route built is an owned value the session keeps
/// across calls (mirrors `if built(project, &state.populations) { continue; }`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:498).
fn keep_population<S: Tables>(live: &mut Live<S>, key: (RootPath, Repository, Vec<FilePath>), built: ProjectPopulation<S::Packed>) {
    drop(live.populations.insert(key, built));
}

/// Finding 2 and ledger L24 (Proof line): lint dedupes a file's rules by the host relations each rule's load-time plan
/// names, before any worker binds (mirrors `let referenced = program.bases.iter().any(|name| name == &host.name);`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:253).
fn r(p: &Programs, o: RuleOrdinal) -> usize {
    p.plan(o).demands().len() + p.hosted(o).len()
}

/// Ledgers L46 and L84: a job's files are one language's, so the job's rules are those its files select; `open` binds
/// only them (mirrors `let mut needed = vec![false; program_of.len()];`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:898).
fn open_job<'s, 'p, W: ScanWorkers>(w: &W, shared: &'s W::Shared<'p>, share: WorkerShare, rules: &'s [RuleOrdinal]) {
    drop(w.open(shared, share, JobRules(rules)));
}

/// Ledger L46 (Proof line): each file's enabled rules carry the call's number of its distinct selection (mirrors
/// `let mut seen_selections = rustc_hash::FxHashSet::default();` @2a207464c:crates/ryo/crates/executor/src/check_session.rs:899).
fn n(e: &EnabledRules<'_>) -> SelectionNumber {
    e.selection
}

/// Ledger L84: a project read failure is printed with its own text; a job is one language's files (mirrors
/// `let readers = languages.iter().map(Some).chain([None]);` @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:599).
fn project_refusal(refusal: &FileRefusal) -> ryo_lint::Message {
    match refusal {
        FileRefusal::Project(text) => ryo_lint::Message(text.0.clone()),
        _ => ryo_lint::Message("".into()),
    }
}

/// Finding 1 and ledger L44: the versions of the files a request with cross-file rules lists are held past the jobs and
/// lent to the cross-file request, then dropped (mirrors `/// One epoch's reader scratch. Only the bytes a pending closed reader still needs`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:841).
fn read_files<'r>(held: &'r [(FileId, String, FileVersion)]) -> Vec<RequestFile<'r>> {
    held.iter().map(|(file, path, version)| RequestFile::Read { file: *file, path: SourcePath(path), version }).collect()
}

/// Ledger L80 (C1): the walk's bridge answers a given path first, then asks the corpus (mirrors
/// `if self.supplied.range(prefix.clone()..).next().is_some_and(|p| p.starts_with(&prefix)) {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:642).
struct WalkBridge<'c> {
    /// The request's corpus value.
    corpus: &'c (dyn CorpusPort + Sync),
    /// The paths given beside the disk, sorted.
    supplied: std::collections::BTreeSet<String>,
    /// The request's search scope.
    scope: ProjectSearchScope,
}

impl FileProject for WalkBridge<'_> {
    fn entry(&self, path: &Path) -> ObservedEntryState {
        let Some(text) = path.to_str() else { return ObservedEntryState::Other };
        if self.supplied.contains(text) {
            return ObservedEntryState::File;
        }
        let prefix = format!("{text}/");
        if self.supplied.range(prefix.clone()..).next().is_some_and(|given| given.starts_with(&prefix)) {
            return ObservedEntryState::Directory;
        }
        self.corpus.observe_entry(SourcePath(text))
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

/// Ledger L80 (C1): the collection's bridge asks the corpus alone (mirrors
/// `EntryObservation { state: env.physical(Path::new(path.0.as_ref())), path }`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:472).
struct CollectionBridge<'c> {
    /// The request's corpus value.
    corpus: &'c (dyn CorpusPort + Sync),
    /// The request's search scope.
    scope: ProjectSearchScope,
}

impl FileProject for CollectionBridge<'_> {
    fn entry(&self, path: &Path) -> ObservedEntryState {
        path.to_str().map_or(ObservedEntryState::Other, |text| self.corpus.observe_entry(SourcePath(text)))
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
            ProjectRoot::Refused(ToolMessage(format!("project root is not a directory: {}", root.0).into()))
        }
        RootState::Unavailable(reason) => {
            ProjectRoot::Refused(ToolMessage(format!("unavailable project root {}: {}", root.0, reason.0).into()))
        }
    }
}

/// Ledger L50 (Proof line, with C3): only `Missing` makes a listed file absent; a non-file is present (mirrors
/// `.is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound),`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:34).
fn m(s: PathStat) -> bool {
    matches!(s, PathStat::NotAFile)
}

/// Ledger L50 and L37: the absent file the cross-file request names (mirrors
/// `Some(&id) => schedule.sources[id].is_absent(),` @2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:32).
fn absent<'r>(file: FileId, path: &'r str, stat: &PathStat) -> Vec<RequestFile<'r>> {
    match stat {
        PathStat::Missing => vec![RequestFile::Absent { file, path: SourcePath(path) }],
        PathStat::Found(_) | PathStat::NotAFile => Vec::new(),
    }
}

/// Ledgers L83 and L37: lint builds each cross-file request with its project inputs and the run over the call's one
/// `Programs` (mirrors `.map_err(|e| format!("unavailable project root {root}: {e}"))?;`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:415).
fn cross_file_run<'r>(
    programs: &'r Programs,
    root: &'r RootPath,
    corpus: &'r (dyn CorpusPort + Sync),
    inventory: &'r [FilePath],
    rules: &'r [RuleOrdinal],
    files: &'r [RequestFile<'r>],
    hosted: &'r [&'r dyn HostTables],
    bridge: &'r CollectionBridge<'r>,
) -> (CrossFileRequest<'r>, &'r Programs) {
    let inputs = ProjectInputs {
        root,
        repository: Repository::Disk,
        root_check: root_check(corpus, root),
        inventory,
        observe: bridge,
    };
    (CrossFileRequest { inputs, rules, files, hosted }, programs)
}

/// Ledger L83: the run takes the requests and no population (mirrors
/// `self.finish_projects(languages, reader_states, contributions, world, answers, populations, project_unread, store.as_deref_mut());`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:552).
fn run_of<'r>(programs: &'r Programs, requests: &'r [CrossFileRequest<'r>]) -> CrossFileRun<'r> {
    CrossFileRun { programs, requests }
}

/// Ledger L54 (Proof line): one mapping of a lint refusal into `query run`'s failure, for both edges (mirrors
/// `pub(super) fn error(error: LintError, several: bool) -> RunError {`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/schemas.rs:48).
fn m54(e: LintError) -> RunError {
    RunError::from_lint(e, QueryPlurality::One)
}

/// Ledger L54: `RunError` prints and boxes as an error (mirrors `#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/errors.rs:6).
fn run_error_boxes(e: RunError) -> Box<dyn std::error::Error + Send + Sync> {
    Box::new(e)
}

/// Ledger L28 (Proof line): `LintError::Rule` prints "rule `{id}`: {error}" over the refusal's own text (mirrors
/// `LintError::Rule { id, error } => among(RunError::Query { reason: error.to_string() }, id.as_ref(), several),`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/schemas.rs:50).
fn d(r: &ryo_ryoql::RefusedQuery) -> String {
    r.to_string()
}

/// Ledger L72 (Proof line): the closed route's inventory fallback reads whether a host table the rule reads has a
/// `File` column (mirrors `(!class.file_cells && (!req.files.is_empty() || !class.file_inventory)).then(|| {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:319).
fn a(x: &ryo_programs::Admission) -> ryo_programs::HostFiles {
    x.file_cells
}

/// Ledger L72 (Proof line): the plan a faulted bind holds; `file_cells` is build 139's (mirrors
/// `let numbered_host = hosted.iter().any(has_files);` @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:165).
fn empty_plan() -> ryo_operators::PreparedProgram {
    ryo_operators::PreparedProgram::default()
}

/// Ledger L76: a pack that could not be planned is worded as an unrunnable rule with plan's own text (mirrors
/// `return Err(reasons.join("\n").into());` @2a207464c:crates/ryo/crates/executor/src/lower.rs:216).
fn unplanned(id: ryo_plan::RuleId, error: &ryo_plan::PlanError) -> LintError {
    match error {
        ryo_plan::PlanError::UnplannedPack(_)
        | ryo_plan::PlanError::MissingEmit
        | ryo_plan::PlanError::UnknownKind(_)
        | ryo_plan::PlanError::Unplanned(_)
        | ryo_plan::PlanError::Refused(_) => LintError::Unrunnable { id, reason: ryo_lint::Message(error.to_string().into()) },
    }
}

/// Ledger L76 (Proof line): the bind hands each rule its given bases (mirrors
/// `let mut given = Aliases::with_capacity(b.hosted.len());` @2a207464c:crates/ryo/crates/executor/src/check_session/shared.rs:18).
fn w(rules: &[ryo_plan::WorkerRule]) -> usize {
    rules.len()
}

/// Ledger L76 (Proof line): a plan error holds a cloneable check error (mirrors
/// `return Err(reasons.join("\n").into());` @2a207464c:crates/ryo/crates/executor/src/lower.rs:216).
fn c(e: &ryo_ryoql::CheckError) -> ryo_ryoql::CheckError {
    e.clone()
}

/// Ledger L81 (Proof line): the render refusal keeps its reason wherever lint prints it (mirrors
/// `l::RenderOutcome::Unsupported(reason) => Err(format!("unresolved render in {context}: {}", reason.0)),`
/// @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:484).
fn render(o: &ryo_operators::run::types::RenderOutcome) -> bool {
    matches!(o, ryo_operators::run::types::RenderOutcome::Unsupported(_))
}

/// Ledger L51 (Proof line): the edge builds the spread lint holds through `LintEnv::Spread` (mirrors
/// `let results: Vec<_> = jobs.into_par_iter().map(|job| {` @2a207464c:crates/ryo/crates/executor/src/check_session/jobs.rs:12).
fn s<I: ryo_measure::Instruments>(
    p: Arc<dyn SchedulerPort>,
    workers: ryo_scheduler::WorkerCount,
    i: I,
) -> ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl<I> {
    ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl::new(p, workers, i)
}

/// Ledger L85 (Proof line `r` of requests/screen.md R-SCR-1; mirrors
/// `pub fn requirements(&self, reader: Option<usize>, make: impl FnOnce() -> Requirements) -> (std::sync::Arc<Requirements>, bool) {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:134).
fn screens(
    p: &impl ryo_screen::inbound::use_cases::prepare_screens::interface::PrepareScreensUseCase,
    q: &Programs,
    k: &ScreenRequirements,
    b: &ryo_programs::BoundPrograms,
    words: &mut impl ryo_symbols::Intern,
) -> ryo_screen::Screens {
    p.prepare_screens(q, k, b, ryo_screen::ScreenTarget::Unclaimed, words)
}

/// Finding 4: the `node_counters_event()` adapter emits build 139's event, so the crate depends on `tracing` (mirrors
/// `tracing::event!(name: "run", target: "ryo::node_counters", tracing::Level::INFO, runs = runs, nodes = nodes);`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:405).
struct NodeCountersEvent {
    /// The rounds reported so far, as a recording adapter counts them.
    rounds: AtomicUsize,
}

impl SessionReportPort for NodeCountersEvent {
    fn round(&self, _tally: &RoundTally) {
        let runs = self.rounds.fetch_add(1, Ordering::Relaxed);
        let nodes = runs;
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
    rows.rows(request).map_err(|error| RunError::from_lint(error, QueryPlurality::Several))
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
