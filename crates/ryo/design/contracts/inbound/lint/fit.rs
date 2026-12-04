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
    KeptLookup, KeptRound, KeptRunPort, LintError, LintReport, LintRequest, MemoryBytes, MemoryError, MemoryPort,
    QueryPlurality, Refusal, RefusalPort, RoundTally, RunError, RunReport, RunRequest, ScopeInputs, SessionReportPort,
};
use ryo_operators::RuleOrdinal;
use ryo_programs::{LoadedRules, Programs};
use ryo_relations::{FileId, HostedRelation};
use ryo_scheduler::SchedulerPort;
use ryo_screen::ScreenRequirements;
use ryo_table::{Tables, WorkerShare};

/// M3.46, session/entry.rs:44-60. Interleave two owned snapshots and publish them in reverse order.
fn interleaved(port: &dyn KeptRunPort, inputs: &ScopeInputs, rounds: [KeptRound; 2])
    -> Result<[KeptLookup; 2], CacheError>
{
    let first = port.lookup()?;
    let second = port.lookup()?;
    let hits = [first.scope(inputs), second.scope(inputs)];
    let [a, b] = rounds;
    port.keep(second, b);
    port.keep(first, a);
    Ok(hits)
}

/// M3.11, session/entry.rs:51-58. Empty batches bypass open. An opening error exits before scope or publication.
fn one_path(port: &dyn KeptRunPort, inputs: &[ScopeInputs], round: KeptRound) -> Result<Vec<KeptLookup>, CacheError> {
    if inputs.is_empty() { return Ok(Vec::new()); }
    let call = port.lookup()?;
    let found = inputs.iter().map(|scope| call.scope(scope)).collect();
    port.keep(call, round);
    Ok(found)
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
    populations: HashMap<(RootPath, Repository, Vec<FilePath>, Vec<ryo_relations::Relation>), ProjectPopulation<S::Packed>>,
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

/// Finding 5 (the compiler's half): `LintUseCaseImpl` carries the `LintEnv` bound so its `Drop` can be written, and
/// an edge drops it like any value (mirrors `impl Drop for Linter {`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:82).
fn closes<E: LintEnv>(used: LintUseCaseImpl<E>, key: SessionKey) {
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
fn keep_population<S: Tables>(live: &mut Live<S>, key: (RootPath, Repository, Vec<FilePath>, Vec<ryo_relations::Relation>), built: ProjectPopulation<S::Packed>) {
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
        FileRefusal::Project(text) => Ok(ryo_lint::Message(text.0.clone())),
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
fn run_of<'r>(requests: &'r [CrossFileRequest<'r>]) -> CrossFileRun<'r> {
    CrossFileRun { requests }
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
fn d(id: ryo_plan::RuleId, error: ryo_ryoql::RefusedQuery) -> String {
    LintError::Rule { id, error }.to_string()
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

/// Finding 27: a refused pack uses the diagnostic port, retaining the original text for an unspanned refusal (mirrors
/// `return Err(reasons.join("\n").into());` @2a207464c:crates/ryo/crates/executor/src/lower.rs:216).
fn unplanned(id: ryo_plan::RuleId, error: &ryo_plan::PlanError, query: ryo_ryoql::RyoQlQuery,
             hosted: &[HostedRelation], port: &dyn RefusalPort) -> LintError {
    match port.refusal(query, hosted) {
        Refusal::Spanned(error) => LintError::Rule { id, error },
        Refusal::Unspanned => LintError::Unrunnable { id, reason: ryo_lint::Message(error.to_string().into()) },
    }
}

/// Ledger L76 (Proof line): the bind hands each rule its given bases (mirrors
/// `let mut given = Aliases::with_capacity(b.hosted.len());` @2a207464c:crates/ryo/crates/executor/src/check_session/shared.rs:18).
fn w(rules: &[ryo_plan::WorkerRule]) -> usize {
    rules.iter().map(|rule| rule.given.len()).sum()
}

/// Ledger L76 (Proof line): a plan error holds a cloneable check error (mirrors
/// `return Err(reasons.join("\n").into());` @2a207464c:crates/ryo/crates/executor/src/lower.rs:216).
fn c(e: &ryo_ryoql::CheckError) -> ryo_ryoql::CheckError {
    e.clone()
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
    /// Supplied step and node totals for the event-shape fixture.
    runs: usize,
    /// Supplied node count.
    nodes: usize,
}

impl SessionReportPort for NodeCountersEvent {
    fn round(&self, _tally: &RoundTally) {
        let _ = self.rounds.fetch_add(1, Ordering::Relaxed);
        let _recorded = _tally.clone();
        let (runs, nodes) = (self.runs, self.nodes);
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
                ryo_lint::Message(format!("rule `{}`: {}", index + 1, reason.0).into())
            },
        })
    }).collect()
}

/// Findings 10/20, query/run/schemas.rs:56. Both actual errors print and the mapped scheduler error keeps its prefix.
fn printable(lint: &LintError, mem: &MemoryError) -> (String, String) {
    fn message(error: &dyn std::error::Error) -> String { error.to_string() }
    let io = LintError::Io { what: ryo_lint::Port::Scheduler, reason: ryo_lint::ReadFailure("busy".into()) };
    assert_eq!(RunError::from_lint(io, QueryPlurality::One).to_string(), "corpus: busy");
    (message(lint), message(mem))
}

/// Findings 16-19, domain/capacity/types.rs:32-39. Copy a budget to both adapters and use named numeric conversions.
fn budget(budget: ryo_lint::MemoryBudget, limit: usize) -> Result<usize, MemoryError> {
    let rows = ryo_lint::outbound::memory::factory::sysinfo(budget);
    let closed = ryo_lint::outbound::memory::factory::sysinfo(budget);
    let _guard = ryo_lint::outbound::budget::factory::resident_memory(closed, rows.budget()?);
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

/// M2.104/105, kept.rs:677. Round-trip the record tag and publish the changed scopes, propagating errors.
fn publish(store: &dyn CachePort, updates: &ryo_cache::Kept, tag: u8) -> Result<(), CacheError> {
    let mut writer = ryo_cache::RecordWriter::new();
    writer.tag(tag.into());
    let record = writer.record();
    let read = ryo_cache::RecordReader::new(&record).tag().map(u8::from);
    assert_eq!(read, Ok(tag));
    store.keep(updates)
}

/// M2.107, hosted.rs:91-130. Fill from the selected binding's actual supplier.
fn fill(source: &ryo_execute::HostSource, hosts: &[&dyn HostTables], symbols: &mut ryo_symbols::Dictionary,
        writer: &mut dyn ryo_table::TableFill) -> Result<(), FileRefusal> {
    hosts[usize::from(source.supplier)].fill(source.table, symbols, writer)
}

/// M3.40, session/entry.rs:319-336. Supply the fixture's recorded events and expected points in the specified order.
fn points(kit: &ryo_measure::RecordingInstruments, points: &[ryo_measure::PointName]) {
    ryo_measure::instruments::fixtures::tool_contract::reports_every_point(&kit.events(), points);
}

/// M1.67 and finding 6, kept.rs:353-357. Frame root and distinct module fields separately without copying text.
fn query_fields(query: &ryo_ryoql::RyoQlQuery, catalogs: &mut Vec<ryo_ryoql::QueryModuleCatalog>,
                writer: &mut ryo_cache::KeyWriter) {
    let mut field = |value: ryo_ryoql::QueryView<'_>| writer.field(<&str>::from(value).as_bytes().into());
    field(query.root_id().text());
    field(query.root());
    let modules = query.modules();
    if !catalogs.iter().any(|seen| matches!(seen.same(modules), ryo_ryoql::CatalogMatch::Same)) {
        for source in modules.sources() {
            field(source.name.text());
            field(source.id.text());
            field(source.text);
        }
        catalogs.push(modules.clone());
    }
}

/// M1.39/46/47, replay/batch.rs:319. A load supplies the frontier shape, bound node and selected admission coverage.
fn frontier<'a>(crossing: &'a ryo_plan::Crossing, bound: &ryo_programs::BoundPrograms, binding: ryo_plan::BindingNumber,
                programs: &'a Programs, rule: RuleOrdinal) -> (&'a ryo_table::Shape, u32, &'a ryo_programs::RuleCoverage) {
    let mapped = bound.node(binding, crossing.step);
    (&crossing.shape, u32::from(mapped), programs.coverage(rule, ryo_plan::BindingSlice::Ordinary))
}

/// M1.40/44, session/entry.rs:181-203. Preserve the actual fault and the public blank-rule error text.
fn refused(fault: ryo_operators::OperatorFault) -> (String, String) {
    let blank: &dyn std::error::Error = &ryo_plan::RuleIdSchemaError::Blank;
    (ryo_plan::PlanError::Admission(fault).to_string(), blank.to_string())
}

/// M1.55, query/run/schemas.rs:25-35. Read the checked query's summary through its owning checker.
fn checked(check: &impl ryo_ryoql::check::interface::Check, query: &ryo_ryoql::CheckedQuery) -> ryo_ryoql::QuerySummary {
    check.summary(query)
}

/// M1.5/6/8 and M2.113, check_session.rs:898-906. Round-trip the scalar fields used at the routing boundary.
fn values(raw: u32) -> [u32; 3] {
    [u32::from(ryo_table::Half::from(raw)), u32::from(ryo_operators::PlanNodeId::from(raw)),
     u32::from(ryo_language::LanguageNumber::from(raw))]
}

/// M1.5 and M2.113, session/entry.rs:405. Point and expected-name fixtures can be constructed in static context.
const REGISTER: ryo_measure::PointName = ryo_measure::PointName::literal(b"lint.lint.register");
/// M2.113, hosted.rs:91-130. A written host name can be a static fixture.
const NAME: ryo_language::contract::ExpectedText = ryo_language::contract::name(
    ryo_language::contract::ExpectedName::literal(b"name")
);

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
                                built: [ProjectPopulation<S::Packed>; 2]) {
    assert_ne!(wanted[0], wanted[1]);
    let keys = wanted.map(|relation| (root.clone(), Repository::Given, Vec::new(), vec![relation]));
    for (key, population) in keys.iter().cloned().zip(built) {
        keep_population(live, key, population);
    }
    assert!(keys.iter().all(|key| live.populations.contains_key(key)));
}

/// M2.48/64/95, replay/batch.rs:552-554. Open typed scratch with a shared prefix and pack once after the final scan.
fn scan_shard<'p, W, R>(scan: &W, receive: &R, shared: &W::Shared<'p>, prefix: &Programs, share: WorkerShare,
    bindings: &[ryo_execute::BindingPlace], files: Vec<ryo_execute::ScanFile<'_>>,
    answers: &mut ryo_execute::FileAnswers<W::Store>) -> (ryo_cross_file::Handover<W::Store>, Vec<ryo_execute::ScanResult>)
