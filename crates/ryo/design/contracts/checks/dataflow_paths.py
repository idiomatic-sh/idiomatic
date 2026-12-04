"""dataflow_paths.py: the three paths of the data-flow proof (bead ryo-fmx3.1.13.23.4.132), kept once and read twice.

checks/dataflow.py reads COMPOSITIONS (the edges' wiring: entry -> the factories and interfaces it composes) and PATHS (each
hand-off one row: from, to, call, type, once per, hand-off) into the DAG and into dataflow.md, and checks every row's call
and type against the listings. checks/stub-workspace.py writes PROBE as the crate `idiomatic-sh-ryo-probe` in the stub
workspace, so the same paths type-check end to end through the listed factories, use cases and ports (bodies are the
stubs' `todo!()`). A row's call must appear in PROBE (dataflow.py checks it). Owner: "we need to prove the data
flow before we commit."
"""

# ------------------------------------------------------------------ the edges' compositions (private in their sheets, 5a/5j)
_LINT_PARTS = [
    # (K1): the kit and every
    # part injects through `new` (operators' kernels and stops, plan's passes and partition, screen's price, clauses
    # and witness run, execute's screening pass, project's spread), which the probe already composes
    "ryo_measure::instruments::service::InstrumentsOff::new",  # (owner: "simplify it"): was `Kit::all_off`
    "ryo_operators::kernels::service::KernelsService::new",
    "ryo_operators::stops::service::StopsService::new",
    "ryo_plan::passes::service::PassesService::new",
    "ryo_plan::partition::service::PartitionService::new",
    "ryo_screen::domain::price::service::PriceService::new",
    "ryo_screen::domain::clauses::service::ClausesService::new",
    "ryo_screen::domain::witness_run::service::WitnessRunService::new",
    "ryo_execute::domain::screening_pass::service::ScreeningPassService::new",
    "ryo_cross_file::domain::spread::service::SpreadService::new",
    # the store's injected column pool (N52) and tree's `LocateService<I>::new(I)` (N49)
    "ryo_store::domain::column_pool::service::ColumnPoolService::new",
    "ryo_tree::locate::service::LocateService::new",
    # the SDK takes `Languages` from its caller: `ryo_python::linked` is the command line's alone
    "ryo_language::outbound::language::factory::linked",
    "ryo_store::Stores::new",
    "ryo_operators::compare::service::CompareService::new",
    "ryo_operators::operator_catalog::service::OperatorCatalogService::new",
    "ryo_operators::prepare::service::PrepareService::new",
    "ryo_operators::run::service::RunService::new",
    "ryo_ryoql::syntax::service::SyntaxService::new",
    "ryo_ryoql::parse::service::ParseService::new",
    "ryo_plan::lower::service::LowerService::new",
    "ryo_programs::load::service::LoadService::new",
    "ryo_programs::bind::service::BindService::new",
    "ryo_screen::inbound::use_cases::prepare_screens::use_case::PrepareScreensUseCaseImpl::new",
    "ryo_screen::inbound::use_cases::screen::use_case::ScreenUseCaseImpl::new",
    "ryo_execute::inbound::use_cases::scan::use_case::ScanUseCaseImpl::new",
    "ryo_cross_file::inbound::use_cases::receive::use_case::ReceiveUseCaseImpl::new",
    "ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileUseCaseImpl::new",
    "ryo_cross_file::inbound::use_cases::project_population::use_case::ProjectPopulationUseCaseImpl::new",
    "ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl::new",
    "ryo_lint::outbound::load::factory::programs",
    "ryo_lint::outbound::path_globs::factory::globset",
    "ryo_corpus::outbound::corpus::factory::ignore",
    "ryo_corpus::outbound::corpus::factory::memory",
    "ryo_lint::inbound::use_cases::lint::use_case::LintUseCaseImpl::new",
    "ryo_lint::inbound::use_cases::lint::interface::LintUseCase",
]
_VALIDATE_PARTS = [
    "ryo_ryoql::check::service::CheckService::new",
    "ryo_validate::outbound::check::factory::ryoql",
    "ryo_validate::outbound::judge::factory::plan",
    "ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl::new",
    "ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase",
]
_ROWS_PARTS = ["ryo_lint::inbound::use_cases::rows::use_case::RowsUseCaseImpl::new",
               "ryo_lint::inbound::use_cases::rows::interface::RowsUseCase",
               "ryo_lint::outbound::memory::factory::sysinfo",
               # the rows edge's cross-file budget is lint's resident memory (project spec 5.3; ledger L55)
               "ryo_lint::outbound::budget::factory::resident_memory",
               # a one-call process keeps nothing (owner D4; ledger L45)
               "ryo_lint::outbound::kept_run::factory::off"]
COMPOSITIONS = {
    # the command line composes `query run` and `query validate` itself; lint's refusal port
    # is its `CliRefusal` over the composed validate use case
    "ryo_cli::resources::run": _LINT_PARTS + _VALIDATE_PARTS + _ROWS_PARTS + [
        "ryo_python::linked",
        "ryo_scheduler::inbound::use_cases::workers_to_start::use_case::WorkersToStartUseCaseImpl::new",
        "ryo_scheduler::inbound::use_cases::workers_to_start::interface::WorkersToStartUseCase",
        "ryo_scheduler::outbound::scheduler::factory::rayon"],
    # the SDK's `Linter::new`: its refusal port is `SdkRefusal` over its own validate use case
    "ryo::linter::Linter::new": _LINT_PARTS + _VALIDATE_PARTS + ["ryo_cross_file::domain::budget::service::UnboundedBudget::new"],
    # the caller's store (owner D4, ledger L45, L79): lint's `kept_run` factories over the cache's `file` or `memory`
    "ryo::linter::cache::off": ["ryo_lint::outbound::kept_run::factory::off"],
    "ryo::linter::cache::memory": ["ryo_lint::outbound::kept_run::factory::cached", "ryo_cache::outbound::cache::factory::memory"],
    "ryo::linter::cache::at": ["ryo_lint::outbound::kept_run::factory::cached", "ryo_cache::outbound::cache::factory::file",
                               "ryo_cache::outbound::cache::factory::running_build"],
    # decision 2: the caller builds `rayon_over`; `over` wraps the handle it is given and builds nothing
    "ryo::linter::WorkerPool::over": [],
    "ryo::linter::Linter::lint": ["ryo_lint::inbound::use_cases::lint::interface::LintUseCase"],
    "ryo::query::run": _LINT_PARTS + _VALIDATE_PARTS + _ROWS_PARTS,
    "ryo::query::validate": _VALIDATE_PARTS,
}

# ------------------------------------------------------------------ the three paths
# once: run (one call of the edge), worker (one scheduler job), file (one source file), step (one rule step in a file)
# hand-off: owned (moved), borrowed (lent for the call), handle (a cheap shared handle: Arc, a table handle, a packed table)
def _s(frm, to, call, ty, once, own): return {"from": frm, "to": to, "call": call, "type": ty, "once": once, "own": own}