where
    W: ryo_execute::inbound::use_cases::scan::interface::ScanUseCase,
    R: ryo_cross_file::inbound::use_cases::receive::interface::ReceiveUseCase<W::Store>,
{
    let mut scratch = scan.open(shared, share, JobRules(bindings));
    let mut handover = ryo_cross_file::Handover::new(prefix.symbols());
    let results = files.into_iter().map(|file| scan.scan(file, &mut scratch, answers, &mut handover.file())).collect();
    receive.receive(&mut handover);
    (handover, results)
}

/// Findings 5/34, replay/batch.rs:552. Lend held versions and session populations to the actual closed call.
fn close_groups<C: ryo_cross_file::inbound::use_cases::cross_file::interface::CrossFileUseCase>(
    service: &C, requests: &[CrossFileRequest<'_>], transfers: ryo_cross_file::Handovers<C::Store>,
    populations: &mut ryo_cross_file::ClosedPopulations<<C::Store as Tables>::Packed>,
) -> Result<ryo_cross_file::CrossFileAnswers<C::Store>, ryo_cross_file::CrossFileError> {
    service.cross_file(run_of(requests), transfers, populations)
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
    /// One encoder for the complete ordered scope evidence on lookup and publication.
    key: &'a F,
}

impl<C: CachePort, F: Fn(&ScopeInputs) -> ryo_cache::KeptKey> ryo_lint::KeptCall for Snapshot<'_, C, F> {
    fn scope(&self, inputs: &ScopeInputs) -> KeptLookup {
        match self.snapshot.find(&(self.key)(inputs)) {
            ryo_cache::ScopeLookup::Found(scope) => KeptLookup::Found(scope.clone()),
            ryo_cache::ScopeLookup::Missing => KeptLookup::Missing,
        }
    }
    fn publish(self: Box<Self>, round: KeptRound) {
        let mut updates = ryo_cache::Kept::default();
        for scope in round.scopes {
            updates.put((self.key)(&scope.inputs), scope.scope);
        }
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
        Ok(Box::new(Snapshot { snapshot: self.store.read()?, store: &self.store, key: &self.key }))
    }
    fn keep(&self, call: Box<dyn ryo_lint::KeptCall + '_>, round: KeptRound) {
        call.publish(round);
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
        (&source.path, (source.text.0.as_bytes(), source.executable))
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
        assert_eq!(effective_sources(&scope.inputs)[&last.path], (last.text.0.as_bytes(), last.executable));
    }
    Ok(ports.kept_run.lookup()?.scope(&scope))
}