_COMPOSE = [
    _s("edge", "language", "factory::linked", "`Languages` -> `impl LanguagePort`", "run", "owned, then `Arc<dyn LanguagePort>` (handle)"),
    _s("edge", "store", "Stores::new", "`Stores`", "run", "owned; one clone to scan, one to cross-file (a clone shares the budget)"),
    _s("edge", "programs", "LoadService::new", "`ParseService`, `LowerService`, `PrepareService`, the kit", "run", "owned (form B, `LoadEnv`)"),
    _s("edge", "programs", "BindService::new", "`LowerService`, `PrepareService`", "run", "owned (form B, `BindEnv`), held by execute"),
    _s("edge", "execute", "ScanUseCaseImpl::new", "`ScreeningPassService`, `RunService`, `Stores`, `BindService`, `PrepareScreensUseCaseImpl`, `LocateService`, the kit", "run", "owned (form B, `ScanEnv`)"),
    _s("edge", "project", "CrossFileUseCaseImpl::new", "`Arc<dyn LanguagePort>`, `Stores`, `RunService`, `LocateService`, `SpreadService` (with the `WorkerCount`), the budget, the kit", "run", "handles + owned (form B, `CrossFileEnv`; the budget `UnboundedBudget` at the lint edge, lint's `resident_memory` at the rows edge)"),
    _s("edge", "scheduler", "SpreadUseCaseImpl::new", "`Arc<dyn SchedulerPort>`, `WorkerCount`, the kit", "run", "owned, held by lint (`LintEnv::Spread`)"),
    _s("edge", "validate", "ValidateUseCaseImpl::new", "`ValidatePorts { check, judge, language, instruments }`", "run", "owned, behind the edge's `RefusalPort` adapter (`Arc<dyn RefusalPort>`)"),
    _s("edge", "lint", "LintUseCaseImpl::new", "`LintPorts<E>`", "run", "owned (form B, `LintEnv`; corpus factories boxed closures)"),
]
_LINT_BODY = [
    _s("lint", "corpus", "CorpusPort::inventory", "`CorpusListing` -> `CorpusInventory`", "run (per root)", "owned listing in, owned inventory out"),
    _s("lint", "language", "LanguagePort::kind_vocabularies", "-> `KindVocabularies` (one `LinkedLanguage` each, made by lint)", "run", "owned"),
    _s("lint", "programs (adapter)", "LoadPort::load", "`LoadRequest` -> `LoadedRules { programs: Programs }`", "run", "borrowed request, owned `Programs`"),
    _s("lint", "language", "WalkEngine::vocabulary", "`WalkVocabulary` (each language's `ScreenLanguage` for `ScanLanguage.screen`)", "run (per language)", "owned"),
    _s("lint", "project", "ProjectPopulationUseCase::project_population", "`&Programs`, `ProjectInputs` -> `ProjectPopulation<S::Packed>` (packed blocks of the store, pick 4)", "run (per root)", "borrowed (`observe`: lint's `FileProject` over its corpus value)"),
    _s("lint", "lint (globset adapter)", "PathGlobsPort::select", "`&[FilePath]`, `&PathGlobs` -> `ListedNumber`", "run (per rule)", "borrowed in, out-list"),
    _s("lint", "execute", "ScanWorkers::share", "`ScanInputs { programs, rules, languages, paths, hosted: &[&dyn HostTables] }` -> `Shared`", "run", "borrowed inputs moved in; nothing bound or copied"),
    _s("lint", "scheduler", "SchedulerPort::run", "`Box<dyn FnMut(JobNumber) + Send>`", "run", "jobs borrow the run's `Programs`, screen offers, host tables, population; each job owns a `Handover`"),
    _s("lint (job)", "execute", "ScanWorkers::open", "`&Shared`, `WorkerShare`, `JobRules` -> `ScanScratch<Store>`", "worker", "borrowed inputs; the scratch keeps the job's rules and owns the worker's host buffers and dictionary, and per language its bound programs, screens and own buffers (from the injected `Stores`)"),
    _s("lint (job)", "corpus", "CorpusPort::read", "`&CorpusEntry` -> `FileVersion`", "file", "owned bytes, dropped after the file"),
    _s("lint (job)", "project", "Handover::file", "-> `FileHandover<'_, S>`", "file", "borrowed (one file's intake)"),
    _s("lint (job)", "execute", "ScanUseCase::scan", "`ScanFile`, `&mut ScanScratch`, `&mut FileAnswers`, `&mut X: CrossFileSink` (project's `FileHandover`) -> `ScanCounters`", "file", "file and tables borrowed; answers stay in the worker's store (`S::Answers`)"),
    _s("lint (job)", "symbols", "ScanScratch::symbols", "-> `&Dictionary` (the worker's words, lent shared)", "file", "borrowed: answers decoded in place"),
    _s("lint (job)", "store", "TableRead::column", "`ColumnNumber` -> a cursor of the answer rows (then `ColumnRead::at` per cell)", "file (per answer; `at` per cell)", "borrowed reader; findings leave as plain data (decoded at the end, named point)"),
    _s("lint (job)", "project", "ReceiveUseCase::receive", "`FileHandover`, `&ScanScratch` (packs nothing: execute packed each crossing)", "file", "moved hand-over; carried tables already packed (named point)"),
    _s("lint (job)", "execute", "ScanScratch::close", "the worker's store and dictionary end", "worker", "owned, dropped on the worker"),
]
_SCAN_BODY = [
    _s("execute", "operators", "FileBuffers::open", "`&impl StoreFactory` (the injected `Stores`), `WorkerShare`", "worker", "the factory lent; the buffers own the worker's store"),
    _s("execute", "symbols", "Dictionary::seeded", "`&FrozenDictionary` (`Programs::symbols()`) -> `Dictionary`", "worker", "owned copy of the declared words (M12)"),
    _s("execute", "programs", "Bind::bind", "`&Programs`, `BindRequest { language, rules }`, `&mut Dictionary` -> `BoundPrograms`", "worker (per language)", "owned; kept in the scratch (M8)"),
    _s("execute", "screen", "PrepareScreensUseCase::prepare_screens", "`&Programs`, `&BoundPrograms`, `ScreenTarget`, `&mut Dictionary` -> `Screens`", "worker (per language, + unclaimed)", "owned; kept in the scratch (M14)"),
    _s("execute", "language", "WalkEngine::open", "-> `Box<dyn NumberedReader>`", "worker", "owned (dyn: once per worker)"),
    _s("execute", "language", "NumberedReader::visit", "`WalkRequest`, `&dyn FileProject`, `&mut FileTree`, `&mut Symbols`, callback", "file", "tree reused per worker; source bytes borrowed"),
    _s("language", "execute", "(callback)", "`NumberedFile { tree, fact_words, facts: &mut dyn FactSource, .. }`", "file", "borrowed for the visit"),
    _s("execute", "screen", "ScreenUseCase::contents", "`&Screens`, `&[RuleOrdinal]`, `&impl ScreenFile` -> `[Verdict]`", "file", "borrowed view, before the fill (M15)"),
    _s("execute", "store", "Tables::write", "`&PreparedShape` -> `WorkerWriter`", "file (per filled relation)", "the store's own writer"),
    _s("execute", "language", "FactSource::fill", "`Relation`, `&Demand`, `&mut Dictionary` (the visit's `fact_words`), `&mut dyn TableFill`", "file (per filled relation)", "the store's writer lent as the fill sink (`take`/`column`: the store's spare, no copy)"),
    _s("execute", "screen", "ScreenUseCase::checks", "`&Screens`, `&[RuleOrdinal]`, `&impl ScreenFile` (its `facts` lends the store's reader) -> `[Verdict]`", "file", "borrowed view over the worker's store, after the fill (M15)"),
    _s("execute", "operators", "Run::run", "`BoundPrograms::plan()`, `PlanNodeId`, `&mut FileBuffers`, `&mut impl PlanInputs`, `&mut impl Resources`", "step", "inputs answer `S::Table` handles (D2); `run` makes each reader from the buffers' store; rows made in the worker's store"),
    _s("execute", "project", "CrossFileSink::rows", "`FileId`, `CarriedBlock`, `S::Packed` (packed by execute with `Tables::pack`)", "file (per carried block)", "packed in the worker (named point, M3)"),
    _s("execute", "project", "CrossFileSink::frontier", "`FileId`, `RuleOrdinal`, `RequestPlace`, `CutFrontier` (the blocks each cut rule's inputs read)", "file (per cut rule)", "borrowed for the call (execute decision 15)"),
]
_CROSS = [
    _s("lint", "project", "CrossFileUseCase::cross_file", "`CrossFileRun`, `Handovers` -> `CrossFileAnswers`", "run", "hand-overs moved (packed tables only); answers packed"),
    _s("project (job)", "store", "(inside CrossFileUseCase::cross_file) Tables::renumber", "`PackedTable` -> `PackedTable`", "worker (per carried block)", "re-numbered once at the coordinator, read in place"),
    _s("lint", "store", "TableRead::column", "`ColumnNumber` -> a cursor of the packed table (then `ColumnRead::at` per cell)", "run (per answer; `at` per cell)", "read in place, no store needed; words through `CrossFileAnswers.words`"),
    _s("lint", "symbols", "Lookup::text", "`TextId` -> `TextBytes` (over `CrossFileAnswers.words`)", "run (per symbol cell)", "borrowed; copied once into the finding (decoded at the end)"),
]
_CACHE_COLD = [
    _s("edge", "lint", "factory::cached", "`impl CachePort` -> `impl KeptRunPort`", "run", "owned"),
    _s("lint", "cache", "KeyWriter::key", "-> `KeptKey` (after `KeyWriter::field(KeyField)`)", "run (scope), file (content)", "owned key"),
    _s("lint", "cache", "RecordWriter::record", "-> `KeptRecord` (after `number` and `bytes`)", "file", "owned bytes (the findings, encoded)"),
    _s("lint", "cache", "Kept::put", "`KeptKey`, `KeptScope`", "run (per scope)", "owned"),
    _s("lint", "cache", "CachePort::keep", "`&Kept`", "run", "borrowed; written to disk before `lint` returns (named point)"),
]
_CACHE_WARM = [
    _s("lint", "cache", "CachePort::read", "-> `Kept`", "run", "owned snapshot"),
    _s("lint", "cache", "Kept::find", "`&KeptKey` -> `ScopeLookup::Found(&KeptScope)`", "run (per request)", "borrowed scope"),
    _s("lint (job)", "corpus", "CorpusPort::read", "`&CorpusEntry` -> `FileVersion` (hashed into the content key)", "file", "owned, dropped at once on a hit"),
    _s("lint", "cache", "RecordReader::bytes", "-> `RecordBytes` (a `RecordReader` over the hit's record)", "file (hit)", "borrowed; findings replayed, no load, no scan"),
]

PATHS = {
    "a": {
        "title": "`ryo query run` on one Python file",
        "intro": """The command line composes lint itself (cli decision 1) and calls `rows`; lint walks the root (one corpus value),
loads the query as rule "1", opens one worker (one file, so one job: it binds the programs and prepares the screens), scans
the file and decodes every row (`EveryRow`), and answers the finished `RunReport` (columns from the rule's emit and the plan's shape). A
one-call process keeps nothing (lint's `kept_run::factory::off()`, owner D4); the cross-file budget is lint's resident memory; no cross-file rule. The probe's functions are `a_query_run`, `compose`, `l1_corpus`, `l3_load`,
`l4_screen_offers`, `l5_population`, `l6_job`, `x_scan_body` and `l9_rows_report`.""",
        "steps": [_s("command line", "scheduler", "WorkersToStartUseCase::workers_to_start", "`WorkersAsked` -> `WorkerCount` (over `WorkersToStartUseCaseImpl::new(WorkerCount)`)", "run", "owned"),
                  _s("command line", "scheduler", "factory::rayon", "`WorkerCount` -> `impl SchedulerPort`", "run", "`Arc<dyn SchedulerPort>` (handle), shared with cross-file"),
                  _s("command line", "lint", "factory::off", "-> `impl KeptRunPort`", "run", "owned, `Arc<dyn KeptRunPort>` into `LintPorts.kept_run`")]
                 + [_s("command line", "language", "ryo_python::linked", "`Result<LanguageConnection, FixedNamesError>`", "run", "owned")] + _COMPOSE +
                 [_s("command line", "lint", "factory::sysinfo", "`MemoryBudget` -> `impl MemoryPort`", "run", "owned, `Arc<dyn MemoryPort>` into `RowsPorts.memory`"),
                  _s("command line", "lint", "RowsUseCaseImpl::new", "`RowsPorts { lint: LintPorts<E>, memory }`", "run", "owned, held as `Box<dyn RowsUseCase>`"),
                  _s("command line", "lint", "RowsUseCase::rows", "`RunRequest { root, queries, limit }` -> `RunReport`", "run", "request moved; report plain data")]
                 + _LINT_BODY + _SCAN_BODY +
                 [_s("lint", "programs", "Programs::emit", "`RuleOrdinal` -> `&PlanEmit` (the rule's own plan's emit, key names); the headings from a worker's `BoundPrograms::emit` node shape (`PreparedProgram::shape`)", "run", "borrowed; headings copied once"),
                  _s("lint", "command line", "(answer)", "`RunReport { columns, rows, unread, total, shown }`", "run", "owned plain data, printed")],
    },
    "b": {
        "title": "the Ruff bench on fastapi, ten workers, cross-file, then a warm rerun",
        "intro": """The bench's local adapter builds the SDK's `Linter` over a ten-thread pool and the kept cache
(`cache::at(dir)`), and calls `lint` with the pack's requests: one load, ten jobs (one store, one `FileBuffers`, one seeded
dictionary, one binding and one screen preparation per language each), every file scanned once with its cross-file contributions handed to
the job's `Handover`, then one cross-file run over the ten hand-overs, the cache written before `lint` returns. The warm
rerun reads the kept snapshot, re-reads each file only to hash it, and replays every hit without loading or scanning. The
probe's functions are `b_bench`, `b_cold`, `b_warm`, the shared lint body (`l1_corpus` .. `l8_keep`) and `x_scan_body`.""",
        "steps": [_s("bench adapter", "scheduler", "factory::rayon_over", "the pool (10 threads) -> `impl SchedulerPort`", "run", "handle"),
                  _s("bench adapter", "SDK", "WorkerPool::over", "`Arc<dyn SchedulerPort>`, `WorkerCount(10)`", "run", "handle"),
                  _s("bench adapter", "SDK", "Linter::new", "`Languages`, `WorkerPool`, `cache::at(dir)`", "run", "owned"),
                  _s("SDK", "cache", "factory::running_build", "-> `Result<BuildIdentity, CacheError>` (answered where the store is composed)", "run", "owned"),
                  _s("SDK", "cache", "factory::file", "`CacheLocation { directory, build }` -> `impl CachePort`", "run", "owned")]
                 + _COMPOSE +
                 [_s("bench adapter", "SDK", "Linter::lint", "`Vec<LintRequest>` -> `Vec<Result<LintReport, LintError>>`", "run (cold)", "requests moved; reports plain data"),
                  _s("SDK", "lint", "LintUseCase::lint", "`Vec<LintRequest>`", "run", "moved")]
                 + _LINT_BODY + _SCAN_BODY + _CROSS + _CACHE_COLD +
                 [_s("bench adapter", "SDK", "Linter::lint", "the same `Vec<LintRequest>`", "run (warm)", "moved")]
                 + _CACHE_WARM,
    },
    "c": {
        "title": "`tm check` through the SDK (the SDK side only)",
        "intro": """Tastemaker stays on its pinned Ryo; this traces what it hands the SDK and what it reads back, written in the probe
with the SDK's own names only (`ryo::linter::..`, `ryo::query::..`), as Tastemaker would write it. Inside `lint` the run
is path (b)'s, over the requests Tastemaker submits in rounds. The probe's functions are `c_tm_check` and `c_read_findings`.""",
        "steps": [_s("Tastemaker", "SDK", "WorkerPool::from", "`Workers(NonZeroUsize)` -> `WorkerPool`", "run", "owned"),
                  _s("Tastemaker", "SDK", "Linter::new", "`Languages`, `WorkerPool`, `cache::at(dir)`", "run", "owned"),
                  _s("Tastemaker", "SDK", "RuleId::try_from", "`WrittenText` -> `RuleId`", "run (per rule)", "owned"),
                  _s("Tastemaker", "SDK", "RyoQlQuery::try_from", "`QueryText` -> `RyoQlQuery`", "run (per rule)", "owned"),
                  _s("Tastemaker", "SDK", "Glob::try_from", "`GlobSchema` -> `Glob`", "run (per glob)", "owned"),
                  _s("Tastemaker", "SDK", "Linter::lint", "`Vec<LintRequest>` (its rules keyed by `RuleId`, its corpus `Disk(Listed(paths))`)", "run (per round)", "requests moved"),
                  _s("SDK", "lint", "LintUseCase::lint", "`Vec<LintRequest>` -> `Vec<Result<LintReport, LintError>>`", "run (per round)", "moved"),
                  _s("SDK", "Tastemaker", "(answer)", "`LintReport { findings: Vec<Finding { rule, subject, key, place, columns }>, unread, unknowns, skipped }`", "run (per round)", "owned plain data")],
    },
}

MD_HEAD = """# Data flow: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.132 | the DAG of every crate's public interfaces and the three paths through them | closed |

## 1. Purpose

Prove the data flow of the rebuilt engine before any code is written. Owner: "we need to prove the data flow before we
commit." This page is generated by `checks/dataflow.py` (re-run after any sheet edit); the paths and the probe's source
are `checks/dataflow_paths.py`.

## 2. Scope

| In | Out |
|---|---|
| Every interface of every crate's api.txt, as one graph (section 5.4) | Bodies: the probe's are the stubs' `todo!()` |
| Three paths end to end: `ryo query run`, a ten-worker bench with a warm rerun, `tm check` through the SDK (section 7) | Performance figures (the gate pages) |
| The defects the proof found and their fixes (section 10) | |

## 3. Definitions

| Term | Meaning |
|---|---|
| Once per | run (one call of the edge), worker (one scheduler job), file, step (one rule step in one file) |
| Hand-off | owned (moved), borrowed (lent for the call), handle (an `Arc`, a table handle, a packed table) |
| Hot data | cells, columns, readers, the tree, a table handle: it stays in the store (PATTERN.md section 8) |
| Named points | where hot data may leave the store (gate-nocopy.md): carried tables packed (`Tables::pack`, then `Tables::renumber` at the coordinator; mechanisms.md M3, M4) for the cross-file phase, findings decoded before they leave lint, the cache written to disk as bytes |
| Composition probe | the crate `idiomatic-sh-ryo-probe` that `checks/stub-workspace.py` writes into the stub workspace |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| every crate's api.txt | None | contract reviewers; `checks/stub-workspace.py` (the probe) | interface |

How it is proved, three ways, cheapest first:

1. **The DAG** (section 5.4, `dataflow.dot`, `dataflow.mmd`): nodes and edges read from every api.txt; `dataflow.py` runs
   the checks of section 6.
2. **The paths** (section 7): each hand-off one row; `dataflow.py` checks every row's call and type against the listings.
3. **The composition probe** wires each path end to end through the listed factories, use cases and ports (lint's,
   execute's and the SDK user's bodies written as their callers would write them, against public items only),
   type-checked cold with `-D warnings`. A failure there is a contract defect, fixed in the sheets, never in the probe."""

MD_TAIL = """## 10. Decisions

The defects the proof found, each fixed.

"Found by": `dataflow.py` (its check) or the probe (the compiler's error on the generated
`idiomatic-sh-ryo-probe`). D1 to D19 are contract defects, each fixed in the sheets (api.txt, section 5, summary, work order); T1 to T4 were the tool's own
defects, fixed in `checks/` (each says why it was the tool, not a contract). Current state: every check passes, and the
probe type-checks cold with `-D warnings`, 0 errors, 0 warnings.

The paths and the probe carry the crate reviews' hand-overs: execute's `open` binds (`Bind::bind`), seeds the worker's
dictionary (`Dictionary::seeded`) and prepares the screens per worker (`PrepareScreensUseCase`; mechanisms.md M8, M12,
M14); the screen runs twice per file (M15); lint hands its host tables as `&dyn HostTables` and decodes through
`ScanScratch::symbols`; `receive` takes the scratch shared; `query run` composes `RowsUseCaseImpl` over
`WorkersToStartUseCaseImpl`; the edges inject `LocateService`, `BindService` and `SpreadUseCaseImpl` and implement lint's
`RefusalPort` over their validate use case."""

# each defect: where, what, found by, the fix (the lines to write); `open` marks one that needs an owner's or sheet owner's call
DEFECTS = [
    ("D1", "application/execute, application/project", "A table handle leaves its store. `CrossFileUseCase::cross_file` answers `CrossFileAnswers<S>` whose `RuleAnswer::Rows { table: S::Table }` belongs to a cross-file job's store, and takes `CrossFileRequest.hosted: &[S::Table]` made in a scan job's store; lint holds no store to read either, and both stores are gone when the jobs end. The project sheet already says these hold packed tables.", "dataflow.py (hot data); probe E0599, E0271", "execute: `pub enum ryo_execute::RuleAnswer<T>` with `Rows { table: T, partial }`, `RuleOutcome<S>.answer: ryo_execute::RuleAnswer<S::Table>`; project: `CrossFileAnswer<S>.answer: ryo_execute::RuleAnswer<S::Packed>`, `CrossFileRequest.hosted: &'r [S::Packed]` (lint packs the host tables in the job that made them, as `receive` packs carried tables). Recheck after the audit: it changes this hand-over.", "applied (re-checked: the answer half settled by mechanisms.md M1; `hosted: &[S::Packed]` applied)"),
    ("D2", "domain/operators, application/execute", "`Run::run(&self, &PreparedProgram, PlanNodeId, &mut FileBuffers<S>, &mut impl PlanInputs, &mut impl Resources)`: the file's facts are filled into the worker's store, which `FileBuffers` owns (`FileBuffers::store(&mut self)`), so execute cannot lend `PlanInputs::Input<'a>` readers of that store while it hands `&mut FileBuffers` to `run` (the same holds for the screen's `ScreenFile::facts` before `run`, which is fine, and for the operators' own writes during `run`, which is not).", "probe E0499", "Recommended: `PlanInputs` answers table handles, not readers (`FactRows<S::Table>`, `HeldRows<S::Table>`, `PlanInputs<S>`), and `run` makes each reader itself from the buffers' store between its writes (`Tables::read`, `Copy`, per step); one store, no alias, the per-cell read still static. Alternatives: (b) `FileBuffers` holds the fact tables and `PlanInputs` names them; (c) the run takes the store split from its buffers. Needs the operators and execute owners.", "Accepted (owner: sure.): applied (DECISIONS.md domain/operators 8)"),
    ("D3", "domain/plan", "`RuleId` has no `Clone` and no order: lint copies the id into every `Finding`, and `LintRequest.rules: BTreeMap<RuleId, Rule>` needs `Ord` to be built.", "probe E0308 (clone of a reference), E0277", "`impl core::clone::Clone for ryo_plan::RuleId`, `impl core::cmp::PartialEq ..`, `Eq`, `PartialOrd`, `Ord` (the tip derives them).", "applied"),
    ("D4", "outbound/cache", "`KeptKey`'s derives are stated only in a tag; `KeptScope.files: BTreeMap<KeptKey, KeptRecord>` cannot be filled or searched.", "probe E0277 (x3)", "impl lines for `Clone`, `PartialEq`, `Eq`, `PartialOrd`, `Ord` on `ryo_cache::KeptKey` (stated only in a tag).", "applied"),
    ("D5", "domain/relations", "`Relation` is neither `Copy` nor `Clone`: nothing can take one out of `WalkEngine::projections() -> &'static [Relation]` or `Screens::asked_first()` to build a `RelationOffer`, a `FilledRead` or a fill call.", "probe E0507 (x2)", "`impl core::clone::Clone for ryo_relations::Relation`, `impl core::marker::Copy for ryo_relations::Relation`.", "applied"),
    ("D6", "outbound/language", "`FilePath` is opaque with no constructor and no reader: lint cannot make the `SourcePath` of a listed file, and Tastemaker cannot list a file (`CorpusListing::Listed(Vec<FilePath>)`).", "probe E0609, E0423", "`pub struct ryo_language::FilePath(pub Box<str>)` (the tip's, domain/files/types.rs:5).", "applied"),
    ("D7", "outbound/language", "`Symbols` has no constructor: execute must hand `&mut Symbols` to `NumberedReader::visit` (and project to `LanguagePort::project`).", "probe E0277", "`impl core::default::Default for ryo_language::Symbols` (the tip derives it; executor check_session.rs:938 calls `Symbols::default()`).", "applied"),
    ("D8", "outbound/language", "`GivenProjectInventory` has no constructor; the edges' `given_corpus` composes `memory(given, GivenProjectInventory::default())` (cli sheet 5).", "dataflow.py (no producer); probe E0277", "`impl core::default::Default for ryo_language::GivenProjectInventory` (the tip derives it).", "applied"),
    ("D9", "domain/programs", "`PackSource.fragments: &[FragmentText]`: lint holds a query's `QueryModuleCatalog` (`RyoQlQuery::modules()`, opaque) and has no way to its fragment texts.", "probe E0560", "`pub struct ryo_programs::PackSource<'a> { pub modules: &'a ryo_ryoql::QueryModuleCatalog, pub rules: &'a [RuleSource<'a>] }`: the load parses it with `Parse::modules(&QueryModuleCatalog)`.", "applied"),
    ("D10", "edges/sdk", "Tastemaker cannot make a `RuleId`, a `RyoQlQuery` or a `Glob` through the SDK: their `TryFrom` inputs (`WrittenText`, `QueryText`, `GlobSchema`) are not re-exported, and a pinned user depends on the SDK alone.", "probe E0425 (x3)", "`pub use ryo::linter::WrittenText = ryo_plan::WrittenText`, `pub use ryo::linter::GlobSchema = ryo_corpus::GlobSchema`, `pub use ryo::query::QueryText = ryo_ryoql::QueryText`.", "applied"),
    ("D11", "outbound/language", "`link(name, build, W: WalkEngine, P: ProjectEngine)`: a language hands its `ProjectUseCase` value, but no listed impl makes it a `ProjectEngine`.", "probe E0277; dataflow.py (unimplemented, unreached `ProjectUseCase`)", "`impl<P: ryo_language::inbound::use_cases::project::interface::ProjectUseCase, I: ryo_measure::instruments::interface::Instruments> ryo_language::ProjectEngine for ryo_language::LinkedProject<P, I>` in FACTORIES, made by `LinkedProject::new(P, I)` (the language's project use case and the kit; outbound/language/spec.md section 9); the probe links through `LinkedProject::new`. [restated; was the blanket `impl<P: ProjectUseCase> ProjectEngine for P` (the tip's project/service.rs:118), now under NO LONGER PUBLIC]", "applied"),
    ("D12", "outbound/language", "`ProjectToRead` is opaque: project's population cannot call `LanguagePort::project` or `project_entries` (path b's cross-file phase). `Repository` is listed as a struct but is the tip's two-case enum; `ManifestFile` has no fields.", "dataflow.py (no producer)", "the tip's fields (core outbound/language/types.rs:114) in the language's words: `{ root: &'a RootPath, repository: Repository, search_scope: &'a ProjectSearchScope, given_inventory: &'a GivenProjectInventory, observed_entries: &'a ObservedEntries, manifests: &'a [ManifestFile], files: &'a [FilePath], notes: &'a [Bytes], wanted: &'a [ryo_relations::Relation] }` (`files` was corpus' `CorpusInput`, which language may not import; `notes` one `Bytes` per file, empty when none, as `CrossFileSink::notes`); `pub enum ryo_language::Repository { Disk, Given }`; `ManifestFile { pub path: FilePath, pub text: ManifestText }`; `ObservedEntries(pub std::sync::Arc<[EntryObservation]>)`. Needs the language sheet owner.", "Accepted (owner: sure.): applied (DECISIONS.md outbound/language 10)"),
    ("D13", "outbound/language, domain/relations, languages, inbound/lint", "Interfaces with no named implementation. Each is implemented privately; the listings do not say where, so the DAG cannot reach them.", "dataflow.py (unimplemented, 15)", "`# IMPLEMENTS` comment lines (execute's form): language: `ryo_language::FactSource`, `ryo_language::NumberedReader`, `ryo_language::FileVisit` (the numbered walk, tip walk/numbered.rs:113, :145; fillers/types.rs:329), `ryo_relations::Rows` (the fill's columns writer, fillers/types.rs:282); relations: `ryo_relations::RowWriter` (blanket over every writer of all the catalog's rows, relations/types.rs:266), `ryo_relations::Term` (each terms set), `ryo_relations::RelationsItem` (each `<Relation>` item); languages: `ryo_language::IdentifierTest`, `ryo_language::FillItem`, `ryo_language::KeyedFillItem`, `ryo_language::ManifestItem`, `ryo_language::declared::Manifest` (through `fills!`, `reads!`), `ryo_language::ExpectedRow` (fixtures); lint: `ryo_language::FileProject` (lint's repository view over its corpus value: lint builds both `ScanFile.observe` and `ProjectInputs.observe`; corpus sheet 5b hands the bridge to execute, which never holds the corpus value).", "applied"),
    ("D14", "languages, application/execute, edges/cli, domain/relations", "Use cases reached by no edge: their callers call them privately and say so nowhere.", "dataflow.py (unreached, 28)", "`# CALLS` comment lines: languages: the language author library (`Builders` .. `Trees`) and `ryo_tree::TreeWrite`; execute: `ryo_relations::Terms` (per cell, as a held unit service) and `ryo_tree::Locate` (places found while the tree is lent), to confirm; cli: `ryo_relations::Cells` (`Cells::location`). `ryo_relations::Description` has had no caller since describe was dropped: an owner call (contracts are not dead code: flagged, not removed).", "Accepted (owner: sure.): applied (DECISIONS.md domain/relations 7; `# CALLS` lines); `Description`'s callers found by the rerun (D17)"),
    ("D15", "application/execute, inbound/lint", "Host text cells: `ScanScratch::parts().symbols` is `&Dictionary`, so lint cannot intern a host row's text into the worker's layer when it makes the request's host tables in `scratch.store()` (the probe makes number cells only).", "probe (written around it)", "Either `ScratchParts.symbols: &mut Dictionary`, or lint interns every host word before the load so it is in `Programs::symbols()`. Needs the execute and lint owners.", "Accepted (owner: sure.): applied (DECISIONS.md application/execute 13)"),
    ("D16", "outbound/language", "The language author library takes values no listed call makes: `Elements` (`ElementReads`, `Decoded`, `Shapes::prepare_shapes`, `Builders::table_builder`), `RetainedKeyIndex` (`Keys`), `ShapeIndex` (`Shapes`), `Lossless` (`Trees::lossless_*`, `fill_to`).", "dataflow.py (no producer, 28)", "build 139's producers: `impl Default for Elements` (domain/elements/types.rs:138; rust walk/contract.rs:82 calls it), `impl<Class, Word> Default for RetainedKeyIndex<Class, Word>` (keys/types.rs:160), `impl Default for ShapeIndex` (shapes/types.rs:20), `Trees::lossless(&mut TableBuilder, Offset) -> Lossless` (the public `trees::lossless`, trees/service.rs:15, was under NO LONGER PUBLIC).", "applied"),
    ("D17", "domain/relations, application/screen, application/project", "`Description` reached by no edge: D14 flagged it as without a caller since describe was dropped, but build 139's executor calls it.", "dataflow.py (unreached)", "`# DATAFLOW` CALLS lines: screen (`class_of`, executor check_session/pairs.rs:87, moved to `prepare_screens`), project (`needs_notes`, check_session/project.rs:62, moved to `project_population`); relations' tag and decision 7 say it has callers.", "applied"),
    ("D18", "domain/operators, application/execute, application/project, domain/programs, inbound/lint", "`Profile` reached by no edge: its callers call it privately and say so nowhere.", "dataflow.py (unreached)", "`# DATAFLOW` CALLS lines with build 139's call sites: execute `scope` (check_session.rs:1561), project `enter`/`leave`/`flush` (project.rs:423-569, replay/batch.rs:676-810, closed_workers.rs:308), programs `query` (replay/batch.rs:236), lint `flush` (sdk lint/session/entry.rs:407).", "applied"),
    ("D19", "outbound/corpus, inbound/lint, edges/sdk, edges/cli", "The open Tastemaker finding: `plugin-schemas` flags corpus' `src/outbound/path_globs/schemas.rs`, which stands at no port of corpus since moved `PathGlobsPort` to lint. The schema alone cannot move: `Glob`'s field is private, and `Glob` sits with the calls that compile it, which corpus cannot keep without naming lint (a cycle).", "Tastemaker (stubs-specs.tsv row 58)", "the path globs move whole to lint: `Glob`, `GlobSchema`, `GlobRefusal`, `PathGlobs`, `ListedNumber`, `PathGlobsError`, the `TryFrom` in lint's `src/outbound/path_globs/schemas.rs`, the globset adapter behind `ryo_lint::outbound::path_globs::factory::globset() -> impl PathGlobsPort` (build 139's `PathFilter`, unchanged; perf row 55 now lint's); corpus' `PathGlobsUseCase` folds into the port; 15 moves and 11 tests rows to lint's work order; the SDK re-exports from lint; `nu-hex-lint` lists `plugins = [\"path_globs\"]`.", "applied"),
    ("T1", "checks/dataflow.py", "A `CALLS`/`IMPLEMENTS` comment read only its next line, so the languages' five-line CALLS paragraph lost three lines (the author library and `TreeWrite` unreached).", "the rerun (unreached, 16)", "read the next comment line and every indented line (a `#` and three spaces) after it. A tool defect: the listing says it.", "fixed"),
    ("T2", "checks/dataflow.py", "A crate's private body (`<lib> (private)`, its CALLS and IMPLEMENTS) was reached only through a listed adapter, so a crate with none (the command line, the nine languages) left its CALLS unreached (`Cells`, the author library).", "the rerun (unreached)", "a crate's factories and entries reach its body: a factory's value and an edge's entry run the crate's private code. A tool defect: the CALLS lines were on the listings.", "fixed"),
    ("T3", "checks/dataflow.py", "The hot-data check failed `PlanInputs::{facts, frontier, hosted, observation}` for answering `S::Table` with no store beside it: D2's accepted design (owner: sure.), where the store is `Run::run`'s sibling parameter (`&mut FileBuffers<S>`), which a per-signature check cannot see from the trait's method.", "the rerun (hot data, 4)", "a named point: per-worker inputs whose handle belongs to the store `run` holds in the same call. A tool defect: D2 is accepted and the probe proves it type-checks without an alias.", "fixed"),
    ("T4", "checks/dataflow_paths.py", "The probe was still written to the pre-D2 `PlanInputs` (`type Input<'a>`, readers lent beside `&mut FileBuffers`): 6 errors (E0107, E0220, E0437).", "probe", "the probe's execute body implements `PlanInputs<Store>` with handles (`FileInputs`) and lends the screen a reader before `run` takes the buffers; the compositions name lint's `globset()` (D19). A tool update to accepted listings, not a contract defect.", "fixed"),
]

# ------------------------------------------------------------------ the probe crate's source
PROBE = r'''//! idiomatic-sh-ryo-probe: the composition probe of the data-flow proof (bead ryo-fmx3.1.13.23.4.132). Generated by
//! checks/stub-workspace.py from checks/dataflow_paths.py; throwaway. Each path is wired end to end through the listed
//! factories, use cases and ports, written against public items only; bodies are the stubs' `todo!()`.
use std::sync::Arc;

/// A call's value, for a type check only.
pub fn got<T, E>(r: Result<T, E>) -> T { match r { Ok(t) => t, Err(_) => todo!() } }

// ---------------------------------------------------------------- the edges' marker types (sheets 5j)
pub type Kit = ryo_measure::instruments::service::InstrumentsOff;  // SIMPLER 29 Nov (owner: "simplify it"): was `AllOff`; the alias keeps its local name
/// PROFILING 29 Nov: the kit every service takes through `new`; PRODUCT-ALLOFF 29 Nov (owner, on O8: "wrong"): `AllOff` (SIMPLER 29 Nov: `InstrumentsOff`) in the
/// product and every gate image, every slot Off, RunCounters included
pub fn kit() -> Kit {
    ryo_measure::instruments::service::InstrumentsOff::new()
}
pub type Ops = ryo_operators::operator_catalog::service::OperatorCatalogService<Kit>;
pub type Cmp = ryo_operators::compare::service::CompareService<Kit>;
pub type Kn = ryo_operators::kernels::service::KernelsService<Cmp, Kit>;
pub type Prep = ryo_operators::prepare::service::PrepareService<Kit>;
pub type RunS = ryo_operators::run::service::RunService<Kn, ryo_operators::stops::service::StopsService<Kit>, Kit>;
pub struct SynEnv;
impl ryo_ryoql::syntax::service::SyntaxEnv for SynEnv { type Instruments = Kit; }
pub type Syn = ryo_ryoql::syntax::service::SyntaxService<SynEnv>;
pub struct LwEnv;
impl ryo_plan::lower::service::LowerEnv for LwEnv {
    type Compare = Cmp;
    type Catalog = ryo_relations::CatalogService;
    type Operators = Ops;
    type Passes = ryo_plan::passes::service::PassesService<Kit>;
    type Partition = ryo_plan::partition::service::PartitionService<Kit>;
    type Instruments = Kit;
}
pub type Lw = ryo_plan::lower::service::LowerService<LwEnv>;
/// OPT-IN 29 Nov (owner: "they can turn it on if they want sure but the default must not be that"): an SDK user opts in by
/// depending on `ryo_profile` and passing one of its adapters to `Linter::instrumented`; the default `Linter::new` passes
/// `InstrumentsOff`. ADAPTERS 29 Nov (owner: "feature flags should be different adapters passed in"): any adapter, here every tool
/// at once. LAYOUT 29 Nov (nu-hex 0.4.0, tm-entries.md 10d): each adapter is built by the `instruments` port's factory.
/// ON-ADAPTER 29 Nov (owner: "simplify it"; "No, no exception"): every tool at once is the tenth adapter, built by
/// `factory::on(TraceFile)` (was the application service `InstrumentsOnService` over the nine factories, nine type parameters).
pub fn opt_in(languages: ryo::linter::Languages, pool: ryo::linter::WorkerPool, cache: std::path::PathBuf) -> ryo::linter::Linter {
    let trace_file = ryo_profile::outbound::instruments::types::TraceFile(std::env::temp_dir().join("ryo-trace.json"));
    let every_tool = ryo_profile::outbound::instruments::factory::on(trace_file);
    ryo::linter::Linter::instrumented(languages, pool, got(ryo::linter::cache::at(cache)), every_tool, ryo::linter::report::check_session_line())  // FLAGS 29 Nov: F1, F5
}
pub fn lower_service() -> Lw {
    Lw::new(Cmp::new(kit()), <ryo_relations::CatalogService as Default>::default(), Ops::new(kit()),
            ryo_plan::passes::service::PassesService::new(kit()), ryo_plan::partition::service::PartitionService::new(kit()), kit())
}
pub struct LdEnv;
impl ryo_programs::load::service::LoadEnv for LdEnv {
    type Parse = ryo_ryoql::parse::service::ParseService<Syn, Kit>;
    type Lower = Lw;
    type Prepare = Prep;  // L24: the rule's own load-time plan, prepared once at load
    type Instruments = Kit;
}
pub type Ld = ryo_programs::load::service::LoadService<LdEnv>;
pub struct BdEnv;
impl ryo_programs::bind::service::BindEnv for BdEnv { type Lower = Lw; type Prepare = Prep; type Instruments = Kit; }
pub type Bd = ryo_programs::bind::service::BindService<BdEnv>;
pub struct CkEnv;
impl ryo_ryoql::check::service::CheckEnv for CkEnv { type Syntax = Syn; type Catalog = ryo_relations::CatalogService; type Operators = Ops; type Instruments = Kit; }
pub type Ck = ryo_ryoql::check::service::CheckService<CkEnv>;
/// RECHECK-SHARED 29 Nov (N52): the store takes its column pool and the kit through `new`
pub type Pool = ryo_store::domain::column_pool::service::ColumnPoolService;
pub type Stores = ryo_store::Stores<Pool, Kit>;
pub type Store = ryo_store::Store<Pool, Kit>;
pub type Screen = ryo_screen::inbound::use_cases::screen::use_case::ScreenUseCaseImpl<ryo_screen::domain::clauses::service::ClausesService<Kit>, ryo_screen::domain::witness_run::service::WitnessRunService<Kit>, Kit>;
pub type Prices = ryo_screen::inbound::use_cases::prepare_screens::use_case::PrepareScreensUseCaseImpl<ryo_screen::domain::price::service::PriceService<Kit>, Cmp, Kit>;  // L47
pub struct ScanEnvM;
impl ryo_execute::inbound::use_cases::scan::use_case::ScanEnv for ScanEnvM {
    type Stores = Stores;
    type ScreeningPass = ryo_execute::domain::screening_pass::service::ScreeningPassService<Screen, Kit>;
    type Run = RunS;
    type Bind = Bd;
    type PrepareScreens = Prices;
    type Locate = ryo_tree::LocateService<Kit>;  // RECHECK-SHARED 29 Nov: N49: `Locate` is crossed per file, so its service takes the kit
    type Instruments = Kit;
}
pub type Ex = ryo_execute::inbound::use_cases::scan::use_case::ScanUseCaseImpl<ScanEnvM>;
pub type Rv = ryo_cross_file::inbound::use_cases::receive::use_case::ReceiveUseCaseImpl<Kit>;
/// the cross-file environment, generic over the budget: `UnboundedBudget` at the lint edge, lint's `resident_memory` (an
/// opaque `impl RuleBudget`, so the marker takes it as a parameter the compiler infers) at the rows edge (ledger L55)
pub struct CfEnvM<B>(core::marker::PhantomData<fn() -> B>);
impl<B: ryo_cross_file::domain::budget::interface::RuleBudget + 'static> ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileEnv for CfEnvM<B> {
    type Stores = Stores;
    type Locate = ryo_tree::LocateService<Kit>;  // RECHECK-SHARED 29 Nov: N49: `Locate` is crossed per file, so its service takes the kit
    type Run = RunS;
    type Spread = ryo_cross_file::domain::spread::service::SpreadService<Kit>;
    type Budget = B;  // FLAGS 29 Nov: F6
    type Instruments = Kit;
}
pub type Unbounded = ryo_cross_file::domain::budget::service::UnboundedBudget;
pub type Cf = ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileUseCaseImpl<CfEnvM<Unbounded>>;
pub type Sp = ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl<Kit>;  // L51
pub struct LintEnvM<B>(core::marker::PhantomData<fn() -> B>);
impl<B: ryo_cross_file::domain::budget::interface::RuleBudget + 'static> ryo_lint::inbound::use_cases::lint::use_case::LintEnv for LintEnvM<B> {
    type Scan = Ex; type Receive = Rv; type CrossFile = ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileUseCaseImpl<CfEnvM<B>>;
    type Spread = Sp; type Instruments = Kit;
}
pub type Lint = ryo_lint::inbound::use_cases::lint::use_case::LintUseCaseImpl<LintEnvM<Unbounded>>;
pub type Ports = ryo_lint::inbound::use_cases::lint::use_case::LintPorts<LintEnvM<Unbounded>>;

/// the edge's refusal adapter (the SDK's `SdkRefusal`, the command line's `CliRefusal`): lint's `RefusalPort` over validate
pub struct EdgeRefusal { pub validate: ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl<Kit> }
impl ryo_lint::RefusalPort for EdgeRefusal {
    fn refusal(&self, query: ryo_ryoql::RyoQlQuery, hosted: &[ryo_relations::HostedRelation]) -> ryo_lint::Refusal {
        use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase as _;
        let request = ryo_validate::ValidateRequest { observations: Vec::new(), text: query, hosted: hosted.to_vec() };
        let whole = ryo_ryoql::QuerySpan { start: ryo_ryoql::ByteOffset(0), end: ryo_ryoql::ByteOffset(request.text.root().0.len()) };
        match self.validate.validate(request) {
            // build 139's edge (sdk session/entry.rs:200-203): every refusal is `Rule` (Catalog has no variant here); an
            // `UnknownKind` is spanned as build 139's SDK printed it (query/validate/schemas.rs:229-260); L87
            Err(ryo_validate::ValidateError::Refused { error } | ryo_validate::ValidateError::Uncompilable { error }) => ryo_lint::Refusal::Spanned(error),
            Err(ryo_validate::ValidateError::UnknownKind { reason, origin }) => {
                let invalid = |span| ryo_ryoql::CheckError::Invalid { span, message: reason.clone() };
                let root = ryo_ryoql::QuerySourceId::from(ryo_ryoql::QueryView("<query>"));
                let error = match origin {
                    ryo_ryoql::Attribution::Located(origin) if origin.source_id != root || !origin.trace.sites().is_empty() =>
                        ryo_ryoql::CheckError::Located { error: Box::new(invalid(origin.span)), origin },
                    ryo_ryoql::Attribution::Located(_) | ryo_ryoql::Attribution::Unlocated => invalid(whole),
                };
                ryo_lint::Refusal::Spanned(ryo_ryoql::RefusedQuery::from(error))
            }
            Ok(_) => ryo_lint::Refusal::Unspanned,
        }
    }
}

/// the edge's validate use case (`query validate`, and the refusal adapter's)
pub fn compose_validate(port: Arc<dyn ryo_language::LanguagePort>) -> ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl<Kit> {
    let check = Ck::new(Syn::new(kit()), <ryo_relations::CatalogService as Default>::default(), Ops::new(kit()), kit());  // L29
    let lower = lower_service();
    ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl::new(ryo_validate::inbound::use_cases::validate::use_case::ValidatePorts {
        check: Arc::new(ryo_validate::outbound::check::factory::ryoql(check)),
        judge: Arc::new(ryo_validate::outbound::judge::factory::plan(lower)),
        language: port,
        instruments: kit(),
    })
}

// ---------------------------------------------------------------- the edge's composition (SDK `Linter::new`, cli `query run`)
pub fn compose_ports<B: ryo_cross_file::domain::budget::interface::RuleBudget + 'static>(languages: ryo_language::Languages,
                     scheduler: Arc<dyn ryo_scheduler::SchedulerPort>, workers: ryo_scheduler::WorkerCount,
                     kept_run: Arc<dyn ryo_lint::KeptRunPort>, budget: B) -> ryo_lint::inbound::use_cases::lint::use_case::LintPorts<LintEnvM<B>> {
    let port: Arc<dyn ryo_language::LanguagePort> = Arc::new(ryo_language::outbound::language::factory::linked(languages, kit()));
    let stores = Stores::new(Pool::new(), kit());
    let load = Ld::new(ryo_ryoql::parse::service::ParseService::new(Syn::new(kit()), kit()), lower_service(), Prep::new(kit()), kit());  // L24, L29
    let bind = Bd::new(lower_service(), Prep::new(kit()), kit());
    let refusal = EdgeRefusal { validate: compose_validate(Arc::clone(&port)) };
    ryo_lint::inbound::use_cases::lint::use_case::LintPorts {
        languages: Arc::clone(&port),
        load: Arc::new(ryo_lint::outbound::load::factory::programs(load)),
        // PICKS 29 Nov (pick 4): the population's cells in the store; lint holds the use case directly (no `PopulationPort`)
        population: Arc::new(ryo_cross_file::inbound::use_cases::project_population::use_case::ProjectPopulationUseCaseImpl::new(Arc::clone(&port),
                stores.clone(), kit())),
        scan: Ex::new(ryo_execute::domain::screening_pass::service::ScreeningPassService::new(Screen::new(ryo_screen::domain::clauses::service::ClausesService::new(kit()), ryo_screen::domain::witness_run::service::WitnessRunService::new(kit()), kit()), kit()),
                      RunS::new(Kn::new(Cmp::new(kit()), kit()), ryo_operators::stops::service::StopsService::new(kit()), kit()),
                      stores.clone(), bind, Prices::new(ryo_screen::domain::price::service::PriceService::new(kit()), Cmp::new(kit()), kit()),  // L47
                      ryo_tree::LocateService::new(kit()), kit()),
        receive: Rv::new(kit()),
        cross_file: ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileUseCaseImpl::new(port, stores, RunS::new(Kn::new(Cmp::new(kit()), kit()), ryo_operators::stops::service::StopsService::new(kit()), kit()), ryo_tree::LocateService::new(kit()), ryo_cross_file::domain::spread::service::SpreadService::new(Arc::clone(&scheduler), workers, kit()), budget, kit()),  // L39, L55
        disk_corpus: Box::new(|root: &ryo_language::RootPath, given: Vec<ryo_corpus::CorpusFile>| -> Box<dyn ryo_corpus::outbound::corpus::interface::CorpusPort> {
            // FIXES 29 Nov (pick 5's fix applied to corpus): the corpus's own port, boxed; no lint wrapper
            Box::new(ryo_corpus::outbound::corpus::factory::ignore(
                ryo_language::RootPath(root.0.clone()), given, ryo_corpus::SkippedDirectories(Vec::new()), kit()))
        }),
        given_corpus: Box::new(|given: Vec<ryo_corpus::CorpusFile>| -> Box<dyn ryo_corpus::outbound::corpus::interface::CorpusPort> {
            Box::new(ryo_corpus::outbound::corpus::factory::memory(
                given, <ryo_language::GivenProjectInventory as Default>::default(), kit()))
        }),
        globs: Arc::new(ryo_lint::outbound::path_globs::factory::globset()),
        kept_run,  // FLAGS 29 Nov: F4: the injected kept-run adapter
        session_report: Arc::new(ryo_lint::outbound::session_report::factory::off()),  // FLAGS 29 Nov: F1
        refusal: Arc::new(refusal),
        spread: Sp::new(Arc::clone(&scheduler), workers, kit()),
        scheduler,
        workers,
        instruments: kit(),
    }
}
pub fn compose(languages: ryo_language::Languages, scheduler: Arc<dyn ryo_scheduler::SchedulerPort>,
               workers: ryo_scheduler::WorkerCount, kept_run: Arc<dyn ryo_lint::KeptRunPort>) -> Lint {
    ryo_lint::inbound::use_cases::lint::use_case::LintUseCaseImpl::new(compose_ports(languages, scheduler, workers, kept_run, Unbounded::new()))
}

/// A language crate's `linked()`: its walk and its project contract linked into one connection.
pub fn link_python(name: ryo_relations::LanguageName, build: ryo_language::LanguageBuild) -> ryo_language::LanguageConnection {
    ryo_language::LanguageConnection::new(name, build, got(ryo_language::NumberedWalk::new(ryo_python::fixtures::walk(kit()), kit())), ryo_language::LinkedProject::new(ryo_python::fixtures::contracts::pip(kit()), kit()))  // RECHECK-SHARED 29 Nov: A7: the fixtures take the kit
}

// ---------------------------------------------------------------- path (a): `ryo query run` on one Python file
pub fn a_query_run(root: std::path::PathBuf, queries: Vec<ryo_ryoql::RyoQlQuery>) -> Result<ryo_lint::RunReport, ryo_lint::LintError> {
    use ryo_scheduler::inbound::use_cases::workers_to_start::interface::WorkersToStartUseCase as _;
    let machine = ryo_scheduler::inbound::use_cases::workers_to_start::use_case::WorkersToStartUseCaseImpl::new(ryo_scheduler::WorkerCount(10), kit());
    let workers = machine.workers_to_start(ryo_scheduler::WorkersAsked(0));
    let scheduler: Arc<dyn ryo_scheduler::SchedulerPort> =
        Arc::new(ryo_scheduler::outbound::scheduler::factory::rayon(ryo_scheduler::WorkerCount(workers.0), kit()));
    let kept_run: Arc<dyn ryo_lint::KeptRunPort> = Arc::new(ryo_lint::outbound::kept_run::factory::off());  // FLAGS 29 Nov: F4 (was the discarding cache)
    let budget = ryo_lint::outbound::budget::factory::resident_memory(ryo_lint::outbound::memory::factory::sysinfo(ryo_lint::MemoryBudget::Machine));
    let lint = compose_ports(ryo_language::Languages(vec![got(ryo_python::linked(kit()))]), scheduler, workers, kept_run, budget);
    let memory: Arc<dyn ryo_lint::MemoryPort> = Arc::new(ryo_lint::outbound::memory::factory::sysinfo(ryo_lint::MemoryBudget::Machine));
    let rows: Box<dyn ryo_lint::inbound::use_cases::rows::interface::RowsUseCase> = Box::new(
        ryo_lint::inbound::use_cases::rows::use_case::RowsUseCaseImpl::new(ryo_lint::inbound::use_cases::rows::use_case::RowsPorts { lint, memory }));
    rows.rows(ryo_lint::RunRequest { root, queries, limit: ryo_lint::RowLimit::DEFAULT })
}

// ---------------------------------------------------------------- lint's body, as lint writes it (paths a, b, c)
/// The collection's bridge lint hands the population (`ProjectInputs.observe`): its corpus value alone, as build 139's
/// `physical` (project.rs:470-473; ledger L80)
pub struct Repository<'c> { pub corpus: &'c dyn ryo_corpus::outbound::corpus::interface::CorpusPort, pub scope: ryo_language::ProjectSearchScope }
impl ryo_language::FileProject for Repository<'_> {
    fn entry(&self, path: &std::path::Path) -> ryo_language::ObservedEntryState {
        self.corpus.observe_entry(ryo_language::SourcePath(path.to_str().unwrap_or_default()))
    }
    fn search_scope(&self) -> &ryo_language::ProjectSearchScope { &self.scope }
}

/// The walk's bridge lint hands each file (`ScanFile.observe`): a path given beside the disk answers `File` and a prefix of
/// one `Directory` first, then the corpus, as build 139's `Environment::entry` (project.rs:637-646; ledger L80, corpus C5)
pub struct WalkRepository<'c> { pub corpus: &'c dyn ryo_corpus::outbound::corpus::interface::CorpusPort,
                                pub supplied: std::collections::BTreeSet<String>, pub scope: ryo_language::ProjectSearchScope }
impl ryo_language::FileProject for WalkRepository<'_> {
    fn entry(&self, path: &std::path::Path) -> ryo_language::ObservedEntryState {
        let Some(text) = path.to_str() else { return ryo_language::ObservedEntryState::Unknown };
        if self.supplied.contains(text) { return ryo_language::ObservedEntryState::File; }
        let prefix = format!("{text}/");
        if self.supplied.range(prefix.clone()..).next().is_some_and(|given| given.starts_with(&prefix)) {
            return ryo_language::ObservedEntryState::Directory;
        }
        self.corpus.observe_entry(ryo_language::SourcePath(text))
    }
    fn search_scope(&self) -> &ryo_language::ProjectSearchScope { &self.scope }
}

/// One request's host tables, as lint implements execute's `HostTables` over the request's `HostRelation`s
pub struct RequestHosts { pub shapes: Vec<ryo_table::Shape> }
impl ryo_execute::HostTables for RequestHosts {
    fn shapes(&self) -> &[ryo_table::Shape] { &self.shapes }
    fn fill(&self, _number: ryo_operators::HostedNumber, _words: &mut ryo_symbols::Dictionary, fill: &mut dyn ryo_table::TableFill) {
        let column = fill.take();
        fill.column(column);
    }
}

/// step 1: the root's corpus value and its listed paths, once per root
pub fn l1_corpus(ports: &Ports, root: &ryo_language::RootPath) -> (Box<dyn ryo_corpus::outbound::corpus::interface::CorpusPort>, Vec<ryo_language::FilePath>) {
    let corpus = (ports.disk_corpus)(root, Vec::new());
    let inventory = got(corpus.inventory(ryo_corpus::CorpusListing::Walked));
    let mut paths = Vec::new();
    for input in inventory.0 {
        match input {
            ryo_corpus::CorpusInput::Available(ryo_corpus::CorpusEntry::Listed(path)) => paths.push(path),
            ryo_corpus::CorpusInput::Available(ryo_corpus::CorpusEntry::Stamped(entry)) => paths.push(entry.path),
            ryo_corpus::CorpusInput::ReadFailed { .. } | ryo_corpus::CorpusInput::Unreadable { .. } => {}
        }
    }
    (corpus, paths)
}

/// step 3: one load for the call; the linked languages (one per connection) are kept for the workers' binding
pub fn l3_languages(ports: &Ports) -> Vec<ryo_programs::LinkedLanguage> {
    ports.languages.kind_vocabularies().0.into_iter()
        .map(|vocabulary| ryo_programs::LinkedLanguage { vocabulary, supplies: Vec::new(), declares: Vec::new() })
        .collect()
}
pub fn l3_load(ports: &Ports, id: &ryo_plan::RuleId, rule: &ryo_lint::Rule, hosted: &[ryo_relations::HostedRelation],
               linked: &[ryo_programs::LinkedLanguage]) -> ryo_programs::LoadedRules {
    let text = ryo_ryoql::RuleText::Written(ryo_ryoql::QueryText(rule.query.to_string().into_boxed_str()));
    let rules = [ryo_programs::RuleSource { rule: id, role: ryo_plan::RuleRole::Emits, text: &text, parameters: &[], observes: &[] }];
    let packs = [ryo_programs::PackSource { modules: rule.query.modules(), rules: &rules }];
    ports.load.load(ryo_programs::LoadRequest { packs: &packs, hosted, languages: linked })
}

/// step 4: each language's screen offer (lint builds it; execute's `open` prepares the screens per worker, M14)
pub struct ScreenOffer { pub vocabulary: ryo_language::WalkVocabulary, pub offers: Vec<ryo_screen::RelationOffer> }
pub fn l4_screen_offers(ports: &Ports) -> Vec<ScreenOffer> {
    ports.languages.connections().iter().map(|connection| {
        let walk = connection.walk();
        let offers: Vec<ryo_screen::RelationOffer> = ryo_language::WalkEngine::projections(walk).iter()
            .map(|relation| ryo_screen::RelationOffer {
                relation: *relation,
                offered: ryo_screen::Offered {
                    numbered: ryo_screen::Numbering::Numbered,
                    expands: ryo_language::WalkEngine::includes_expansions(walk, *relation),
                    available: ryo_screen::Availability::Available,
                    absent: ryo_screen::Presence::Present,
                },
            })
            .collect();
        ScreenOffer { vocabulary: ryo_language::WalkEngine::vocabulary(walk), offers }
    }).collect()
}
pub fn l4_screen_language<'a>(offer: &'a ScreenOffer, connection: &ryo_language::LanguageConnection, language: ryo_language::LanguageNumber) -> ryo_screen::ScreenLanguage<'a> {
    ryo_screen::ScreenLanguage { language, kinds: &offer.vocabulary.kinds.0, fields: &offer.vocabulary.fields.0,
                                 words: ryo_language::WalkEngine::source_words(connection.walk()), relations: &offer.offers }
}

/// step 5: the project population (once per root) and each rule's files (once per rule)
pub fn l5_inputs<'a>(root: &'a ryo_language::RootPath, inventory: &'a [ryo_language::FilePath],
                     observe: &'a Repository<'a>) -> ryo_cross_file::ProjectInputs<'a> {
    ryo_cross_file::ProjectInputs { root, repository: ryo_language::Repository::Disk, root_check: ryo_cross_file::ProjectRoot::Usable,
                                    inventory, observe }
}
pub fn l5_population(ports: &Ports, programs: &ryo_programs::Programs, inputs: ryo_cross_file::ProjectInputs<'_>)
                     -> ryo_cross_file::ProjectPopulation<<Store as ryo_table::Tables>::Packed> {
    ports.population.project_population(programs, inputs)
}
pub fn l5_select(ports: &Ports, rule: &ryo_lint::Rule, paths: &[ryo_language::FilePath]) -> Vec<ryo_lint::ListedNumber> {
    let include = got(ports.globs.compile(&rule.include));
    let exclude = got(ports.globs.compile(&rule.exclude));
    let mut selected = Vec::new();
    ports.globs.select(paths, &[&include], &exclude, &mut selected);
    selected
}

/// a file's answers, decoded while the worker's dictionary is live (`ScanScratch::symbols`); what leaves is plain data
pub fn decode(scratch: &ryo_execute::ScanScratch<'_, Store>, answers: &ryo_execute::FileAnswers<Store>, rule: &ryo_plan::RuleId,
              findings: &mut Vec<ryo_lint::Finding>) {
    use ryo_symbols::Lookup as _;
    use ryo_table::{ColumnRead as _, TableRead as _};
    for outcome in &answers.rules {
        // MOVE 29 Nov (mechanisms.md M1): a rule's answer is the store's packed answer rows, read in place
        if let ryo_execute::RuleAnswer::Rows { rows, .. } = &outcome.answer {
            let reader = rows;
            let subject = reader.column(ryo_table::ColumnNumber(0)).at(ryo_table::RowNumber(0));
            let line = reader.column(ryo_table::ColumnNumber(1)).at(ryo_table::RowNumber(0));
            let column = reader.column(ryo_table::ColumnNumber(2)).at(ryo_table::RowNumber(0));
            let text = scratch.symbols().text(ryo_symbols::TextId(u32::try_from(subject.0).unwrap_or_default()));
            findings.push(ryo_lint::Finding {
                rule: rule.clone(),
                subject: ryo_lint::Slot::Is(ryo_lint::Cell::Text(ryo_lint::HostText(String::from_utf8_lossy(text.0).into()))),
                key: ryo_lint::FindingKey(Vec::new()),
                place: ryo_lint::Place::At { line: ryo_lint::Line(u32::try_from(line.0).unwrap_or_default()),
                                             column: ryo_lint::LineColumn(u32::try_from(column.0).unwrap_or_default()) },
                columns: Vec::new(),
            });
        }
    }
}

/// what one job hands back: plain findings and its hand-over (packed tables only)
pub struct JobOut { pub findings: Vec<ryo_lint::Finding>, pub handover: ryo_cross_file::Handover<Store> }

/// step 6, inside one job: open the worker with the job's rules (it fills the host tables; each language is bound over
/// the job's rules at its first file), then per file read, scan, decode, receive; close
pub fn l6_job(ports: &Ports, shared: &<Ex as ryo_execute::inbound::use_cases::scan::interface::ScanWorkers>::Shared<'_>, share: ryo_table::WorkerShare, corpus: &dyn ryo_corpus::outbound::corpus::interface::CorpusPort,
              files: &[ryo_corpus::CorpusEntry], rules: &[ryo_execute::EnabledRule], rule: &ryo_plan::RuleId,
              observe: &WalkRepository<'_>, population: &ryo_cross_file::ProjectPopulation<<Store as ryo_table::Tables>::Packed>, out: &mut JobOut) {
    use ryo_execute::inbound::use_cases::scan::interface::{ScanUseCase as _, ScanWorkers as _};
    use ryo_cross_file::inbound::use_cases::receive::interface::ReceiveUseCase as _;
    // FIXES 29 Nov (levers.md L7, row 13's seam): the worker opens over the call's shared part; it binds each language on its first file of it (M8)
    let paths = shared.paths;
    let job_rules: Vec<ryo_operators::RuleOrdinal> = rules.iter().map(|enabled| enabled.rule).collect();
    let mut scratch = ports.scan.open(shared, share, ryo_execute::JobRules(&job_rules));
    let mut answers = ryo_execute::FileAnswers { rules: Vec::new() };
    for (n, entry) in files.iter().enumerate() {
        let read = corpus.read(entry);
        let file = ryo_execute::ScanFile {
            file: ryo_relations::FileId(u32::try_from(n).unwrap_or_default()),
            path: ryo_language::SourcePath(paths[n].0),
            language: ryo_execute::FileLanguage::Claimed(ryo_language::LanguageNumber(0)),
            read: read.as_ref(),
            rules: ryo_execute::EnabledRules { selection: ryo_execute::SelectionNumber(0), rules },
            naming: ryo_language::LanguageNaming::Detected,
            observe,
            project_tables: population,
            project: ryo_execute::ProjectNotes::Unwanted,
        };
        let mut sink = out.handover.file();
        let _counters = got(ports.scan.scan(file, &mut scratch, &mut answers, &mut sink));
        decode(&scratch, &answers, rule, &mut out.findings);
        ports.receive.receive(sink, &scratch);
        answers.clear();
    }
    scratch.close();
}

/// step 6: the jobs over the scheduler, each with its own hand-over
pub fn l6_workers(ports: &Ports, programs: &ryo_programs::Programs, requirements: &ryo_screen::ScreenRequirements, linked: &[ryo_programs::LinkedLanguage], offers: &[ScreenOffer],
                  hosts: &RequestHosts, paths: &[ryo_language::FilePath], corpus: &dyn ryo_corpus::outbound::corpus::interface::CorpusPort,
                  shards: &[Vec<ryo_corpus::CorpusEntry>], rules: &[ryo_execute::EnabledRule], rule: &ryo_plan::RuleId,
                  observe: &WalkRepository<'_>, population: &ryo_cross_file::ProjectPopulation<<Store as ryo_table::Tables>::Packed>) -> Vec<JobOut> {
    let connections = ports.languages.connections();
    let screens: Vec<ryo_screen::ScreenLanguage<'_>> = offers.iter().zip(connections.iter()).enumerate().map(|(n, (offer, connection))| l4_screen_language(offer, connection, ryo_language::LanguageNumber(u32::try_from(n).unwrap_or_default()))).collect();
    let languages: Vec<ryo_execute::ScanLanguage<'_>> = connections.iter().zip(linked).zip(&screens)
        .map(|((connection, linked), screen)| ryo_execute::ScanLanguage { connection, linked, screen }).collect();
    let sources: Vec<ryo_language::SourcePath<'_>> = paths.iter().map(|path| ryo_language::SourcePath(&path.0)).collect();
    let ordinals: Vec<ryo_operators::RuleOrdinal> = rules.iter().map(|enabled| ryo_operators::RuleOrdinal(enabled.rule.0)).collect();
    let hosted: [&dyn ryo_execute::HostTables; 1] = [hosts];
    let mut outs: Vec<JobOut> = shards.iter()
        .map(|_| JobOut { findings: Vec::new(), handover: ryo_cross_file::Handover::new(programs) }).collect();
    let workers = ryo_table::Count(outs.len());
    let languages = &languages;
    let sources = &sources;
    let ordinals = &ordinals;
    let hosted = &hosted;
    // FIXES 29 Nov (levers.md L7): `share` once per call, before the jobs are spread; each job opens over `&shared`
    use ryo_execute::inbound::use_cases::scan::interface::ScanWorkers as _;
    let shared = ports.scan.share(ryo_execute::ScanInputs { programs, requirements, rules: ordinals, languages, paths: sources, hosted });
    let shared = &shared;
    let mut jobs: Vec<Box<dyn FnMut(ryo_scheduler::JobNumber) + Send + '_>> = outs.iter_mut().zip(shards)
        .map(|(out, files)| -> Box<dyn FnMut(ryo_scheduler::JobNumber) + Send + '_> {
            Box::new(move |_job: ryo_scheduler::JobNumber| {
                l6_job(ports, shared, ryo_table::WorkerShare(ryo_table::Count(workers.0)), corpus, files, rules, rule, observe, population, out);
            })
        })
        .collect();
    got(ports.scheduler.run(&mut jobs, ryo_scheduler::JobCount(u32::try_from(shards.len()).unwrap_or_default())));
    drop(jobs);
    outs
}

/// step 7: the cross-file run over the jobs' hand-overs; its answers are read in place, packed
pub fn l7_cross_file(ports: &Ports, programs: &ryo_programs::Programs, inputs: ryo_cross_file::ProjectInputs<'_>, paths: &[ryo_language::FilePath],
                     hosts: &RequestHosts, versions: &[ryo_corpus::FileVersion], outs: Vec<JobOut>, rule: &ryo_plan::RuleId) -> Vec<ryo_lint::Finding> {
    use ryo_cross_file::inbound::use_cases::cross_file::interface::CrossFileUseCase as _;
    use ryo_table::{ColumnRead as _, TableRead as _};
    let handovers: Vec<ryo_cross_file::Handover<Store>> = outs.into_iter().map(|out| out.handover).collect();
    let files: Vec<ryo_cross_file::RequestFile<'_>> = versions.iter().zip(paths).enumerate()
        .map(|(n, (version, path))| ryo_cross_file::RequestFile::Read { file: ryo_relations::FileId(u32::try_from(n).unwrap_or_default()),
                                                                     path: ryo_language::SourcePath(&path.0), version })
        .collect();
    let rules = [ryo_operators::RuleOrdinal(0)];
    let hosted: [&dyn ryo_execute::HostTables; 1] = [hosts];
    let requests = [ryo_cross_file::CrossFileRequest { inputs, rules: &rules, files: &files, hosted: &hosted }];
    let answers = got(ports.cross_file.cross_file(ryo_cross_file::CrossFileRun { programs, requests: &requests },  // FLAGS 29 Nov: F6: the budget is `CrossFileEnv::Budget`
                                                  ryo_cross_file::Handovers(handovers)));
    let mut findings = Vec::new();
    for answer in &answers.rules {
        if let ryo_execute::RuleAnswer::Rows { rows, words, .. } = &answer.answer {
            let subject = rows.column(ryo_table::ColumnNumber(0)).at(ryo_table::RowNumber(0));
            // L41: a cross-file answer is decoded through its own `AnswerWords`
            let text = match words.read().text(subject) { ryo_execute::AnswerWord::Known(known) => known.0.to_string(), ryo_execute::AnswerWord::Unknown => String::new() };
            findings.push(ryo_lint::Finding {
                rule: rule.clone(),
                subject: ryo_lint::Slot::Is(ryo_lint::Cell::Text(ryo_lint::HostText(text.into()))),
                key: ryo_lint::FindingKey(Vec::new()), place: ryo_lint::Place::Missing, columns: Vec::new(),
            });
        }
    }
    findings
}

/// step 8: the kept cache, written before `lint` returns
pub fn l8_keep(cache: &dyn ryo_cache::outbound::cache::interface::CachePort, scope: ryo_cache::KeptKey, version: &ryo_corpus::FileVersion, findings: &[ryo_lint::Finding]) {
    let mut kept = got(cache.read());
    let mut content = ryo_cache::KeyWriter::new();
    content.field(ryo_cache::KeyField(version.bytes.bytes().0));
    let mut record = ryo_cache::RecordWriter::new();
    record.number(ryo_cache::RecordNumber(u64::try_from(findings.len()).unwrap_or_default()));
    record.bytes(ryo_cache::RecordBytes(b"findings"));
    let mut files = std::collections::BTreeMap::new();
    files.insert(content.key(), record.record());
    kept.put(scope, ryo_cache::KeptScope { whole: ryo_cache::RecordWriter::new().record(), files });
    got(cache.keep(&kept));
}

/// FLAGS 29 Nov: F4: the kept-run adapter an edge injects (`cached` over the cache's `memory` or `file`; `kept_run::factory::off()` in a one-call process, owner D4)
pub fn l2_kept_run() -> Arc<dyn ryo_lint::KeptRunPort> {
    Arc::new(ryo_lint::outbound::kept_run::factory::cached(ryo_cache::outbound::cache::factory::memory(kit())))
}

/// step 2 on a warm run: the scope is kept; a file whose content key hits is replayed, not scanned
pub fn l2_replay(cache: &dyn ryo_cache::outbound::cache::interface::CachePort, rule_text: &[u8], version: &ryo_corpus::FileVersion) -> Vec<ryo_cache::RecordNumber> {
    let mut replayed = Vec::new();
    {  // FLAGS 29 Nov: F4: no `keeps()`; the cached kept-run adapter runs this body, the Off adapter answers `Missing`
        let kept = got(cache.read());
        let mut scope = ryo_cache::KeyWriter::new();
        scope.field(ryo_cache::KeyField(rule_text));
        let mut content = ryo_cache::KeyWriter::new();
        content.field(ryo_cache::KeyField(version.bytes.bytes().0));
        let content = content.key();
        if let ryo_cache::ScopeLookup::Found(found) = kept.find(&scope.key()) {
            if let Some(record) = found.files.get(&content) {
                let mut reader = ryo_cache::RecordReader::new(record);
                replayed.push(got(reader.number()));
                let _findings = got(reader.bytes());
            }
        }
    }
    replayed
}

/// path (a)'s answer: the headings from the rule's emit at its node of a worker's merged plan (`BoundPrograms`), the decoded rows
pub fn l9_rows_report(bound: &ryo_programs::BoundPrograms, findings: Vec<ryo_lint::Finding>) -> ryo_lint::RunReport {
    let emit = bound.emit(ryo_operators::RuleOrdinal(0));
    let shape = bound.plan().shape(ryo_operators::PlanNodeId(emit.node.0));
    let columns = shape.columns().iter().map(|column| ryo_lint::Heading(column.name.0.clone())).collect();
    let total = ryo_table::RowCount(findings.len());
    let rows = findings.into_iter().map(|finding| ryo_lint::Row(vec![finding.subject])).collect();
    let shown = ryo_table::RowCount(total.0);
    ryo_lint::RunReport { columns, rows, unread: Vec::new(), total, shown }
}

/// lint's whole body for one request, cold: steps 1 to 9 (paths a and b; path c inside `Linter::lint`)
pub fn b_cold(ports: &Ports, cache: &dyn ryo_cache::outbound::cache::interface::CachePort, root: &ryo_language::RootPath, id: &ryo_plan::RuleId, rule: &ryo_lint::Rule) -> Vec<ryo_lint::Finding> {
    let (corpus, paths) = l1_corpus(ports, root);
    let linked = l3_languages(ports);
    let loaded = l3_load(ports, id, rule, &[], &linked);
    let programs = &loaded.programs;
    // L85: the requirement cache is made with the loaded rules and kept beside them (build 139's `Program.requirements`)
    let requirements = ryo_screen::ScreenRequirements::default();
    let offers = l4_screen_offers(ports);
    let hosts = RequestHosts { shapes: Vec::new() };
    let observe = Repository { corpus: &*corpus, scope: ryo_language::ProjectSearchScope::Undeclared };
    let population = l5_population(ports, programs, l5_inputs(root, &paths, &observe));
    let _selected = l5_select(ports, rule, &paths);
    let enabled = [ryo_execute::EnabledRule { rule: ryo_operators::RuleOrdinal(0), syntax: ryo_execute::SyntaxGate::AnySyntax,
                                              rows: ryo_execute::RowKeeping::OnePerKey, request: ryo_execute::RequestPlace(0) }];
    let shards: Vec<Vec<ryo_corpus::CorpusEntry>> = (0..10).map(|_| Vec::new()).collect();
    let walk = WalkRepository { corpus: &*corpus, supplied: std::collections::BTreeSet::new(), scope: ryo_language::ProjectSearchScope::Undeclared };
    let outs = l6_workers(ports, programs, &requirements, &linked, &offers, &hosts, &paths, &*corpus, &shards, &enabled, id, &walk, &population);
    let mut findings: Vec<ryo_lint::Finding> = Vec::new();
    let mut job_outs = Vec::new();
    for mut out in outs { findings.append(&mut out.findings); job_outs.push(out); }
    let versions: Vec<ryo_corpus::FileVersion> = Vec::new();
    findings.extend(l7_cross_file(ports, programs, l5_inputs(root, &paths, &observe), &paths, &hosts, &versions, job_outs, id));
    let mut scope = ryo_cache::KeyWriter::new();
    scope.field(ryo_cache::KeyField(rule.query.to_string().as_bytes()));
    let scope = scope.key();
    for version in &versions { l8_keep(cache, ryo_cache::KeptKey(scope.0), version, &findings); }
    findings
}

/// the warm rerun: the same requests; every hit replayed
pub fn b_warm(cache: &dyn ryo_cache::outbound::cache::interface::CachePort, rule: &ryo_lint::Rule, versions: &[ryo_corpus::FileVersion]) -> Vec<ryo_cache::RecordNumber> {
    let text = rule.query.to_string();
    versions.iter().flat_map(|version| l2_replay(cache, text.as_bytes(), version)).collect()
}

/// path (b): the bench's adapter over the SDK, ten workers, then the warm rerun
pub fn b_bench(pool: Arc<rayon::ThreadPool>, cache: std::path::PathBuf, requests: Vec<ryo::linter::LintRequest>,
               again: Vec<ryo::linter::LintRequest>) -> (Vec<Result<ryo::linter::LintReport, ryo::linter::LintError>>,
                                                         Vec<Result<ryo::linter::LintReport, ryo::linter::LintError>>) {
    let scheduler: Arc<dyn ryo_scheduler::SchedulerPort> = Arc::new(ryo_scheduler::outbound::scheduler::factory::rayon_over(pool, kit()));
    let pool = ryo::linter::WorkerPool::over(scheduler, ryo_scheduler::WorkerCount(10));
    let linter = ryo::linter::Linter::new(ryo::linter::Languages(vec![got(ryo_python::linked(kit()))]), pool, got(ryo::linter::cache::at(cache)));
    let cold = linter.lint(requests);
    let warm = linter.lint(again);
    (cold, warm)
}

/// the SDK's `cache::at(dir)`: the kept cache's adapter over the running build's identity, wrapped by lint's factory; a
/// build that cannot be identified is answered here, where the store is composed (ledger L79)
pub fn sdk_cache(directory: &std::path::Path) -> Result<Arc<dyn ryo_lint::KeptRunPort>, ryo_cache::CacheError> {
    let location = ryo_cache::CacheLocation { directory: ryo_cache::CacheDirectory(directory.to_string_lossy().into()),
                                              build: ryo_cache::outbound::cache::factory::running_build()? };
    Ok(Arc::new(ryo_lint::outbound::kept_run::factory::cached(ryo_cache::outbound::cache::factory::file(location, kit()))))
}
/// the SDK's `cache::memory()`: reuse within the process (owner D4)
pub fn sdk_memory() -> Arc<dyn ryo_lint::KeptRunPort> {
    Arc::new(ryo_lint::outbound::kept_run::factory::cached(ryo_cache::outbound::cache::factory::memory(kit())))
}

// ---------------------------------------------------------------- execute's body for one file (inside `scan`)
/// execute's per-file view: the screen's `ScreenFile` and the operators' `PlanInputs` and `Resources`, over the worker's store
pub struct FileView<'w> {
    pub facts: ryo_store::WorkerReader<'w, Pool, Kit>,   // PICKS 29 Nov (operators 5.10): made by the buffers (`FileBuffers::read`), borrowing the table
    pub tree: &'w ryo_tree::FileTree,
    pub tables: &'w [ryo_store::WorkerTable<Pool, Kit>],
    pub source: &'w [u8],
    pub path: &'w str,
}
/// the operators' resources for the open file: its path and bytes, and the worker's dictionary layer
pub struct FileResources<'w> { pub source: &'w [u8], pub path: &'w str, pub words: &'w mut ryo_symbols::Dictionary }
impl ryo_screen::ScreenFile for FileView<'_> {
    type Tree = ryo_tree::FileTree;
    type Reader<'r> = ryo_store::WorkerReader<'r, Pool, Kit> where Self: 'r;
    fn any_word(&self, _relation: ryo_relations::Relation, _column: ryo_table::ColumnNumber,
                _matches: impl FnMut(ryo_screen::ScreenWord<'_>) -> ryo_screen::WordMatch) -> ryo_screen::WordScan { ryo_screen::WordScan::Unknown }
    fn parse(&self) -> ryo_screen::ParseRecovery { ryo_screen::ParseRecovery::Whole }
    fn text(&self, _word: ryo_symbols::TextId) -> ryo_symbols::TextBytes<'_> { todo!() }
    fn facts(&self, _relation: ryo_relations::Relation) -> ryo_screen::Facts<Self::Reader<'_>> {
        ryo_screen::Facts::Rows(self.facts)
    }
    fn complete(&self) -> ryo_screen::Completeness { todo!() }
    fn path(&self) -> ryo_language::SourcePath<'_> { ryo_language::SourcePath(self.path) }
    fn read_in_part(&self) -> &[ryo_relations::Relation] { &[] }
    fn rows_known(&self, _relation: ryo_relations::Relation) -> ryo_screen::RowsKnown { ryo_screen::RowsKnown::Unknown }
    fn source(&self) -> ryo_language::ByteSlice<'_> { ryo_language::ByteSlice(self.source) }
    fn tree(&self) -> &Self::Tree { self.tree }
    fn words(&self) -> ryo_screen::PositionWords<'_> { ryo_screen::PositionWords::NotProjected }
}
/// the operators' inputs for the open file: handles of the worker's store (PICKS 29 Nov, D2); `run` makes each reader from
/// the buffers' store itself, so nothing here borrows the store beside `&mut FileBuffers`
pub struct FileInputs<'w> { pub tree: &'w ryo_tree::FileTree, pub tables: &'w [ryo_store::WorkerTable<Pool, Kit>] }
impl ryo_operators::PlanInputs<Store> for FileInputs<'_> {
    type Tree = ryo_tree::FileTree;
    fn facts(&self, _input: ryo_operators::RelationInput) -> ryo_operators::FactRows<ryo_store::WorkerTable<Pool, Kit>> {
        ryo_operators::FactRows::Lent(self.tables[0].clone())
    }
    fn fill(&mut self, _input: ryo_operators::RelationInput, _demand: &ryo_operators::Demand, _buffers: &mut ryo_operators::FileBuffers<Store>) {}
    fn frontier(&self, _place: ryo_operators::FrontierPlace) -> ryo_operators::HeldRows<ryo_store::WorkerTable<Pool, Kit>> { todo!() }
    fn hosted(&self, _number: ryo_operators::HostedNumber) -> ryo_operators::HeldRows<ryo_store::WorkerTable<Pool, Kit>> {
        ryo_operators::HeldRows::Held(self.tables[0].clone())
    }
    fn observation(&self, _place: ryo_operators::BoundObservationPlace) -> ryo_operators::HeldRows<ryo_store::WorkerTable<Pool, Kit>> { todo!() }
    fn tree(&self) -> &Self::Tree { self.tree }
    fn phase(&self) -> ryo_operators::RunPhase<'_> { ryo_operators::RunPhase::File(ryo_table::CellWord(0)) }
    fn kind_words(&self) -> &[ryo_table::CellWord] { &[] }
    fn field_words(&self) -> &[ryo_table::CellWord] { &[] }
}
impl ryo_operators::Resources for FileResources<'_> {
    fn path(&self, _cell: ryo_table::CellWord) -> ryo_symbols::TextBytes<'_> { ryo_symbols::TextBytes(self.path.as_bytes()) }
    fn render(&mut self, _requests: ryo_operators::RenderRequests<'_>) -> Result<ryo_operators::RenderOutcomes, ryo_operators::OperatorFault> { todo!() }
    fn source(&self) -> ryo_operators::OpenFileBytes<'_> { ryo_operators::OpenFileBytes(self.source) }
    fn symbols(&mut self) -> &mut ryo_symbols::Dictionary { self.words }
}

/// one worker inside `open` then one file inside `scan`: the worker's dictionary seeded from the load's words (M12), its programs
/// bound (M8) and its screens prepared over them (M14); the language's visit lends the file; its facts fill into the worker's
/// store; the screen (twice, M15) and the operators read them in place
pub fn x_scan_body(stores: &Stores, programs: &ryo_programs::Programs, connection: &ryo_language::LanguageConnection,
                   linked: &ryo_programs::LinkedLanguage, offer: &ScreenOffer, version: &ryo_corpus::FileVersion,
                   observe: &dyn ryo_language::FileProject, rules: &[ryo_operators::RuleOrdinal], relation: ryo_relations::Relation,
                   shape: &ryo_table::Shape) {
    use ryo_operators::Run as _;
    use ryo_programs::Bind as _;
    use ryo_screen::inbound::use_cases::prepare_screens::interface::PrepareScreensUseCase as _;
    use ryo_screen::inbound::use_cases::screen::interface::ScreenUseCase as _;
    use ryo_table::TableWrite as _;
    let screen = Screen::new(ryo_screen::domain::clauses::service::ClausesService::new(kit()), ryo_screen::domain::witness_run::service::WitnessRunService::new(kit()), kit());
    let prepare = Prices::new(ryo_screen::domain::price::service::PriceService::new(kit()), Cmp::new(kit()), kit());
    let run = RunS::new(Kn::new(Cmp::new(kit()), kit()), ryo_operators::stops::service::StopsService::new(kit()), kit());
    let bind = Bd::new(lower_service(), Prep::new(kit()), kit());
    let mut buffers: ryo_operators::FileBuffers<Store> = ryo_operators::FileBuffers::open(stores, ryo_table::WorkerShare(ryo_table::Count(1)));
    let mut words = ryo_symbols::Dictionary::seeded(programs.symbols());
    let bound = bind.bind(programs, ryo_programs::BindRequest { language: ryo_programs::BindLanguage::Claimed(linked), rules }, &mut words);
    let language = l4_screen_language(offer, connection, ryo_language::LanguageNumber(0));
    let requirements = ryo_screen::ScreenRequirements::default();
    let screens = prepare.prepare_screens(programs, &requirements, &bound, ryo_screen::ScreenTarget::Claimed(&language), &mut words);
    let mut reader = ryo_language::WalkEngine::open(connection.walk());
    let mut tree = ryo_tree::FileTree::default();
    let mut symbols = <ryo_language::Symbols as Default>::default();
    let source = version.bytes.bytes();
    let request = ryo_language::WalkRequest { path: ryo_language::SourcePath("a.py"), file: ryo_relations::FileId(0), source: ryo_language::ByteSlice(source.0),
                                              naming: ryo_language::LanguageNaming::Detected, notes: ryo_language::NoteRequest::Wanted,
                                              fields: ryo_language::FieldRequest::Wanted };
    let prepared = buffers.prepare(shape);
    let mut on_file = |file: ryo_language::NumberedFile<'_>, _symbols: &mut ryo_language::Symbols| {
        let mut verdicts = Vec::new();
        let mut scratch = ryo_screen::ScreenScratch::default();
        let emit = bound.emit(ryo_operators::RuleOrdinal(0));
        let mut writer = buffers.write(&prepared, ryo_table::RowCount(0));
        // the contents screen before the fill (M15), over the tree alone
        let unfilled: [ryo_store::WorkerTable<Pool, Kit>; 0] = [];
        let empty = buffers.write(&prepared, ryo_table::RowCount(0)).finish();
        let before = FileView { facts: buffers.read(&empty), tree: file.tree, tables: &unfilled, source: source.0, path: "a.py" };
        screen.contents(&screens, rules, &before, &mut scratch, &mut verdicts);
        // the language fills into the store's writer, numbering the file's words in its own words (the visit's `fact_words`)
        let _answer = file.facts.fill(relation, &ryo_operators::Demand::Exists, file.fact_words, &mut writer);
        let table = writer.finish();
        let tables = [table];
        // the checks screen after it, reading the file's facts in place through readers of the worker's store, which `FileBuffers`
        // owns; the operators' inputs are handles (D2), so `run` takes the buffers mutably with no reader of their store alive
        let facts = buffers.read(&tables[0]);
        let view = FileView { facts, tree: file.tree, tables: &tables, source: source.0, path: "a.py" };
        screen.checks(&screens, rules, &view, &mut scratch, &mut verdicts);
        let mut inputs = FileInputs { tree: file.tree, tables: &tables };
        let mut resources = FileResources { source: source.0, path: "a.py", words: &mut words };
        let _ran = run.run(bound.plan(), ryo_operators::PlanNodeId(emit.node.0), &mut buffers, &mut inputs, &mut resources);
    };
    got(ryo_language::NumberedReader::visit(&mut *reader, request, ryo_language::RelationNeeds(&[]), &[], observe, &mut tree,
                                            &mut symbols, &mut on_file));
}

// ---------------------------------------------------------------- path (c): `tm check` through the SDK, the SDK's names only
pub fn c_tm_check(root: std::path::PathBuf, cache: std::path::PathBuf, rule: &str, glob: &str, file: &str)
                  -> Vec<Result<ryo::linter::LintReport, ryo::linter::LintError>> {
    let pool = ryo::linter::WorkerPool::from(ryo::linter::Workers(core::num::NonZeroUsize::MIN));
    let linter = ryo::linter::Linter::new(ryo::linter::Languages(vec![got(ryo_python::linked(kit()))]), pool, got(ryo::linter::cache::at(cache)));
    let id = got(ryo::linter::RuleId::try_from(ryo::linter::WrittenText("TM001".into())));
    let query = got(ryo::query::RyoQlQuery::try_from(ryo::query::QueryText(rule.into())));
    let include = got(ryo::linter::Glob::try_from(ryo::linter::GlobSchema(glob.into())));
    let mut rules = std::collections::BTreeMap::new();
    rules.insert(id, ryo::linter::Rule { observations: Vec::new(), query, applicability: ryo::linter::RuleApplicability::Always,
                                         parameters: std::collections::BTreeMap::new(), include: vec![include], exclude: Vec::new() });
    let request = ryo::linter::LintRequest {
        source_language: ryo::linter::SourceLanguage::Recognized,
        root,
        project_search_scope: ryo::linter::ProjectSearchScope::Undeclared,
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: ryo::linter::Corpus::Disk(ryo::linter::CorpusListing::Listed(vec![ryo::linter::FilePath(file.into())])),
        beside: Vec::new(),
    };
    linter.lint(vec![request])
}
/// what Tastemaker reads back: each finding's rule, place and subject
pub fn c_read_findings(reports: &[Result<ryo::linter::LintReport, ryo::linter::LintError>]) -> Vec<(String, u32, u32)> {
    let mut out = Vec::new();
    for report in reports.iter().flatten() {
        for finding in &report.findings {
            if let ryo::linter::Place::At { line, column } = &finding.place {
                out.push((finding.rule.to_string(), line.0, column.0));
            }
        }
    }
    out
}
'''
