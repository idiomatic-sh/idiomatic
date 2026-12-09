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
    "instrumentation::Off",  # (owner: "simplify it"): was `Kit::all_off`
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
    "ryo_store::column_pool::service::ColumnPoolService::new",
    "ryo_tree::locate::service::LocateService::new",
    # the SDK takes `LanguageRegistrations` from its caller: `ryo_python::linked` is the command line's alone
    "ryo_language::connection::concepts::language_port::service::linked",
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
    "ryo::linter::Linter::new": ["ryo::linter::Linter::instrumented", "ryo::linter::report::off"],
    "ryo::linter::Linter::instrumented": _LINT_PARTS + _VALIDATE_PARTS + [
        "ryo_cross_file::domain::budget::service::UnboundedBudget::new"],
    "ryo::linter::report::off": ["ryo_lint::outbound::session_report::factory::off"],
    "ryo::linter::report::check_session_line": ["ryo_lint::outbound::session_report::factory::check_session_line"],
    "ryo::linter::report::node_counters_event": ["ryo_lint::outbound::session_report::factory::node_counters_event"],
    "ryo::linter::report::check_session_line_with": ["ryo_lint::outbound::session_report::factory::check_session_line"],
    "ryo::linter::report::node_counters_event_with": ["ryo_lint::outbound::session_report::factory::node_counters_event"],
    # the caller's store (owner D4, ledger L45, L79): lint's `kept_run` factories over the cache's `file` or `memory`
    "ryo::linter::cache::off": ["ryo_lint::outbound::kept_run::factory::off"],
    "ryo::linter::cache::memory": ["ryo::linter::cache::memory_with"],
    "ryo::linter::cache::memory_with": ["ryo_lint::outbound::kept_run::factory::cached", "ryo_cache::outbound::cache::factory::memory"],
    "ryo::linter::cache::at": ["ryo::linter::cache::at_with"],
    "ryo::linter::cache::at_with": ["ryo_lint::outbound::kept_run::factory::cached", "ryo_cache::outbound::cache::factory::file",
                               "ryo_cache::outbound::cache::factory::running_build"],
    # decision 2: the caller builds `rayon_over`; `over` wraps the handle it is given and builds nothing
    "ryo::linter::WorkerPool::over": [],
    "ryo::linter::WorkerPool::try_default": ["ryo_scheduler::outbound::scheduler::factory::rayon_over"],
    "ryo::linter::WorkerPool::current_thread": ["ryo_scheduler::outbound::scheduler::factory::sequential"],
    "ryo::query::operator_word": ["ryo_operators::operator_catalog::service::OperatorCatalogService::new"],
    "ryo::linter::Linter::lint": ["ryo_lint::inbound::use_cases::lint::interface::LintUseCase"],
    "ryo::query::run": _LINT_PARTS + _VALIDATE_PARTS + _ROWS_PARTS,
    "ryo::query::validate": _VALIDATE_PARTS,
}

# ------------------------------------------------------------------ the three paths
# once: run (one call of the edge), worker (one scheduler job), file (one source file), step (one rule step in a file)
# hand-off: owned (moved), borrowed (lent for the call), handle (a cheap shared handle: Arc, a table handle, a packed table)
def _s(frm, to, call, ty, once, own): return {"from": frm, "to": to, "call": call, "type": ty, "once": once, "own": own}

_COMPOSE = [
    _s("edge", "language", "service::linked", "`Languages` -> `impl LanguagePort`", "run", "owned, then `Arc<dyn LanguagePort>` (handle)"),
    _s("edge", "store", "Stores::new", "`Stores`", "run", "owned; one clone to scan, one to cross-file (a clone shares the budget)"),
    _s("edge", "programs", "LoadService::new", "`ParseService`, `LowerService`, `PrepareService`, `TermsService`, the kit", "run", "owned (form B, `LoadEnv`)"),
    _s("edge", "programs", "BindService::new", "`LowerService`, `PrepareService`, the kit", "run", "owned (form B, `BindEnv`), held by execute"),
    _s("edge", "execute", "ScanUseCaseImpl::new", "`ScreeningPassService`, `RunService`, `Stores`, `BindService`, `PrepareScreensUseCaseImpl`, `LocateService`, `CatalogService`, `TermsService`, `Openers`, the kit", "run", "owned (form B, `ScanEnv`)"),
    _s("edge", "project", "CrossFileUseCaseImpl::new", "`Arc<dyn LanguagePort>`, `Stores`, `RunService`, `LocateService`, `SpreadService` (with the `WorkerCount`), the budget, the kit", "run", "handles + owned (form B, `CrossFileEnv`; the budget `UnboundedBudget` at the lint edge, lint's `resident_memory` at the rows edge)"),
    _s("edge", "scheduler", "SpreadUseCaseImpl::new", "`Arc<dyn SchedulerPort>`, `WorkerCount`, the kit", "run", "owned, held by lint (`LintEnv::Spread`)"),
    _s("edge", "validate", "ValidateUseCaseImpl::new", "`E`", "run", "check, judge, language and instruments owned, behind the edge's `RefusalPort` adapter (`Arc<dyn RefusalPort>`)"),
    _s("edge", "lint", "LintUseCaseImpl::new", "`LintPorts<E>`", "run", "owned (form B, `LintEnv`; corpus factories boxed closures)"),
]
_LINT_BODY = [
    _s("lint", "corpus", "CorpusPort::inventory", "`CorpusListing` -> `CorpusInventory`", "request listing and authority", "owned listing in, owned inventory out"),
    _s("lint", "language", "LanguagePort::kind_vocabularies", "-> `KindVocabularies` (one `LinkedLanguage` each, made by lint)", "run", "owned"),
    _s("lint", "programs (adapter)", "LoadPort::load", "`LoadGroups` -> one `LoadedRules` per missing group", "run", "borrowed request, owned `Programs`"),
    _s("lint", "language", "WalkEngine::vocabulary", "`WalkVocabulary` (each language's `ScreenLanguage` for `ScanLanguage.screen`)", "run (per language)", "owned"),
    _s("lint", "project", "ProjectPopulationUseCase::project_population", "`&Programs`, selected ordinals, `ProjectInputs` -> `ProjectPopulation<S::Packed>` (packed blocks of the store, pick 4)", "run (per root)", "borrowed (`observe`: lint's `FileProject` over its corpus value)"),
    _s("lint", "lint (globset adapter)", "PathGlobsPort::select", "`&[FilePath]`, `&Self::Compiled` -> `ListedNumber`", "run (per rule)", "borrowed in, out-list"),
    _s("lint", "execute", "ScanWorkers::share", "`ScanInputs { loads, bindings, languages, targets, paths, hosted }` -> `Shared`", "run", "borrowed inputs moved in; bind and prepare each target before spreading workers"),
    _s("execute", "symbols", "ryo_symbols::intern::service::seeded", "`&FrozenDictionary` (`Programs::symbols()`) -> `Dictionary`", "call (per load)", "owner seeds the dictionary before bind (M12)"),
    _s("execute", "programs", "Bind::bind", "`&Programs`, `BindRequest { language, bindings, kind_words }`, `&mut Dictionary` -> `BoundPrograms`", "call (per target)",
       "owner borrows the kind words for bind; workers share the bound programs"),
    _s("execute", "screen", "PrepareScreensUseCase::prepare_screens", "`&Programs`, `&ScreenRequirements`, `&BoundPrograms`, admitted ordinals, `ScreenTarget`, `&mut Dictionary` -> `Screens`", "call (per target)", "shared by all workers"),
    _s("lint", "scheduler", "SchedulerPort::run", "`Box<dyn FnMut(JobNumber) + Send>`", "run", "jobs borrow the run's `Programs`, screen offers, host tables, population; each job owns a `Handover`"),
    _s("lint (job)", "execute", "ScanWorkers::open", "`&Shared`, `WorkerShare`, `JobRules` -> `Self::Scratch`", "worker", "borrowed inputs; the scratch keeps the job's rules and owns the worker's host buffers and dictionary, and lends prepared programs/screens while owning its buffers (from the injected `Stores`)"),
    _s("execute", "operators", "ryo_operators::run::service::open", "`&impl StoreFactory` (the injected `Stores`), `WorkerShare`", "worker", "the factory lent; the buffers own the worker's store"),
    _s("execute", "language", "WalkEngine::open", "-> `Box<dyn NumberedReader>`", "worker", "owned (dyn: once per worker)"),
    _s("lint (job)", "corpus", "CorpusPort::read", "`&CorpusEntry` -> `FileVersion`", "file", "owned bytes, dropped after the file"),
    _s("lint (job)", "project", "Handover::file", "-> `FileHandover<'_, S>`", "file", "borrowed (one file's intake)"),
    _s("lint (job)", "execute", "ScanUseCase::scan", "`ScanFile`, `&mut Self::Scratch`, `&mut FileAnswers`, `&mut X: CrossFileSink` (project's `FileHandover`) -> counters and status", "file", "file and tables borrowed; answers stay in the worker's store (`S::Answers`)"),
    _s("execute", "language", "NumberedReader::visit", "`WalkRequest`, `&dyn FileProject`, `&mut FileTree`, `&mut Symbols`, callback", "file", "tree reused per worker; source bytes borrowed"),
    _s("language", "execute", "(callback)", "`NumberedFile { tree, fact_words, facts: &mut dyn FactSource, .. }`", "file", "borrowed for the visit"),
    _s("execute", "screen", "ScreenUseCase::contents", "`&Screens`, `&[BindingNumber]`, `&impl ScreenFile` -> `[Verdict]`", "file", "borrowed view, before the fill (M15)"),
    _s("execute", "store", "Tables::write_filled", "`&Self::Prepared` -> `Self::Filler`", "file", "owning filler"),
    _s("execute", "store", "Tables::filled", "`Self::Filler` -> validated slot", "file", "validated once"),
    _s("execute", "store", "Tables::raw", "validated slot -> `TableColumns`", "file", "borrow before binding"),
    _s("execute", "store", "Tables::bind_words", "validated slot and deferred WordMap", "file", "first eligible snapshot"),
    _s("execute", "store", "Tables::bound", "validated slot -> table", "file", "bound handle"),
    _s("execute", "language", "FactSource::fill", "`Relation`, `&Demand`, `&mut Dictionary` (the visit's `fact_words`), `&mut dyn TableFill`", "file (per filled relation)", "the store's writer lent as the fill sink (`take`/`column`: the store's spare, no copy)"),
    _s("execute", "screen", "ScreenUseCase::checks", "`&Screens`, `&[BindingNumber]`, `&impl ScreenFile` (its `facts` lends the store's reader) -> `[Verdict]`", "file", "borrowed view over the worker's store, after the fill (M15)"),
    _s("execute", "operators", "Run::run", "`BoundPrograms::plan()`, `PlanNodeId`, `&mut FileBuffers`, `&mut impl PlanInputs`, `&mut impl Resources`", "step", "inputs answer `S::Table` handles (D2); `run` makes each reader from the buffers' store; rows made in the worker's store"),
    _s("execute", "project", "CrossFileSink::carry", "`CarrySource`, worker buffers, `FileId`, lazy `CarryTable` stream -> project packs on the sending worker", "once per source stream", "packed in the worker (named point, M3)"),
    _s("execute", "project", "CrossFileSink::frontier", "`FileId`, `BindingPlace`, `RequestPlace`, `CutFrontier` (the blocks each cut rule's inputs read)", "file (per cut rule)", "borrowed for the call (execute decision 15)"),
    _s("lint (job)", "execute", "AnswerWords::read", "per-answer word reader", "file", "borrowed: answers decoded in place"),
    _s("lint (job)", "store", "StoredRead::cell", "`RowNumber`, `ColumnNumber` -> `CellWord` of the answer rows", "file (per answer; `at` per cell)", "borrowed reader; findings leave as plain data (decoded at the end, named point)"),
    _s("lint (job)", "project", "ReceiveUseCase::receive", "`&mut Handover` after the last file", "shard", "borrowed handover; carried tables already packed (named point)"),
    _s("lint (job)", "execute", "ScanScratch::close", "the worker's store and dictionary end", "worker", "owned, dropped on the worker"),
]
_CROSS = [
    _s("lint", "project", "CrossFileUseCase::cross_file", "`CrossFileRun`, `Handovers` -> `CrossFileAnswers`", "run", "hand-overs moved (packed tables only); answers packed"),
    _s("project (job)", "store", "(inside CrossFileUseCase::cross_file) Tables::renumber", "`PackedTable` -> `PackedTable`", "worker (per carried block)", "re-numbered once at the coordinator, read in place"),
    _s("lint", "store", "StoredRead::cell", "`RowNumber`, `ColumnNumber` -> `CellWord` of the packed table", "run (per answer; `at` per cell)", "read in place, no store needed; words through each answer"),
    _s("lint", "execute", "AnswerWords::read", "`AnswerWordsRead` over each RuleAnswer::Rows.words", "run (per symbol cell)", "borrowed; copied once into the finding (decoded at the end)"),
]
_CACHE_COLD = [
    _s("edge", "lint", "factory::cached", "`impl CachePort` -> `impl KeptRunPort`", "run", "owned"),
    _s("lint", "cache", "KeyWriter::key", "-> `KeptKey` (after `KeyWriter::field(KeyField)`)", "run (scope), file (content)", "owned key"),
    _s("lint", "cache", "RecordWriter::record", "-> `KeptRecord` (after `number` and `bytes`)", "file", "owned bytes (the findings, encoded)"),
    _s("lint", "cache", "Kept::put", "`KeptKey`, `KeptScope`", "run (per scope)", "owned"),
    _s("cached", "cache", "CachePort::keep", "`&Kept`", "run", "borrowed; written to disk before `lint` returns (named point)"),
]
_CACHE_WARM = [
    _s("cached", "cache", "CachePort::read", "-> `Kept`", "run", "owned snapshot"),
    _s("lint", "cache", "Kept::find", "`&KeptKey` -> `ScopeLookup::Found(&KeptScope)`", "run (per request)", "borrowed scope"),
    _s("lint (job)", "corpus", "CorpusPort::read", "`&CorpusEntry` -> `FileVersion` (hashed into the content key)", "file", "owned, dropped at once on a hit"),
    _s("lint", "cache", "RecordReader::bytes", "-> `RecordBytes` (a `RecordReader` over the hit's record)", "file (hit)", "borrowed; findings replayed, no load, no scan"),
]

PATHS = {
    "a": {
        "title": "`ryo query run` on one Python file",
        "intro": """The command line composes lint itself (cli decision 1) and calls `rows`; lint walks the root (one corpus value),
loads the query as rule "1", opens one worker (one file, so one job: share has prepared the programs and screens), scans
the file and decodes every row (`EveryRow`), and answers the finished `RunReport` (ordered headings checked before the walk). A
one-call process keeps nothing (lint's `kept_run::factory::off()`, owner D4); the cross-file budget is lint's resident memory; no cross-file rule. The probe's functions are `a_query_run`, `compose`, `l1_corpus`, `l3_load`,
`l4_screen_offers`, `l5_population`, `l6_job`, `x_scan_body` and `l9_rows_report`.""",
        "steps": [_s("command line", "scheduler", "WorkersToStartUseCase::workers_to_start", "`WorkersAsked` -> `WorkerCount` (over `WorkersToStartUseCaseImpl::new(WorkerCount)`)", "run", "owned"),
                  _s("command line", "scheduler", "factory::rayon", "`WorkerCount` -> `impl SchedulerPort`", "run", "`Arc<dyn SchedulerPort>` (handle), shared with cross-file"),
                  _s("command line", "lint", "factory::off", "-> `impl KeptRunPort`", "run", "owned, `Arc<dyn KeptRunPort>` into `LintPorts.kept_run`")]
                 + [_s("command line", "language", "ryo_python::linked", "`Result<LanguageConnection, FixedNamesError>`", "run", "owned")] + _COMPOSE +
                 [_s("command line", "lint", "factory::sysinfo", "`MemoryBudget` -> `impl MemoryPort`", "run", "owned, `Arc<dyn MemoryPort>` into `RowsPorts.memory`"),
                  _s("command line", "lint", "RowsUseCaseImpl::new", "`RowsPorts { lint, memory, headings }`", "run", "owned, held as `Box<dyn RowsUseCase>`"),
                  _s("command line", "lint", "RowsUseCase::rows", "`RunRequest { root, queries, limit }` -> `RunReport`", "run", "request moved; report plain data")]
                 + _LINT_BODY +
                 [_s("lint", "lint", "QueryHeadingsPort::headings", "checked projection in order", "query", "owned headings"),
                  _s("lint", "command line", "(answer)", "`RunReport { columns, rows, unread, total, shown }`", "run", "owned plain data, printed")],
    },
    "b": {
        "title": "the Ruff bench on fastapi, ten workers, cross-file, then a warm rerun",
        "intro": """The bench's local adapter builds the SDK's `Linter` over a ten-thread pool and the kept cache
(`cache::at_with(dir, kit)`), the kit and session report, and calls `lint` with the pack's requests: one load, one binding and screen preparation per target before spread,
ten jobs (each with its own store, file buffers and seeded dictionary), every file scanned once with contributions handed to
the job's `Handover`, then one cross-file run over the ten hand-overs, the cache written before `lint` returns. The warm
rerun reads the kept snapshot, re-reads each file only to hash it, and replays every hit without loading or scanning. The
probe's functions are `b_bench`, `b_cold`, `b_warm`, the shared lint body (`l1_corpus` .. `l8_keep`) and `x_scan_body`.""",
        "steps": [_s("bench adapter", "scheduler", "factory::rayon_over", "the pool (10 threads) and the kit -> `impl SchedulerPort`", "run", "handle"),
                  _s("bench adapter", "SDK", "WorkerPool::over", "`Arc<dyn SchedulerPort>`, `WorkerCount::from(10_u32)`", "run", "handle"),
                  _s("bench adapter", "SDK", "Linter::instrumented", "`LanguageRegistrations`, `WorkerPool`, cache from at_with, kit, report from check_session_line", "run", "owned"),
                  _s("SDK", "cache", "factory::running_build", "-> `Result<BuildIdentity, CacheError>` (answered where the store is composed)", "run", "owned"),
                  _s("SDK", "cache", "factory::file", "`CacheLocation { directory, build }`, the kit -> `impl CachePort`", "run", "owned")]
                 + _COMPOSE +
                 [_s("bench adapter", "SDK", "Linter::lint", "`Vec<LintRequest>` -> `Vec<Result<LintReport, LintError>>`", "run (cold)", "requests moved; reports plain data"),
                  _s("SDK", "lint", "LintUseCase::lint", "`Vec<LintRequest>`", "run", "moved")]
                 + _LINT_BODY + _CROSS + _CACHE_COLD +
                 [_s("bench adapter", "SDK", "Linter::lint", "the same `Vec<LintRequest>`", "run (warm)", "moved")]
                 + _CACHE_WARM,
    },
    "c": {
        "title": "`tm check` through the SDK (the SDK side only)",
        "intro": """Tastemaker stays on its pinned Ryo; this traces what it hands the SDK and what it reads back, written in the probe
with the SDK's own names only (`ryo::linter::..`, `ryo::query::..`), as Tastemaker would write it. Inside `lint` the run
is path (b)'s, over the requests Tastemaker submits in rounds. The probe's functions are `c_tm_check` and `c_read_findings`.""",
        "steps": [_s("Tastemaker", "SDK", "WorkerPool::from", "`Workers(NonZeroUsize)` -> `WorkerPool`", "run", "owned"),
                  _s("Tastemaker", "SDK", "Linter::new", "`LanguageRegistrations`, `WorkerPool`, `cache::at(dir)`", "run", "owned"),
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
defects, fixed in `checks/` (each says why it was the tool, not a contract). Run dataflow.py on the listings and compile the generated probe
with warnings denied to verify the current contracts.

The paths and the probe carry the crate reviews' hand-overs: execute's `share` binds and prepares the screens per target before spread.
Each worker opens its buffers and seeds its dictionary (mechanisms.md M8, M12, M14); the screen runs twice per file (M15); lint hands its host tables as `&dyn HostTables` and decodes through
`AnswerWords::read`; `receive` takes the completed shard handover; `query run` composes `RowsUseCaseImpl` over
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
    ("D11", "outbound/language", "`link(name, build, W: WalkEngine, P: ProjectEngine)`: a language hands its `ProjectUseCase` value, but no listed impl makes it a `ProjectEngine`.", "probe E0277; dataflow.py (unimplemented, unreached `ProjectUseCase`)", "`impl<P: ryo_language::inbound::use_cases::project::interface::ProjectUseCase, I: instrumentation::Instruments> ryo_language::ProjectEngine for ryo_language::LinkedProject<P, I>` in FACTORIES, made by `LinkedProject::new(P, I)` (the language's project use case and the kit; outbound/language/spec.md section 9); the composition probe uses the public provider linker. [restated; was the blanket `impl<P: ProjectUseCase> ProjectEngine for P` (the tip's project/service.rs:118), now under NO LONGER PUBLIC]", "applied"),
    ("D12", "outbound/language", "`ProjectToRead` is opaque: project's population cannot call `LanguagePort::project` or `project_entries` (path b's cross-file phase). `Repository` is listed as a struct but is the tip's two-case enum; `ManifestFile` has no fields.", "dataflow.py (no producer)", "the tip's fields (core outbound/language/types.rs:114) in the language's words: `{ root: &'a RootPath, repository: Repository, search_scope: &'a ProjectSearchScope, given_inventory: &'a GivenProjectInventory, observed_entries: &'a ObservedEntries, manifests: &'a [ManifestFile], files: &'a [FilePath], notes: &'a [Bytes], wanted: &'a [ryo_relations::Relation] }` (`files` was corpus' `CorpusInput`, which language may not import; `notes` one `Bytes` per file, empty when none, as `CrossFileSink::notes`); `pub enum ryo_language::Repository { Disk, Given }`; `ManifestFile { pub path: FilePath, pub text: ManifestText }`; `ObservedEntries(pub std::sync::Arc<[EntryObservation]>)`. Needs the language sheet owner.", "Accepted (owner: sure.): applied (DECISIONS.md outbound/language 10)"),
    ("D13", "outbound/language, domain/relations, languages, inbound/lint", "Interfaces with no named implementation. Each is implemented privately; the listings do not say where, so the DAG cannot reach them.", "dataflow.py (unimplemented, 15)", "`# IMPLEMENTS` comment lines (execute's form): language: `ryo_language::FactSource`, `ryo_language::NumberedReader`, `ryo_language::FileVisit` (the numbered walk, tip walk/numbered.rs:113, :145; fillers/types.rs:329), `ryo_relations::Rows` (the fill's columns writer, fillers/types.rs:282); relations: `ryo_relations::RowWriter` (blanket over every writer of all the catalog's rows, relations/types.rs:266), `ryo_relations::Term` (each terms set), `ryo_relations::RelationsItem` (each `<Relation>` item); languages: `ryo_language::IdentifierTest`, `ryo_language::FillItem`, `ryo_language::KeyedFillItem`, `ryo_language::ManifestItem`, `ryo_language::declared::Manifest` (through `fills!`, `reads!`); lint: `ryo_language::FileProject` (lint's repository view over its corpus value: lint builds both `ScanFile.observe` and `ProjectInputs.observe`; corpus sheet 5b hands the bridge to execute, which never holds the corpus value).", "applied"),
    ("D14", "languages, application/execute, edges/cli, domain/relations", "Use cases reached by no edge: their callers call them privately and say so nowhere.", "dataflow.py (unreached, 28)", "`# CALLS` comment lines: languages: the language author library (`Builders` .. `Trees`) and `ryo_tree::TreeWrite`; execute: `ryo_relations::Terms` (per cell, as a held unit service) and `ryo_tree::Locate` (places found while the tree is lent), to confirm; cli: `ryo_relations::Cells` (`Cells::location`). `ryo_relations::Description` has had no caller since describe was dropped: an owner call (contracts are not dead code: flagged, not removed).", "Accepted (owner: sure.): applied (DECISIONS.md domain/relations 7; `# CALLS` lines); `Description`'s callers found by the rerun (D17)"),
    ("D15", "application/execute, inbound/lint", "Host text cells: `ScanScratch::parts().symbols` is `&Dictionary`, so lint cannot intern a host row's text into the worker's layer when it makes the request's host tables in `scratch.store()` (the probe makes number cells only).", "probe (written around it)", "Either `ScratchParts.symbols: &mut Dictionary`, or lint interns every host word before the load so it is in `Programs::symbols()`. Needs the execute and lint owners.", "Accepted (owner: sure.): applied (DECISIONS.md application/execute 13)"),
    ("D16", "outbound/language", "The language author library takes values no listed call makes: `Elements` (`ElementReads`, `Decoded`, `Shapes::prepare_shapes`, `Builders::table_builder`), `RetainedKeyIndex` (`Keys`), `ShapeIndex` (`Shapes`), `Lossless` (`Trees::lossless_*`, `fill_to`).", "dataflow.py (no producer, 28)", "build 139's producers: `impl Default for Elements` (domain/elements/types.rs:138; rust walk/contract.rs:82 calls it), `impl<Class, Word> Default for RetainedKeyIndex<Class, Word>` (keys/types.rs:160), `impl Default for ShapeIndex` (shapes/types.rs:20), `Trees::lossless(&mut TableBuilder, Offset) -> Lossless` (the public `trees::lossless`, trees/service.rs:15, was under NO LONGER PUBLIC).", "applied"),
    ("D17", "domain/relations, application/screen, application/project", "`Description` reached by no edge: D14 flagged it as without a caller since describe was dropped, but build 139's executor calls it.", "dataflow.py (unreached)", "`# DATAFLOW` CALLS lines: screen (`class_of`, executor check_session/pairs.rs:87, moved to `prepare_screens`), project (`needs_notes`, check_session/project.rs:62, moved to `project_population`); relations' tag and decision 7 say it has callers.", "applied"),
    ("D18", "domain/operators, application/execute, application/project, domain/programs, inbound/lint", "`Profile` reached by no edge: its callers call it privately and say so nowhere.", "dataflow.py (unreached)", "`# DATAFLOW` CALLS lines with build 139's call sites: execute `scope` (check_session.rs:1561), project `enter`/`leave`/`flush` (project.rs:423-569, replay/batch.rs:676-810, closed_workers.rs:308), programs `query` (replay/batch.rs:236), lint `flush` (sdk lint/session/entry.rs:407).", "applied"),
    ("D19", "outbound/corpus, inbound/lint, edges/sdk, edges/cli", "The open Tastemaker finding: `plugin-schemas` flags corpus' `src/outbound/path_globs/schemas.rs`, which stands at no port of corpus since moved `PathGlobsPort` to lint. The schema alone cannot move: `Glob`'s field is private, and `Glob` sits with the calls that compile it, which corpus cannot keep without naming lint (a cycle).", "Tastemaker (stubs-specs.tsv row 58)", "the path globs move whole to lint: `Glob`, `GlobSchema`, `GlobRefusal`, `PathGlobs`, `ListedNumber`, `PathGlobsError`, the `TryFrom` in lint's `src/outbound/path_globs/schemas.rs`, the globset adapter behind `ryo_lint::outbound::path_globs::factory::globset(kit()) -> impl PathGlobsPort` (build 139's `PathFilter`, unchanged; perf row 55 now lint's); corpus' `PathGlobsUseCase` folds into the port; 15 moves and 11 tests rows to lint's work order; the SDK re-exports from lint; `nu-hex-lint` lists `plugins = [\"path_globs\"]`.", "applied"),
    ("T1", "checks/dataflow.py", "A `CALLS`/`IMPLEMENTS` comment read only its next line, so the languages' five-line CALLS paragraph lost three lines (the author library and `TreeWrite` unreached).", "the rerun (unreached, 16)", "read the next comment line and every indented line (a `#` and three spaces) after it. A tool defect: the listing says it.", "fixed"),
    ("T2", "checks/dataflow.py", "A crate's private body (`<lib> (private)`, its CALLS and IMPLEMENTS) was reached only through a listed adapter, so a crate with none (the command line, the nine languages) left its CALLS unreached (`Cells`, the author library).", "the rerun (unreached)", "a crate's factories and entries reach its body: a factory's value and an edge's entry run the crate's private code. A tool defect: the CALLS lines were on the listings.", "fixed"),
    ("T3", "checks/dataflow.py", "The hot-data check failed `PlanInputs::{facts, frontier, hosted, observation}` for answering `S::Table` with no store beside it: D2's accepted design (owner: sure.), where the store is `Run::run`'s sibling parameter (`&mut FileBuffers<S>`), which a per-signature check cannot see from the trait's method.", "the rerun (hot data, 4)", "a named point: per-worker inputs whose handle belongs to the store `run` holds in the same call. A tool defect: D2 is accepted and the probe proves it type-checks without an alias.", "fixed"),
    ("T4", "checks/dataflow_paths.py", "The probe was still written to the pre-D2 `PlanInputs` (`type Input<'a>`, readers lent beside `&mut FileBuffers`): 6 errors (E0107, E0220, E0437).", "probe", "the probe's execute body implements `PlanInputs<Store>` with handles (`FileInputs`) and lends the screen a reader before `run` takes the buffers; the compositions name lint's `globset()` (D19). A tool update to accepted listings, not a contract defect.", "fixed"),
]

# ------------------------------------------------------------------ the probe crate's source
from pathlib import Path

# Both generated compositions compile the same registration implementation as the SDK fit witness.
def registration_probe():
    fit = (Path(__file__).resolve().parents[1] / "edges/sdk/tests/fit.rs").read_text()
    start = fit.index("pub mod registration {")
    end = fit.index("// End typed provider registration.", start)
    return fit[start:end]


PROBE = r'''//! idiomatic-sh-ryo-probe: the composition probe of the data-flow proof (bead ryo-fmx3.1.13.23.4.132). Generated by
//! checks/stub-workspace.py from checks/dataflow_paths.py; throwaway. Each path is wired end to end through the listed
//! factories, use cases and ports, written against public items only; bodies are the stubs' `todo!()`.
use std::sync::Arc;
use ryo_corpus::outbound::corpus::interface::CorpusPort;

/// A call's value, for a type check only.
pub fn got<T, E>(r: Result<T, E>) -> T { match r { Ok(t) => t, Err(_) => todo!() } }

// ---------------------------------------------------------------- the edges' marker types (sheets 5j)
pub type Kit = instrumentation::Off;  // SIMPLER 29 Nov (owner: "simplify it"): was `AllOff`; the alias keeps its local name
/// PROFILING 29 Nov: the kit every service takes through `new`; PRODUCT-ALLOFF 29 Nov (owner, on O8: "wrong"): `AllOff` (SIMPLER 29 Nov: `InstrumentsOff`) in the
/// product and every gate image, every slot Off, RunCounters included
pub fn kit() -> Kit {
    instrumentation::Off
}
pub type Ops = ryo_operators::operator_catalog::service::OperatorCatalogService<Kit>;
pub type Cmp = ryo_operators::compare::service::CompareService<Kit>;
pub type Kn = ryo_operators::kernels::service::KernelsService<Cmp, Kit>;
pub type Prep = ryo_operators::prepare::service::PrepareService<Kn, Kit>;
pub type RunS = ryo_operators::run::service::RunService<Kn, ryo_operators::stops::service::StopsService<Kit>, Kit>;
pub struct SynEnv;
impl ryo_ryoql::syntax::service::SyntaxEnv for SynEnv { type Instruments = Kit; }
pub type Syn = ryo_ryoql::syntax::service::SyntaxService<SynEnv>;
pub struct LwEnv;
impl ryo_plan::lower::service::LowerEnv for LwEnv {
    type Compare = Cmp;
    type Description = ryo_relations::DescriptionService;
    type Terms = ryo_relations::TermsService;
    type Catalog = ryo_relations::CatalogService;
    type Operators = Ops;
    type Passes = ryo_plan::passes::service::PassesService<Kit>;
    type Partition = ryo_plan::partition::service::PartitionService<Kit>;
    type Instruments = Kit;
}
pub type Lw = ryo_plan::lower::service::LowerService<LwEnv>;
/// An instrumented caller supplies the cache path and trace destination to the profile adapter.
pub fn opt_in(pool: ryo::linter::WorkerPool, cache: std::path::PathBuf,
              trace_file: ryo_profile::outbound::instruments::types::TraceFile) -> ryo::linter::Linter {
    let every_tool = ryo_profile::outbound::instruments::factory::on(trace_file);
    let mut languages = ryo::linter::LanguageRegistrations::default();
    got(ryo_python::register(every_tool.clone(), &mut languages));
    ryo::linter::Linter::instrumented(languages, pool, ryo::linter::cache::at_with(cache, every_tool.clone()), every_tool.clone(), ryo::linter::report::check_session_line_with(every_tool))  // FLAGS 29 Nov: F1, F5
}
pub fn lower_service() -> Lw {
    Lw::new(Cmp::new(kit()), Default::default(), Default::default(), Default::default(), Ops::new(kit()),
            ryo_plan::passes::service::PassesService::new(kit()), ryo_plan::partition::service::PartitionService::new(kit()), kit())
}
pub struct LdEnv;
impl ryo_programs::load::service::LoadEnv for LdEnv {
    type Terms = ryo_relations::TermsService;
    type Parse = ryo_ryoql::parse::service::ParseService<Syn, Kit>;
    type Lower = Lw;
    type Prepare = Prep;  // L24: the rule's own load-time plan, prepared once at load
    type Instruments = Kit;
}
pub type Ld = ryo_programs::load::service::LoadService<LdEnv>;
pub struct BdEnv;
impl ryo_programs::bind::service::BindEnv for BdEnv { type Lower = Lw; type Catalog = ryo_relations::CatalogService; type Prepare = Prep; type Instruments = Kit; }
pub type Bd = ryo_programs::bind::service::BindService<BdEnv>;
pub struct CkEnv;
impl ryo_ryoql::check::service::CheckEnv for CkEnv { type Syntax = Syn; type Catalog = ryo_relations::CatalogService; type Operators = Ops; type Instruments = Kit; }
pub type Ck = ryo_ryoql::check::service::CheckService<CkEnv>;
/// RECHECK-SHARED 29 Nov (N52): the store takes its column pool and the kit through `new`
pub type Pool = ryo_store::ColumnPoolService<Kit>;
pub type Stores = ryo_store::Stores<Pool, Kit>;
pub type Store = ryo_store::Store<Pool, Kit>;
pub type Screen = ryo_screen::inbound::use_cases::screen::use_case::ScreenUseCaseImpl<ryo_screen::domain::clauses::service::ClausesService<Kit>, ryo_screen::domain::witness_run::service::WitnessRunService<Kit>, Kit>;
pub struct PassEnv;
impl ryo_execute::domain::screening_pass::service::ScreeningPassEnv for PassEnv {
    type Screen = Screen;
    type Instruments = Kit;
}
pub struct PopEnv;
impl ryo_cross_file::inbound::use_cases::project_population::use_case::ProjectPopulationEnv for PopEnv {
    type Stores = Stores;
    type Catalog = ryo_relations::CatalogService;
    type Description = ryo_relations::DescriptionService;
    type Instruments = Kit;
}
pub struct PrepareEnv;
impl ryo_screen::inbound::use_cases::prepare_screens::use_case::PrepareScreensEnv for PrepareEnv {
    type Price = ryo_screen::domain::price::service::PriceService<Kit>;
    type Compare = Cmp;
    type Catalog = ryo_relations::CatalogService;
    type Description = ryo_relations::DescriptionService;
    type Instruments = Kit;
}
pub type Prices = ryo_screen::inbound::use_cases::prepare_screens::use_case::PrepareScreensUseCaseImpl<PrepareEnv>;  // L47
''' + registration_probe() + r'''
pub struct ScanEnvM;
impl ryo_execute::inbound::use_cases::scan::use_case::ScanEnv for ScanEnvM {
    type Openers = registration::Entries<Self>;
    type Stores = Stores;
    type Terms = ryo_relations::TermsService;
    type Catalog = ryo_relations::CatalogService;
    type ScreeningPass = ryo_execute::domain::screening_pass::service::ScreeningPassService<PassEnv>;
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
pub type Unbounded = ryo_cross_file::domain::budget::service::UnboundedBudget<Kit>;
pub type Cf = ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileUseCaseImpl<CfEnvM<Unbounded>>;
pub type Sp = ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl<Kit>;  // L51
pub struct LintEnvM<B,D,G>(core::marker::PhantomData<fn() -> (B,D,G)>);
impl<B: ryo_cross_file::domain::budget::interface::RuleBudget + 'static,D: CorpusPort + 'static,G: CorpusPort + 'static> ryo_lint::inbound::use_cases::lint::use_case::LintEnv for LintEnvM<B,D,G> {
    type Compiled = ryo_lint::PathGlobs;
    type DiskCorpus = D; type GivenCorpus = G;
    type Scan = Ex; type Receive = Rv; type CrossFile = ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileUseCaseImpl<CfEnvM<B>>;
    type Spread = Sp; type Instruments = Kit;
}
pub type Lint<D,G> = ryo_lint::inbound::use_cases::lint::use_case::LintUseCaseImpl<LintEnvM<Unbounded,D,G>>;
pub type Ports<D,G> = ryo_lint::inbound::use_cases::lint::use_case::LintPorts<LintEnvM<Unbounded,D,G>>;

/// the edge's refusal adapter (the SDK's `SdkRefusal`, the command line's `CliRefusal`): lint's `RefusalPort` over validate
pub struct EdgeRefusal<V>(pub V);
impl<V: ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase> ryo_lint::RefusalPort for EdgeRefusal<V> {
    fn refusal(&self, query: ryo_ryoql::RyoQlQuery, hosted: &[ryo_relations::HostedRelation]) -> ryo_lint::Refusal {
        let request = ryo_validate::ValidateRequest { observations: Vec::new(), text: query, hosted: hosted.to_vec(), named: Vec::new() };
        let whole = ryo_ryoql::QuerySpan { start: ryo_ryoql::ByteOffset::from(0), end: ryo_ryoql::ByteOffset::from(<&str>::from(ryo_ryoql::syntax::service::root(&request.text)).len()) };
        match self.0.validate(request) {
            // build 139's edge (sdk session/entry.rs:200-203): every refusal is `Rule` (Catalog has no variant here); an
            // `UnknownKind` is spanned as build 139's SDK printed it (query/validate/schemas.rs:229-260); L87
            Err(ryo_validate::ValidateError::Refused { error }) => ryo_lint::Refusal::Spanned(error),
            Err(ryo_validate::ValidateError::Uncompilable { error }) => {
                let rendered = error.to_string();
                let diagnostic = match error.origin {
                    ryo_ryoql::Attribution::Located(origin)
                        if <&str>::from(ryo_ryoql::syntax::service::query_source_id_text(&origin.source_id)) != "<query>" || !ryo_ryoql::syntax::service::sites(&origin.trace).is_empty() =>
                    {
                        let invalid = ryo_ryoql::CheckError::Invalid { span: error.span, message: error.message };
                        ryo_ryoql::CheckError::Located { origin, error: Box::new(invalid) }
                    }
                    _ => ryo_ryoql::CheckError::Invalid { span: whole, message: rendered.into() },
                };
                ryo_lint::Refusal::Spanned(diagnostic.into())
            }
            Err(ryo_validate::ValidateError::UnknownKind { reason, origin, span }) => {
                let invalid = |span| ryo_ryoql::CheckError::Invalid { span, message: reason.clone() };
                let root = ryo_ryoql::QuerySourceId::from(ryo_ryoql::QueryView::from("<query>"));
                let error = match origin {
                    ryo_ryoql::Attribution::Located(origin) if origin.source_id != root || !ryo_ryoql::syntax::service::sites(&origin.trace).is_empty() =>
                        ryo_ryoql::CheckError::Located { error: Box::new(invalid(span)), origin },
                    ryo_ryoql::Attribution::Located(_) | ryo_ryoql::Attribution::Unlocated => invalid(span),
                };
                ryo_lint::Refusal::Spanned(ryo_ryoql::RefusedQuery::from(error))
            }
            Ok(_) => ryo_lint::Refusal::Unspanned,
        }
    }
}

/// the edge's validate use case (`query validate`, and the refusal adapter's)
pub fn compose_validate<L: ryo_language::LanguagePort + 'static>(port: Arc<L>) -> impl ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase {
    let check = Ck::new(Syn::new(kit()), <ryo_relations::CatalogService as Default>::default(), Ops::new(kit()), kit());  // L29
    let lower = lower_service();
    ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl::new(ryo_validate::inbound::use_cases::validate::use_case::ValidatePorts {
        check: ryo_validate::outbound::check::factory::ryoql(check, kit()),
        judge: ryo_validate::outbound::judge::factory::plan(lower, kit()),
        language: port,
        instruments: kit(),
    })
}

// ---------------------------------------------------------------- the edge's composition (SDK `Linter::new`, cli `query run`)
pub fn compose_ports<D: CorpusPort + 'static, B: ryo_cross_file::domain::budget::interface::RuleBudget + 'static>(languages: registration::RegisteredProviders<ScanEnvM>,
                     scheduler: Arc<dyn ryo_scheduler::SchedulerPort>, workers: ryo_scheduler::WorkerCount,
                     kept_run: Arc<impl ryo::linter::cache::KeptRun + 'static>, budget: B,
                     disk_corpus: Box<dyn Fn(&ryo_language::RootPath, Vec<ryo_corpus::CorpusFile>) -> D + Send + Sync>) -> ryo_lint::inbound::use_cases::lint::use_case::LintPorts<LintEnvM<B,D,impl CorpusPort>> {
    let registration::RegisteredProviders { metadata: languages, entries } = languages;
    let closed = kept_run.closed_workers(workers);
    let scope_languages = languages.0.iter().map(|c| ryo_lint::ScopeLanguage {
        name: c.name().clone(), build: c.build().clone(),
        configuration: ryo_lint::ScopeConfiguration::from(<&str>::from(c.walk().configuration_identity()).to_owned()),
    }).collect();

    let port = Arc::new(ryo_language::connection::concepts::language_port::service::linked(languages, kit()));
    let stores = Stores::new(Pool::new(kit()), kit());
    let load = Ld::new(ryo_ryoql::parse::service::ParseService::new(Syn::new(kit()), kit()), lower_service(), Prep::new(Kn::new(Cmp::new(kit()), kit()), kit()), Default::default(), kit());  // L24, L29
    let bind = Bd::new(lower_service(), Prep::new(Kn::new(Cmp::new(kit()), kit()), kit()), ryo_relations::CatalogService::default(), kit());
    let refusal = EdgeRefusal(compose_validate(port.clone()));
    ryo_lint::inbound::use_cases::lint::use_case::LintPorts {
        scope_languages, languages: port.clone(),
        load: Arc::new(ryo_lint::outbound::load::factory::programs(load, kit())),
        // PICKS 29 Nov (pick 4): the population's cells in the store; lint holds the use case directly (no `PopulationPort`)
        population: Arc::new(ryo_cross_file::inbound::use_cases::project_population::use_case::ProjectPopulationUseCaseImpl::<PopEnv>::new(port.clone(),
                stores.clone(), Default::default(), Default::default(), kit())),
        scan: Ex::new(ryo_execute::domain::screening_pass::service::ScreeningPassService::<PassEnv>::new(Screen::new(ryo_screen::domain::clauses::service::ClausesService::new(kit()), ryo_screen::domain::witness_run::service::WitnessRunService::new(kit()), kit()), kit()),
                      RunS::new(Kn::new(Cmp::new(kit()), kit()), ryo_operators::stops::service::StopsService::new(kit()), kit()),
                      stores.clone(), bind, Prices::new(ryo_screen::domain::price::service::PriceService::new(kit()), Cmp::new(kit()), Default::default(), Default::default(), kit()),  // L47
                      ryo_tree::LocateService::new(kit()), Default::default(), Default::default(), entries, kit()),
        receive: Rv::new(kit()),
        cross_file: ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileUseCaseImpl::new(port, stores, RunS::new(Kn::new(Cmp::new(kit()), kit()), ryo_operators::stops::service::StopsService::new(kit()), kit()), ryo_tree::LocateService::new(kit()), ryo_cross_file::domain::spread::service::SpreadService::new(Arc::clone(&scheduler), closed, kit()), budget, kit()),  // L39, L55
        disk_corpus,
        given_corpus: Box::new(|files, inventory| ryo_corpus::outbound::corpus::factory::memory(files, inventory, kit())),
        globs: Arc::new(ryo_lint::outbound::path_globs::factory::globset(kit())),
        kept_run,  // FLAGS 29 Nov: F4: the injected kept-run adapter
        session_report: Arc::new(ryo_lint::outbound::session_report::factory::off(kit())),  // FLAGS 29 Nov: F1
        refusal: Arc::new(refusal),
        spread: Sp::new(Arc::clone(&scheduler), workers, kit()),
        scheduler,
        workers,
        instruments: kit(),
    }
}
pub fn compose(languages: registration::RegisteredProviders<ScanEnvM>, scheduler: Arc<dyn ryo_scheduler::SchedulerPort>,
               workers: ryo_scheduler::WorkerCount, kept_run: impl ryo::linter::cache::KeptRun + 'static) -> Lint<impl CorpusPort,impl CorpusPort> {
    let skips: Vec<_> = languages.metadata.skipped().into_keys().map(|d| ryo_language::FilePath::from(<&str>::from(d).to_owned())).collect();
    let kept_run = Arc::new(kept_run);
    let walked = kept_run.clone();
    let disk = Box::new(move |root: &ryo_language::RootPath, given| {
        let mut excluded = ryo_corpus::SkippedDirectories(skips.clone());
        excluded.0.extend(walked.skipped(root).0);
        ryo_corpus::outbound::corpus::factory::ignore(root.clone(), given, excluded, kit())
    });
    ryo_lint::inbound::use_cases::lint::use_case::LintUseCaseImpl::new(compose_ports(languages, scheduler, workers, kept_run, Unbounded::new(kit()), disk))
}

/// The CLI registers Python through its public provider factory.
pub fn link_python() -> Result<ryo_language::LanguageConnection, ryo_language::FixedNamesError> {
    ryo_python::linked(kit())
}

// ---------------------------------------------------------------- path (a): `ryo query run` on one Python file
pub fn a_query_run(root: std::path::PathBuf, queries: Vec<ryo_ryoql::RyoQlQuery>) -> Result<ryo_lint::RunReport, ryo_lint::RunError> {
    use ryo_scheduler::inbound::use_cases::workers_to_start::interface::WorkersToStartUseCase as _;
    let machine = ryo_scheduler::inbound::use_cases::workers_to_start::use_case::WorkersToStartUseCaseImpl::new(ryo_scheduler::WorkerCount::from(10_u32), kit());
    let workers = machine.workers_to_start(ryo_scheduler::WorkersAsked::from(0_usize));
    let scheduler: Arc<dyn ryo_scheduler::SchedulerPort> =
        Arc::new(ryo_scheduler::outbound::scheduler::factory::rayon(workers, kit()));
    let mut languages = registration::RegisteredProviders::<ScanEnvM>::default();
    got(ryo_python::register(kit(), &mut languages));
    let headings = Arc::new(SdkHeadings { named: schemas(&languages.metadata),
        check: Ck::new(Syn::new(kit()), Default::default(), Ops::new(kit()), kit()), lower: lower_service() });
    let skips: Vec<_> = languages.metadata.skipped().into_keys().map(|d| ryo_language::FilePath::from(<&str>::from(d).to_owned())).collect();
    let listed = skips.clone();
    let disk = Box::new(move |root: &ryo_language::RootPath| ryo_corpus::outbound::corpus::factory::ignore(
        root.clone(), Vec::new(), ryo_corpus::SkippedDirectories(listed.clone()), kit()));
    let lint = Box::new(move |bytes| {
        let budget = ryo_lint::outbound::budget::factory::resident_memory(ryo_lint::outbound::memory::factory::sysinfo(ryo_lint::MemoryBudget::Machine, kit()), bytes, kit());
        let skips = skips.clone();
        compose_ports(languages.clone(), scheduler.clone(), workers, Arc::new(ryo::linter::cache::off()), budget,
            Box::new(move |root, given| ryo_corpus::outbound::corpus::factory::ignore(root.clone(), given, ryo_corpus::SkippedDirectories(skips.clone()), kit())))
    });
    let memory: Arc<dyn ryo_lint::MemoryPort> = Arc::new(ryo_lint::outbound::memory::factory::sysinfo(ryo_lint::MemoryBudget::Machine, kit()));
    let rows: Box<dyn ryo_lint::inbound::use_cases::rows::interface::RowsUseCase> = Box::new(
        ryo_lint::inbound::use_cases::rows::use_case::RowsUseCaseImpl::new(ryo_lint::inbound::use_cases::rows::use_case::RowsPorts { headings, disk, instruments: kit(), lint, memory }));
    rows.rows(ryo_lint::RunRequest { root, queries, limit: ryo_lint::RowLimit::DEFAULT })
}

/// Findings 1 and 6, named language input to both checkers (query/run/schemas.rs:25-35).
fn schemas(languages: &ryo_language::Languages) -> Vec<ryo_ryoql::NamedRelationSchema> {
    languages.0.iter().flat_map(|c| c.walk().named_declarations()).map(|relation| ryo_ryoql::NamedRelationSchema {
        name: ryo_relations::RelationName::from(relation.name.to_string()),
        columns: relation.columns.iter().map(|c| ryo_table::ShapeColumn {
            name: ryo_table::ColumnName::from(c.name.to_string()), kind: c.kind,
        }).collect(),
    }).collect()
}

/// M3.9, M3.53. The headings adapter checks the whole bundle (query/run/schemas.rs:16-35).
struct SdkHeadings<C, L> {
    /// Resolves names and modules before the walk.
    check: C,
    /// Judges the checked query to obtain projection order.
    lower: L,
    /// Supplies the registered named relations independently of kind vocabulary.
    named: Vec<ryo_ryoql::NamedRelationSchema>,
}
impl<C: ryo_ryoql::Check + Send + Sync, L: ryo_plan::Lower + Send + Sync> ryo_lint::QueryHeadingsPort for SdkHeadings<C, L> {
    fn headings(&self, query: &ryo_ryoql::RyoQlQuery) -> Result<Vec<ryo_lint::Heading>, ryo_lint::Message> {
        let checked = self.check.check(ryo_ryoql::QueryRequest {
            text: query.clone(), hosted: Vec::new(), observations: Vec::new(), named: self.named.clone(),
        }).map_err(|e| ryo_lint::Message::from(ryo_ryoql::RefusedQuery::from(e).to_string()))?;
        let judged = self.lower.judge(&checked, &ryo_relations::KindVocabularies(Vec::new()))
            .map_err(|error| ryo_lint::Message::from(match error {
                ryo_plan::PlanError::Refused(check) => ryo_ryoql::RefusedQuery::from(check).to_string(),
                other => other.to_string(),
            }))?;
        Ok(judged.headings.into_iter().map(|c| ryo_lint::Heading::from(String::from(c))).collect())
    }
}


// ---------------------------------------------------------------- lint's body, as lint writes it (paths a, b, c)
/// The collection's bridge lint hands the population (`ProjectInputs.observe`): its corpus value alone, as build 139's
/// `physical` (project.rs:470-473; ledger L80)
pub struct Repository<'c,C: CorpusPort> { pub corpus: &'c C, pub scope: ryo_language::ProjectSearchScope }
impl<C: CorpusPort> ryo_language::FileProject for Repository<'_,C> {
    fn entry(&self, path: &std::path::Path) -> ryo_language::ObservedEntryState {
        self.corpus.observe_entry(path)
    }
    fn entries(&self, paths: &[ryo_language::FilePath]) -> ryo_language::ObservedEntries {
        ryo_language::ObservedEntries::new(paths.iter().map(|p| ryo_language::EntryObservation {
            path: p.clone(), state: self.entry(std::path::Path::new(p.as_ref())),
        }).collect())
    }
    fn search_scope(&self) -> &ryo_language::ProjectSearchScope { &self.scope }
}

/// The walk's bridge lint hands each file (`ScanFile.observe`): a path given beside the disk answers `File` and a prefix of
/// one `Directory` first, then the corpus, as build 139's `Environment::entry` (project.rs:637-646; ledger L80, corpus C5)
pub struct WalkRepository<'c,C: CorpusPort> { pub corpus: &'c C,
                                pub supplied: std::collections::BTreeSet<String>, pub scope: ryo_language::ProjectSearchScope }
impl<C: CorpusPort> ryo_language::FileProject for WalkRepository<'_,C> {
    fn entry(&self, path: &std::path::Path) -> ryo_language::ObservedEntryState {
        let Some(text) = path.to_str() else { return self.corpus.observe_entry(path) };
        if self.supplied.contains(text) { return ryo_language::ObservedEntryState::File; }
        let prefix = format!("{text}/");
        if self.supplied.range(prefix.clone()..).next().is_some_and(|given| given.starts_with(&prefix)) {
            return ryo_language::ObservedEntryState::Directory;
        }
        self.corpus.observe_entry(path)
    }
    fn entries(&self, paths: &[ryo_language::FilePath]) -> ryo_language::ObservedEntries {
        ryo_language::ObservedEntries::new(paths.iter().map(|p| ryo_language::EntryObservation {
            path: p.clone(), state: self.entry(std::path::Path::new(p.as_ref())),
        }).collect())
    }
    fn search_scope(&self) -> &ryo_language::ProjectSearchScope { &self.scope }
}

/// Visit the call's physical evidence in native sorted order. Decline the entire receipt if a path is unrepresentable.
pub fn physical_receipt(corpus: &impl CorpusPort) -> Option<Vec<ryo_language::EntryObservation>> {
    let mut entries = Vec::new();
    let mut complete = true;
    corpus.observed(|path, state| match path.to_str() {
        Some(path) => entries.push(ryo_language::EntryObservation { path: ryo_language::FilePath::from(path.to_owned()), state }),
        None => complete = false,
    });
    complete.then_some(entries)
}

/// One request's host tables, as lint implements execute's `HostTables` over the request's `HostRelation`s
pub struct RequestHosts { pub shapes: Vec<ryo_table::Shape> }
impl ryo_execute::HostTables for RequestHosts {
    fn shapes(&self) -> &[ryo_table::Shape] { &self.shapes }
    fn fill(&self, _number: ryo_operators::HostedNumber, _words: &mut ryo_symbols::Dictionary, fill: &mut dyn ryo_table::TableFill) -> Result<(), ryo_execute::FileRefusal> {
        let column = fill.take();
        fill.column(column);
        Ok(())
    }
}

/// Step 1. Inventory this request listing on its concrete corpus and authority.
pub fn l1_corpus(ports: &Ports<impl CorpusPort + 'static, impl CorpusPort + 'static>, root: &ryo_language::RootPath) -> (impl CorpusPort, Vec<ryo_language::FilePath>) {
    let corpus = (ports.disk_corpus)(root, Vec::new());
    let inventory = got(corpus.inventory(ryo_corpus::CorpusListing::Walked));
    let mut paths = Vec::new();
    let overlay = match inventory {
        ryo_corpus::CorpusInventory::Listed { paths: listed, overlay } => { paths.extend_from_slice(&listed); overlay }
        ryo_corpus::CorpusInventory::Walked(inputs) => inputs,
    };
    for input in overlay {
        match input {
            ryo_corpus::CorpusInput::Available(ryo_corpus::OwnedCorpusEntry::Listed(path)) => paths.push(path),
            ryo_corpus::CorpusInput::Available(ryo_corpus::OwnedCorpusEntry::Stamped(entry)) => paths.push(entry.path),
            ryo_corpus::CorpusInput::ReadFailed { .. } | ryo_corpus::CorpusInput::Unreadable { .. } => {}
        }
    }
    (corpus, paths)
}

/// step 3: one load for the call; the linked languages (one per connection) are kept for the workers' binding
pub fn l3_languages(ports: &Ports<impl CorpusPort + 'static, impl CorpusPort + 'static>) -> Vec<ryo_programs::LinkedLanguage> {
    ports.languages.kind_vocabularies().0.into_iter().zip(ports.languages.connections())
        .map(|(vocabulary, connection)| {
            let walk = connection.walk();
            let declares = walk.named_declarations().iter().map(|r| {
                let columns: Vec<_> = r.columns.iter().map(|c| ryo_table::ShapeColumn {
                    name: c.name.to_string().into(), kind: c.kind,
                }).collect();
                ryo_plan::DeclaredShape { name: r.name.to_string().into(), shape: columns.into() }
            }).collect();
            use ryo_relations::catalog::interface::Catalog as _;
            let catalog = ryo_relations::CatalogService::default();
            let supplies = catalog.all().iter().filter_map(|&relation| {
                let supply = match walk.coverage(relation) {
                    ryo_language::Coverage::Elsewhere => return None,
                    ryo_language::Coverage::Absent(_) => ryo_programs::Supply::Unavailable,
                    ryo_language::Coverage::Answers if walk.projections().contains(&relation) =>
                        ryo_programs::Supply::Embedded,
                    ryo_language::Coverage::Answers => match catalog.tree_reading(relation) {
                        ryo_relations::TreeReading::Filled => ryo_programs::Supply::Filled,
                        _ => ryo_programs::Supply::Tree,
                    },
                };
                Some(ryo_programs::RelationSupply { relation, supply })
            }).collect();
            ryo_programs::LinkedLanguage { vocabulary, supplies, declares }
        }).collect()
}
pub fn l3_load(ports: &Ports<impl CorpusPort + 'static, impl CorpusPort + 'static>, id: &ryo_plan::RuleId, rule: &ryo_lint::Rule, hosted: &[ryo_relations::HostedRelation],
               linked: &[ryo_programs::LinkedLanguage]) -> ryo_programs::LoadedRules {
    let text = ryo_ryoql::RuleText::Written(ryo_ryoql::QueryText::from(rule.query.to_string()));
    let rules = [ryo_programs::RuleSource { ordinal: 0u32.into(), tables: &[], rule: id, role: ryo_plan::RuleRole::Emits, text: &text, parameters: &[], observes: &[] }];
    let packs = [ryo_programs::PackSource { modules: ryo_ryoql::syntax::service::modules(&rule.query), rules: &rules }];
    let groups = [ryo_programs::LoadRequest { packs: &packs, hosted, languages: linked }];
    ports.load.load(ryo_lint::LoadGroups { groups: &groups }).remove(0)
}

/// step 4: each language's screen offer (lint builds it; execute's `share` prepares screens before workers open, M14)
pub struct ScreenOffer { pub vocabulary: ryo_language::WalkVocabulary, pub offers: Vec<ryo_screen::RelationOffer> }
pub fn l4_screen_offers(ports: &Ports<impl CorpusPort + 'static, impl CorpusPort + 'static>) -> Vec<ScreenOffer> {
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
                     observe: &'a Repository<'a, impl CorpusPort>, given: &'a ryo_language::GivenProjectInventory) -> ryo_cross_file::ProjectInputs<'a> {
    ryo_cross_file::ProjectInputs { root, authority: ryo_cross_file::ProjectAuthority::Disk(std::path::Path::new(root.as_ref())), scope: &observe.scope, given_inventory: given, corpus: observe.corpus, root_check: ryo_cross_file::ProjectRoot::Usable,
                                    inventory, observe }
}
pub fn l5_population(ports: &Ports<impl CorpusPort + 'static, impl CorpusPort + 'static>, programs: &ryo_programs::Programs, inputs: ryo_cross_file::ProjectInputs<'_>)
                     -> ryo_cross_file::ProjectPopulation<<Store as ryo_table::PackTables>::Packed, Kit> {
    ports.population.project_population(programs, &[0_u32.into()], inputs)
}
pub fn l5_select(ports: &Ports<impl CorpusPort + 'static, impl CorpusPort + 'static>, rule: &ryo_lint::Rule, paths: &[ryo_language::FilePath]) -> Vec<ryo_lint::ListedNumber> {
    let include = got(ports.globs.compile(&rule.include));
    let exclude = got(ports.globs.compile(&rule.exclude));
    let mut selected = Vec::new();
    ports.globs.select(paths, &[&include], &exclude, &mut selected);
    selected
}

/// a file's answers, decoded while the worker's dictionary is live (`AnswerWords::read`); what leaves is plain data
pub fn decode(answers: &ryo_execute::FileAnswers<Store>, rule: &ryo_plan::RuleId,
              findings: &mut Vec<ryo_lint::Finding>) {
    use ryo_table::StoredRead as _;
    for outcome in &answers.rules {
        // MOVE 29 Nov (mechanisms.md M1): a rule's answer is the store's packed answer rows, read in place
        if let ryo_execute::RuleAnswer::Rows { rows, words, .. } = &outcome.answer {
            let reader = rows;
            let subject = reader.cell(ryo_table::RowNumber::from(0), ryo_table::ColumnNumber::from(0));
            let line = reader.cell(ryo_table::RowNumber::from(0), ryo_table::ColumnNumber::from(1));
            let column = reader.cell(ryo_table::RowNumber::from(0), ryo_table::ColumnNumber::from(2));
            let text = match words.read().text(subject) { ryo_execute::AnswerWord::Known(known) => known.as_ref().to_owned(), ryo_execute::AnswerWord::Unknown => String::new() };
            findings.push(ryo_lint::Finding {
                rule: rule.clone(),
                subject: ryo_lint::Slot::Is(ryo_lint::Cell::Text(ryo_lint::HostText::from(text))),
                key: ryo_lint::FindingKey(Vec::new()),
                place: ryo_lint::Place::At { line: ryo_lint::Line::from(u32::try_from(u64::from(line)).unwrap_or_default()),
                                             column: ryo_lint::LineColumn::from(u32::try_from(u64::from(column)).unwrap_or_default()) },
                columns: Vec::new(),
            });
        }
    }
}

/// what one job hands back: plain findings and its hand-over (packed tables only)
pub struct JobOut { pub counters: Vec<ryo_execute::ScanCounters>, pub findings: Vec<ryo_lint::Finding>, pub handover: ryo_cross_file::Handover<Store> }

/// Open over shared preparation, scan and decode each file, receive the completed handover and close.
pub fn l6_job(root: &ryo_language::RootPath, ports: &Ports<impl CorpusPort + 'static, impl CorpusPort + 'static>, shared: &<Ex as ryo_execute::inbound::use_cases::scan::interface::ScanWorkers>::Shared<'_>, share: ryo_table::WorkerShare, corpus: &dyn ryo_corpus::outbound::corpus::interface::CorpusPort,
              files: &[(ryo_relations::FileId, ryo_corpus::OwnedCorpusEntry)], rules: &[ryo_execute::EnabledRule], rule: &ryo_plan::RuleId,
              observe: &WalkRepository<'_,impl CorpusPort>, population: &ryo_cross_file::ProjectPopulation<<Store as ryo_table::PackTables>::Packed, Kit>, out: &mut JobOut) {
    use ryo_execute::inbound::use_cases::scan::interface::{ScanUseCase as _, ScanWorkers as _};
    use ryo_cross_file::inbound::use_cases::receive::interface::ReceiveUseCase as _;
    // FIXES 29 Nov (levers.md L7, row 13's seam): the worker opens over the call's shared part; it borrows each prepared target
    
    let job_rules: Vec<ryo_execute::BindingPlace> = rules.iter().map(|enabled| enabled.binding).collect();
    let mut scratch = ports.scan.open(shared, share, ryo_execute::JobRules(&job_rules));
    let mut answers = ryo_execute::FileAnswers { rules: Vec::new() };
    for (file_id, entry) in files {
        let read = corpus.read(entry.as_entry());
        let path = match entry { ryo_corpus::OwnedCorpusEntry::Listed(p) => p, ryo_corpus::OwnedCorpusEntry::Stamped(e) => &e.path };
        let executable = corpus.executable(path);
        let file = ryo_execute::ScanFile {
            root, executable: executable.as_ref().map(|p| *p),
            file: *file_id,
            path: match entry { ryo_corpus::OwnedCorpusEntry::Listed(p) => p.as_ref().into(), ryo_corpus::OwnedCorpusEntry::Stamped(e) => e.path.as_ref().into() },
            language: ryo_execute::FileLanguage::Claimed(ryo_language::LanguageNumber::from(0)),
            read: read.as_ref(),
            rules: ryo_execute::EnabledRules { selection: ryo_execute::Selection::Individual, rules },
            naming: ryo_language::LanguageNaming::Detected,
            observe,
            project_tables: &[population],
            project: ryo_execute::ProjectNotes::Unwanted,
        };
        let mut sink = out.handover.file();
        let result = ports.scan.scan(file, &mut scratch, &mut answers, &mut sink);
        out.counters.push(result.counters);
        got(result.status);
        decode(&answers, rule, &mut out.findings);
        answers.clear();
    }
    ports.receive.receive(&mut out.handover);
    scratch.close();
}

/// step 6: the jobs over the scheduler, each with its own hand-over
pub fn l6_workers(bindings: &[ryo_execute::ScanBinding], root: &ryo_language::RootPath, ports: &Ports<impl CorpusPort + 'static, impl CorpusPort + 'static>, programs: &ryo_programs::Programs, requirements: &ryo_screen::ScreenRequirements, linked: &[ryo_programs::LinkedLanguage], offers: &[ScreenOffer],
                  hosts: &RequestHosts, paths: &[ryo_language::FilePath], corpus: &dyn ryo_corpus::outbound::corpus::interface::CorpusPort,
                  shards: &[Vec<(ryo_relations::FileId, ryo_corpus::OwnedCorpusEntry)>], rules: &[ryo_execute::EnabledRule], rule: &ryo_plan::RuleId,
                  observe: &WalkRepository<'_,impl CorpusPort>, population: &ryo_cross_file::ProjectPopulation<<Store as ryo_table::PackTables>::Packed, Kit>) -> Vec<JobOut> {
    let connections = ports.languages.connections();
    let screens: Vec<ryo_screen::ScreenLanguage<'_>> = offers.iter().zip(connections.iter()).enumerate().map(|(n, (offer, connection))| l4_screen_language(offer, connection, ryo_language::LanguageNumber::from(u32::try_from(n).unwrap_or_default()))).collect();
    let languages: Vec<ryo_execute::ScanLanguage<'_>> = connections.iter().zip(linked).zip(&screens)
        .map(|((connection, linked), screen)| ryo_execute::ScanLanguage { connection, linked, screen }).collect();
    let sources: Vec<ryo_language::SourcePath<'_>> = paths.iter().map(|path| ryo_language::SourcePath::from(path.as_ref())).collect();
    let places: Vec<_> = rules.iter().map(|enabled| enabled.binding).collect();
    let targets = [ryo_execute::ScanTarget { language: ryo_execute::FileLanguage::Claimed(0_u32.into()), bindings: &places }];
    let hosted: [&dyn ryo_execute::HostTables; 1] = [hosts];
    let vocabs: Vec<_> = connections.iter().enumerate().map(|(i,c)| ryo_cross_file::TransferVocabulary {
        language: u32::try_from(i).unwrap().into(), reasons: c.walk().unknown_reasons(),
    }).collect();
    let mut outs: Vec<JobOut> = shards.iter()
        .map(|_| JobOut { counters: Vec::new(), findings: Vec::new(), handover: ryo_cross_file::Handover::new(ryo_programs::load::service::symbols(programs), ryo_execute::AbsentWord::Missing, &vocabs) }).collect();
    let workers = ryo_table::Count::from(outs.len());
    let languages = &languages;
    let sources = &sources;
    let loads = [ryo_execute::ScanLoad { programs, requirements }];
    let hosted = &hosted;
    // FIXES 29 Nov (levers.md L7): `share` once per call, before the jobs are spread; each job opens over `&shared`
    use ryo_execute::inbound::use_cases::scan::interface::ScanWorkers as _;
    let shared = ports.scan.share(ryo_execute::ScanInputs { loads: &loads, bindings: &bindings, targets: &targets, languages, paths: sources, hosted });
    let shared = &shared;
    let mut jobs: Vec<Box<dyn FnMut(ryo_scheduler::JobNumber) + Send + '_>> = outs.iter_mut().zip(shards)
        .map(|(out, files)| -> Box<dyn FnMut(ryo_scheduler::JobNumber) + Send + '_> {
            Box::new(move |_job: ryo_scheduler::JobNumber| {
                l6_job(root, ports, shared, ryo_table::WorkerShare(workers), corpus, files, rules, rule, observe, population, out);
            })
        })
        .collect();
    got(ports.scheduler.run(&mut jobs, ryo_scheduler::JobCount::from(u32::try_from(shards.len()).unwrap_or_default())));
    drop(jobs);
    outs
}

/// step 7: the cross-file run over the jobs' hand-overs; its answers are read in place, packed
pub fn l7_cross_file(registered_work: ryo_table::Count, bindings: &[ryo_execute::ScanBinding], ports: &Ports<impl CorpusPort + 'static, impl CorpusPort + 'static>, programs: &ryo_programs::Programs, inputs: ryo_cross_file::ProjectInputs<'_>, paths: &[ryo_language::FilePath],
                     hosts: &RequestHosts, versions: &[ryo_corpus::FileVersion], outs: Vec<JobOut>, rule: &ryo_plan::RuleId, closed: &mut ryo_cross_file::ClosedPopulations<<Store as ryo_table::PackTables>::Packed>) -> Vec<ryo_lint::Finding> {
    use ryo_cross_file::inbound::use_cases::cross_file::interface::CrossFileUseCase as _;
    use ryo_table::StoredRead as _;
    let handovers: Vec<ryo_cross_file::Handover<Store>> = outs.into_iter().map(|out| out.handover).collect();
    let files: Vec<ryo_cross_file::RequestFile<'_>> = versions.iter().zip(paths).enumerate()
        .map(|(n, (version, path))| ryo_cross_file::RequestFile::Read { file: ryo_relations::FileId::from(u32::try_from(n).unwrap_or_default()),
                                                                     path: ryo_language::SourcePath::from(path.as_ref()), version })
        .collect();
    let rules = [ryo_cross_file::ClosedRule { rule: 0_u32.into(), binding: ryo_execute::BindingPlace(0_usize.into()), rows: ryo_execute::RowKeeping::OnePerKey }];
    let hosted: [&dyn ryo_execute::HostTables; 1] = [hosts];
    let requests = [ryo_cross_file::CrossFileRequest { programs, request: 0_u32.into(), inventory_files: &files, inputs, rules: &rules, files: &files, hosted: &hosted }];
    let answers = got(ports.cross_file.cross_file(ryo_cross_file::CrossFileRun { requests: &requests, bindings, registered_work },  // FLAGS 29 Nov: F6: the budget is `CrossFileEnv::Budget`
                                                  ryo_cross_file::Handovers(handovers), closed));
    let mut findings = Vec::new();
    for answer in &answers.rules {
        if let ryo_execute::RuleAnswer::Rows { rows, words, .. } = &answer.answer {
            let subject = rows.cell(ryo_table::RowNumber::from(0), ryo_table::ColumnNumber::from(0));
            // L41: a cross-file answer is decoded through its own `AnswerWords`
            let text = match words.read().text(subject) { ryo_execute::AnswerWord::Known(known) => known.as_ref().to_owned(), ryo_execute::AnswerWord::Unknown => String::new() };
            findings.push(ryo_lint::Finding {
                rule: rule.clone(),
                subject: ryo_lint::Slot::Is(ryo_lint::Cell::Text(ryo_lint::HostText::from(text))),
                key: ryo_lint::FindingKey(Vec::new()), place: ryo_lint::Place::Missing, columns: Vec::new(),
            });
        }
    }
    findings
}

/// Submit a source's crossings in the evaluator's order while each retained slice is borrowed.
pub fn carry_source<'t, S: ryo_table::Tables>(sink: &mut impl ryo_execute::CrossFileSink<S>,
    source: ryo_execute::CarrySource<'_>, buffers: &mut ryo_operators::FileBuffers<S>,
    file: ryo_relations::FileId, tables: impl IntoIterator<Item = ryo_execute::CarryTable<'t, S::Table>>)
    -> Result<(), ryo_table::TableError> where S::Table: 't {
    sink.carry(source, buffers, file, tables)
}

/// The cutting worker publishes its file's frontier before the coordinator receives the handover.
pub fn publish_frontier<S: ryo_table::Tables>(sink: &mut impl ryo_execute::CrossFileSink<S>, file: ryo_relations::FileId,
    binding: ryo_execute::BindingPlace, request: ryo_execute::RequestPlace, frontier: ryo_execute::CutFrontier<'_>) {
    sink.frontier(file, binding, request, frontier);
}

/// The rows entry asks its injected headings port before walking.
pub fn read_headings(port: &dyn ryo_lint::QueryHeadingsPort, query: &ryo_ryoql::RyoQlQuery)
    -> Result<Vec<ryo_lint::Heading>, ryo_lint::Message> { port.headings(query) }

/// Finish the scope key and changed file's encoded record before handing them to the store.
pub fn encode_kept(field: ryo_cache::KeyField<'_>, bytes: ryo_cache::RecordBytes<'_>)
    -> (ryo_cache::KeptKey, ryo_cache::KeptRecord) {
    let mut key = ryo_cache::KeyWriter::new();
    key.field(field);
    let mut record = ryo_cache::RecordWriter::new();
    record.bytes(bytes);
    (key.key(), record.record())
}

/// Step 8. The keeping adapter writes all changed scopes for this call in one update under the directory lock.
pub fn l8_keep(cache: &impl ryo_cache::outbound::cache::interface::CachePort,
               changed: impl IntoIterator<Item=(ryo_cache::KeptKey, ryo_cache::KeptScope)>) -> Result<(), ryo_cache::CacheError> {
    let mut updates = ryo_cache::Kept::default();
    for (scope, delta) in changed { updates.put(scope, delta); }
    cache.keep(&updates)
}

/// FLAGS 29 Nov: F4: the kept-run adapter an edge injects (`cached` over the cache's `memory` or `file`; `kept_run::factory::off()` in a one-call process, owner D4)
pub fn l2_kept_run() -> Arc<dyn ryo_lint::KeptRunPort> {
    Arc::new(ryo_lint::outbound::kept_run::factory::cached(ryo_cache::outbound::cache::factory::memory(kit()), kit()))
}

/// step 2 on a warm run: the scope is kept; a file whose content key hits is replayed, not scanned
pub fn l2_replay(cache: &dyn ryo_cache::outbound::cache::interface::CachePort, scope: &ryo_cache::KeptKey, file_key: &ryo_cache::KeptKey) -> Vec<ryo_cache::RecordNumber> {
    let mut replayed = Vec::new();
    {  // FLAGS 29 Nov: F4: no `keeps()`; the cached kept-run adapter runs this body, the Off adapter answers `Missing`
        let kept = got(cache.read());
        if let ryo_cache::ScopeLookup::Found(found) = kept.find(scope) {
            if let Some(record) = found.files.get(file_key) {
                let mut reader = ryo_cache::RecordReader::new(record);
                replayed.push(got(reader.number()));
                let _findings = got(reader.bytes());
            }
        }
    }
    replayed
}

/// The rows use case has checked the headings before the walk. Preserve those columns even for empty results.
pub fn l9_rows_report(headings: Vec<Vec<ryo_lint::Heading>>, findings: Vec<ryo_lint::Finding>,
                      unread: Vec<ryo_lint::Unread>, total: ryo_table::RowCount) -> ryo_lint::RunReport {
    let several = headings.len() > 1;
    let mut columns = Vec::new();
    if several { columns.push(ryo_lint::Heading::from("rule".to_owned())); }
    for heading in headings.into_iter().flatten() {
        if !columns.contains(&heading) { columns.push(heading); }
    }
    let mut rows = Vec::new();
    for finding in findings {
        let mut values: std::collections::BTreeMap<_,_> = finding.columns.into_iter().map(|c| (String::from(c.name), c.value)).collect();
        let mut cells: Vec<_> = columns.iter().enumerate().map(|(at, heading)| {
            if several && at == 0 { ryo_lint::Slot::Is(ryo_lint::Cell::Text(ryo_lint::HostText::from(finding.rule.to_string()))) }
            else { values.remove(heading.as_ref()).unwrap_or(ryo_lint::Slot::Nothing) }
        }).collect();
        if let ryo_lint::Place::At { line, column } = finding.place {
            for n in [u32::from(line), u32::from(column)] {
                cells.push(ryo_lint::Slot::Is(ryo_lint::Cell::Number(i64::from(n).into())));
            }
        } else { cells.extend([ryo_lint::Slot::Nothing, ryo_lint::Slot::Nothing]); }
        rows.push(ryo_lint::Row(cells));
    }
    columns.extend([ryo_lint::Heading::from("line".to_owned()), ryo_lint::Heading::from("column".to_owned())]);
    let shown = ryo_table::RowCount::from(rows.len());
    ryo_lint::RunReport { columns, rows, unread, total, shown }
}

/// lint's whole body for one request, cold: steps 1 to 9 (paths a and b; path c inside `Linter::lint`)
pub fn b_cold(ports: &Ports<impl CorpusPort + 'static, impl CorpusPort + 'static>, root: &ryo_language::RootPath, id: &ryo_plan::RuleId, rule: &ryo_lint::Rule, inputs: &ryo_lint::ScopeInputs, versions: &[ryo_corpus::FileVersion], closed: &mut ryo_cross_file::ClosedPopulations<<Store as ryo_table::PackTables>::Packed>, mut encode: impl FnMut(&[ryo_lint::Finding]) -> ryo_cache::KeptScope) -> Vec<ryo_lint::Finding> {
    let mut call = got(ports.kept_run.lookup());
    let _lookup = call.scope(0_u32.into(), inputs);
    let (corpus, paths) = l1_corpus(ports, root);
    let linked = l3_languages(ports);
    let loaded = l3_load(ports, id, rule, &[], &linked);
    let programs = &loaded.programs;
    // L85: the requirement cache is made with the loaded rules and kept beside them (build 139's `Program.requirements`)
    let requirements = ryo_screen::ScreenRequirements::default();
    let offers = l4_screen_offers(ports);
    let hosts = RequestHosts { shapes: Vec::new() };
    let given = ryo_language::GivenProjectInventory::default();
    let observe = Repository { corpus: &corpus, scope: ryo_language::ProjectSearchScope::Undeclared };
    let population = l5_population(ports, programs, l5_inputs(root, &paths, &observe, &given));
    let selected = l5_select(ports, rule, &paths);
    let enabled = [ryo_execute::EnabledRule { binding: ryo_execute::BindingPlace(0_usize.into()), syntax: ryo_execute::SyntaxGate::AnySyntax,
                                              rows: ryo_execute::RowKeeping::OnePerKey, request: ryo_execute::RequestPlace::from(0) }];
    let active = usize::try_from(u32::from(ports.workers)).unwrap().min(selected.len());
    let mut shards: Vec<Vec<_>> = (0..active).map(|_| Vec::new()).collect();
    for (index, selected) in selected.into_iter().enumerate() {
        let ordinal = u32::from(selected);
        let path = paths[usize::try_from(ordinal).unwrap()].clone();
        shards[index % active].push((ryo_relations::FileId::from(ordinal), ryo_corpus::OwnedCorpusEntry::Listed(path)));
    }
    let walk = WalkRepository { corpus: &corpus, supplied: std::collections::BTreeSet::new(), scope: ryo_language::ProjectSearchScope::Undeclared };
    let registered_work = paths.len().into();
    let bindings = [ryo_execute::ScanBinding { load: 0_usize.into(), rule: 0_u32.into(), slice: ryo_plan::BindingSlice::Ordinary,
        given: Box::new([]), layout: ryo_execute::BindingLayout::NoneNeeded, hosted: Box::new([]) }];
    let outs = l6_workers(&bindings, root, ports, programs, &requirements, &linked, &offers, &hosts, &paths, &corpus, &shards, &enabled, id, &walk, &population);
    let mut findings: Vec<ryo_lint::Finding> = Vec::new();
    let mut job_outs = Vec::new();
    for mut out in outs { findings.append(&mut out.findings); job_outs.push(out); }
    findings.extend(l7_cross_file(registered_work, &bindings, ports, programs, l5_inputs(root, &paths, &observe, &given), &paths, &hosts, versions, job_outs, id, closed));
    ports.kept_run.keep(call, &mut |put| put(0_u32.into(), encode(&findings)));
    findings
}

/// M3.12/47: pass both supplied overlays into the actual scope lookup (session/entry.rs:490-499,579-589).
pub fn overlay_lookup(
    call: &mut dyn ryo_lint::KeptCall, mut scope: ryo_lint::ScopeInputs, request: ryo_lint::LintRequest,
) -> ryo_lint::KeptLookup {
    scope.inputs.given_sources = match request.corpus {
        ryo_lint::Corpus::Given(sources) => sources.into(),
        ryo_lint::Corpus::Disk(_) => Arc::from([]),
    };
    scope.inputs.beside = request.beside.into();
    call.scope(0_u32.into(), &scope)
}

/// A warm call probes the same snapshot for each request and publishes its completed round once.
pub fn b_warm(port: &impl ryo_lint::KeptRunPort, inputs: &[ryo_lint::ScopeInputs],
              changed: &mut dyn FnMut(&mut dyn FnMut(ryo_lint::ListedNumber, ryo_cache::KeptScope))) -> Result<Vec<ryo_lint::KeptLookup>, ryo_cache::CacheError> {
    let mut call = port.lookup()?;
    let hits = inputs.iter().enumerate().map(|(i,input)| call.scope(u32::try_from(i).unwrap().into(), input)).collect();
    port.keep(call, changed);
    Ok(hits)
}

/// M3.24: acquire a single default pool, take the width from that instance, and use the caller's kit on it.
pub fn default_pool<I: instrumentation::Instruments>(kit: I)
    -> Result<ryo::linter::WorkerPool, ryo_scheduler::SchedulerError> {
    let unavailable = |message: String| ryo_scheduler::SchedulerError::Unavailable {
        reason: ryo_scheduler::SchedulerFailure::from(message),
    };
    let pool = rayon::ThreadPoolBuilder::new().build().map_err(|error| unavailable(error.to_string()))?;
    let width = u32::try_from(pool.current_num_threads()).map_err(|error| unavailable(error.to_string()))?;
    let scheduler = ryo_scheduler::outbound::scheduler::factory::rayon_over(Arc::new(pool), kit);
    Ok(ryo::linter::WorkerPool::over(Arc::new(scheduler), width.into()))
}

/// M3.24: replay at one worker stays on the thread entering the session.
pub fn inline_pool<I: instrumentation::Instruments>(kit: I) -> ryo::linter::WorkerPool {
    let scheduler = ryo_scheduler::outbound::scheduler::factory::sequential(kit);
    ryo::linter::WorkerPool::over(Arc::new(scheduler), 1_u32.into())
}

/// path (b): the bench's adapter over the SDK, ten workers, then the warm rerun
pub fn b_bench(pool: Arc<rayon::ThreadPool>, cache: std::path::PathBuf, requests: Vec<ryo::linter::LintRequest>,
               again: Vec<ryo::linter::LintRequest>) -> (Vec<Result<ryo::linter::LintReport, ryo::linter::LintError>>,
                                                         Vec<Result<ryo::linter::LintReport, ryo::linter::LintError>>) {
    let scheduler: Arc<dyn ryo_scheduler::SchedulerPort> = Arc::new(ryo_scheduler::outbound::scheduler::factory::rayon_over(pool, kit()));
    let pool = ryo::linter::WorkerPool::over(scheduler, ryo_scheduler::WorkerCount::from(10_u32));
    let mut languages = ryo::linter::LanguageRegistrations::default();
    got(ryo_python::register(kit(), &mut languages));
    let linter = ryo::linter::Linter::instrumented(languages, pool, ryo::linter::cache::at_with(cache, kit()), kit(), ryo::linter::report::check_session_line_with(kit()));
    let cold = linter.lint(requests);
    let warm = linter.lint(again);
    (cold, warm)
}

/// the SDK's `cache::at(dir)`: the kept cache's adapter over the running build's identity, wrapped by lint's factory; a
/// build lookup result stays in CacheLocation until the first nonempty request opens it (M3.23)
pub fn sdk_cache(directory: &std::path::Path) -> Arc<dyn ryo_lint::KeptRunPort> {
    let location = ryo_cache::CacheLocation { directory: ryo_cache::CacheDirectory(directory.to_owned()),
                                              build: ryo_cache::outbound::cache::factory::running_build() };
    Arc::new(ryo_lint::outbound::kept_run::factory::cached(ryo_cache::outbound::cache::factory::file(location, kit()), kit()))
}
/// the SDK's `cache::memory()`: reuse within the process (owner D4)
pub fn sdk_memory() -> Arc<dyn ryo_lint::KeptRunPort> {
    Arc::new(ryo_lint::outbound::kept_run::factory::cached(ryo_cache::outbound::cache::factory::memory(kit()), kit()))
}

// ---------------------------------------------------------------- execute's body for one file (inside `scan`)
/// execute's per-file view: the screen's `ScreenFile` and the operators' `PlanInputs` and `Resources`, over the worker's store
pub struct FileView<'w, R> {
    pub dictionary: &'w ryo_symbols::Dictionary,
    pub facts: R, // the validated slot's original provider columns
    pub tree: &'w ryo_tree::FileTree,
    pub tables: &'w [ryo_store::WorkerTable<Pool, Kit>],
    pub source: &'w [u8],
    pub path: &'w str,
}
/// the operators' resources for the open file: its path and bytes, and the worker's dictionary layer
pub struct FileResources<'w> { pub source: &'w [u8], pub path: &'w str, pub words: &'w mut ryo_symbols::Dictionary }
impl<R: ryo_table::TableColumns + Copy> ryo_screen::ScreenFile for FileView<'_, R> {
    type Tree = ryo_tree::FileTree;
    type Reader<'r> = R where Self: 'r;
    fn field_words(&self) -> &[ryo_table::CellWord] { &[] }
    fn projection_domain(&self, _: ryo_plan::BindingNumber, _: ryo_operators::FrontierPlace) -> ryo_screen::DomainDemand { ryo_screen::DomainDemand::Unneeded }
    fn find(&self, text: ryo_symbols::TextBytes<'_>) -> ryo_symbols::TextLookup { ryo_symbols::Lookup::find(self.dictionary, text) }
    fn any_word(&self, _relation: ryo_relations::Relation, _column: ryo_table::ColumnNumber,
                _matches: impl FnMut(ryo_screen::ScreenWord<'_>) -> ryo_screen::WordMatch) -> ryo_screen::WordScan { ryo_screen::WordScan::Unknown }
    fn parse(&self) -> ryo_screen::ParseRecovery { ryo_screen::ParseRecovery::Whole }
    fn test_text(&self, word: ryo_symbols::TextId, test: impl for<'a> FnOnce(ryo_symbols::TextBytes<'a>) -> ryo_screen::WordMatch) -> ryo_screen::WordMatch {
        use ryo_symbols::Lookup as _;
        test(self.dictionary.text(word))
    }
    fn facts(&self, _relation: ryo_relations::Relation) -> ryo_screen::Facts<Self::Reader<'_>> {
        ryo_screen::Facts::Rows(self.facts)
    }
    fn complete(&self) -> ryo_screen::Completeness { todo!() }
    fn path(&self) -> ryo_language::SourcePath<'_> { ryo_language::SourcePath::from(self.path) }
    fn read_in_part(&self) -> &[ryo_relations::Relation] { &[] }
    fn rows_known(&self, _relation: ryo_relations::Relation) -> ryo_screen::RowsKnown { ryo_screen::RowsKnown::Unknown }
    fn source(&self) -> ryo_language::ByteSlice<'_> { ryo_language::ByteSlice::from(self.source) }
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
    fn fill(&mut self, _input: ryo_operators::RelationInput, _demand: &ryo_operators::Demand, _buffers: &mut ryo_operators::FileBuffers<Store>, _: &mut ryo_symbols::Dictionary) -> Result<(), ryo_operators::OperatorFault> { Ok(()) }
    fn frontier(&self, _place: ryo_operators::FrontierPlace) -> ryo_operators::HeldRows<ryo_store::WorkerTable<Pool, Kit>> { todo!() }
    fn hosted(&self, _number: ryo_operators::HostedNumber) -> ryo_operators::HeldRows<ryo_store::WorkerTable<Pool, Kit>> {
        ryo_operators::HeldRows::Held(self.tables[0].clone())
    }
    fn observation(&self, _place: ryo_operators::BoundObservationPlace) -> ryo_operators::HeldRows<ryo_store::WorkerTable<Pool, Kit>> { todo!() }
    fn tree(&self) -> &Self::Tree { self.tree }
    fn phase(&self) -> ryo_operators::RunPhase<'_> { ryo_operators::RunPhase::File(ryo_table::CellWord::from(0)) }
    fn kind_words(&self) -> &[ryo_table::CellWord] { &[] }
    fn field_words(&self) -> ryo_operators::FieldWords<'_> { ryo_operators::FieldWords::Fixed(&[]) }
    fn native_extent(&self, _: ryo_operators::RelationInput) -> ryo_operators::NativeExtent { ryo_operators::NativeExtent::Filled }
    fn text_kinds(&self) -> &[ryo_operators::TextCarriage] { &[] }
    fn supplied(&self, _: ryo_operators::InputNumber) -> ryo_operators::HeldRows<ryo_store::WorkerTable<Pool,Kit>> { ryo_operators::HeldRows::Held(self.tables[0].clone()) }
}
pub struct ProbeRenderer;
impl ryo_operators::RenderRows for ProbeRenderer {
    fn render<'a>(&mut self, requests: impl Iterator<Item = ryo_operators::RenderRequest<'a>>,
        mut emit: impl FnMut(ryo_operators::RenderOutcome) -> Result<(), ryo_operators::OperatorFault>) -> Result<(), ryo_operators::OperatorFault> {
        for _ in requests { emit(ryo_operators::RenderOutcome::NotApplicable)?; }
        Ok(())
    }
}
impl ryo_operators::Resources for FileResources<'_> {
    type Render<'a> = ProbeRenderer where Self: 'a;
    fn renderer(&mut self) -> ProbeRenderer { ProbeRenderer }
    fn capture_path(&self, _: ryo_table::CellWord) -> Result<ryo_operators::CapturePath, ryo_operators::OperatorFault> {
        Ok(ryo_operators::run::service::capture_path(std::path::Path::new(self.path).into()))
    }
    fn absent_word(&self) -> ryo_symbols::TextId { 0_u32.into() }
    fn path(&self, _cell: ryo_table::CellWord) -> ryo_symbols::TextBytes<'_> { ryo_symbols::TextBytes::from(self.path.as_bytes()) }
    fn source(&self) -> ryo_operators::OpenFileBytes<'_> { ryo_operators::OpenFileBytes::from(self.source) }
    fn symbols(&mut self) -> &mut ryo_symbols::Dictionary { self.words }
}

/// The owner reserves the claimed language's unknowns before interning the names supplied in kind-code order.
pub fn x_prepare(programs: &ryo_programs::Programs, connection: &ryo_language::LanguageConnection,
                 linked: &ryo_programs::LinkedLanguage, offer: &ScreenOffer, rules: &[ryo_operators::RuleOrdinal],
                 kind_names: &[ryo_table::NameText<'_>])
                 -> (ryo_programs::BoundPrograms, ryo_screen::Screens, ryo_symbols::FrozenDictionary, Vec<ryo_plan::BindingNumber>) {
    use ryo_programs::Bind as _;
    use ryo_screen::inbound::use_cases::prepare_screens::interface::PrepareScreensUseCase as _;
    let prepare = Prices::new(ryo_screen::domain::price::service::PriceService::new(kit()), Cmp::new(kit()), Default::default(), Default::default(), kit());
    let bind = Bd::new(lower_service(), Prep::new(Kn::new(Cmp::new(kit()), kit()), kit()), ryo_relations::CatalogService::default(), kit());
    use ryo_symbols::Intern as _;
    let mut words = ryo_symbols::intern::service::seeded(ryo_programs::load::service::symbols(programs));
    for unknown in connection.walk().unknown_reasons() {
        let reason: &str = unknown.text.into();
        let display = format!("unknown: {reason}");
        words.reserve(ryo_symbols::TextBytes::from(display.as_bytes()));
    }
    let kind_words: Vec<_> = kind_names.iter().map(|&name| {
        let text: &str = name.into();
        let id = words.intern(ryo_symbols::TextBytes::from(text.as_bytes()));
        ryo_table::CellWord::from(u64::from(u32::from(id)))
    }).collect();
    let bindings: Vec<_> = rules.iter().enumerate().map(|(n,&rule)| ryo_plan::WorkerRule { rule, given: Vec::new(), binding: ryo_plan::BindingNumber(n.into()), slice: ryo_plan::BindingSlice::Ordinary }).collect();
    let active: Vec<_> = bindings.iter().map(|b| b.binding).collect();
    let bound = bind.bind(programs, ryo_programs::BindRequest { language: ryo_programs::BindLanguage::Claimed(linked), bindings: &bindings, kind_words: &kind_words }, &mut words);
    let language = l4_screen_language(offer, connection, ryo_language::LanguageNumber::from(0));
    let requirements = ryo_screen::ScreenRequirements::default();
    let screens = prepare.prepare_screens(programs, &requirements, &bound, rules, ryo_screen::ScreenTarget::Claimed(&language), &mut words);
    (bound, screens, ryo_symbols::intern::service::freeze(words), active)
}

/// A worker borrows prepared data, evaluates the two screens and fills directly into its store.
pub fn x_scan_body(stores: &Stores, connection: &ryo_language::LanguageConnection, version: &ryo_corpus::FileVersion,
                   observe: &dyn ryo_language::FileProject, relation: ryo_relations::Relation, shape: &ryo_table::Shape,
                   bound: &ryo_programs::BoundPrograms, screens: &ryo_screen::Screens, active: &[ryo_plan::BindingNumber],
                   base: &ryo_symbols::FrozenDictionary, share: ryo_table::WorkerShare, mut make_map: impl FnMut(&ryo_symbols::Dictionary, &mut ryo_symbols::Dictionary) -> ryo_table::WordMap) {
    use ryo_operators::Run as _;
    use ryo_screen::inbound::use_cases::screen::interface::ScreenUseCase as _;
    use ryo_table::TableWrite as _;
    let screen = Screen::new(ryo_screen::domain::clauses::service::ClausesService::new(kit()), ryo_screen::domain::witness_run::service::WitnessRunService::new(kit()), kit());
    let run = RunS::new(Kn::new(Cmp::new(kit()), kit()), ryo_operators::stops::service::StopsService::new(kit()), kit());
    let mut buffers: ryo_operators::FileBuffers<Store> = ryo_operators::run::service::open(stores, share);
    let mut words = ryo_symbols::intern::service::layer(base);
    let mut reader = ryo_language::WalkEngine::open(connection.walk());
    let mut tree = ryo_tree::FileTree::default();
    let mut symbols = <ryo_language::Symbols as Default>::default();
    let source = version.bytes.bytes();
    let request = ryo_language::WalkRequest { path: "a.py".into(), file: ryo_relations::FileId::from(0), source: source,
                                              naming: ryo_language::LanguageNaming::Detected, notes: ryo_language::NoteRequest::Wanted,
                                              fields: ryo_language::FieldRequest::Wanted };
    let prepared = ryo_operators::run::service::prepare(&mut buffers, shape);
    let mut on_file = |file: ryo_language::NumberedFile<'_>, _symbols: &mut ryo_language::Symbols| {
        let mut verdicts = vec![ryo_screen::Verdict::Run; active.len()];
        let mut scratch = ryo_screen::ScreenScratch::default();
        let emit = ryo_programs::bind::service::emit(bound, ryo_plan::BindingNumber(0_usize.into()));
        let mut writer = ryo_operators::run::service::write_filled(&mut buffers, &prepared);
        // the contents screen before the fill (M15), over the tree alone
        let unfilled: [ryo_store::WorkerTable<Pool, Kit>; 0] = [];
        let empty = ryo_operators::run::service::write(&mut buffers, &prepared, ryo_table::RowCount::from(0)).finish();
        let before = FileView { dictionary: &words, facts: ryo_operators::run::service::read(&mut buffers, &empty), tree: file.tree, tables: &unfilled, source: <&[u8]>::from(version.bytes.bytes()), path: "a.py" };
        screen.contents(&screens, &active, &before, &mut scratch, &mut verdicts);
        // the language fills into the store's writer, numbering the file's words in its own words (the visit's `fact_words`)
        let _answer = file.facts.fill(relation, &ryo_operators::Demand::Exists, file.fact_words, &mut writer);
        let slot = got(ryo_operators::run::service::filled(&mut buffers, writer));
        let tables = [];
        // the checks screen after it, reading the file's facts in place through readers of the worker's store, which `FileBuffers`
        // owns; the operators' inputs are handles (D2), so `run` takes the buffers mutably with no reader of their store alive
        let facts = ryo_operators::run::service::raw(&buffers, &slot);
        let view = FileView { dictionary: &words, facts, tree: file.tree, tables: &tables, source: <&[u8]>::from(version.bytes.bytes()), path: "a.py" };
        screen.checks(&screens, &active, &view, &mut scratch, &mut verdicts);
        if verdicts.iter().all(|verdict| *verdict != ryo_screen::Verdict::Run) { return; }
        ryo_operators::run::service::bind_words(&mut buffers, &slot, || make_map(file.fact_words, &mut words));
        let tables = [ryo_operators::run::service::bound(&buffers, &slot)];
        let mut inputs = FileInputs { tree: file.tree, tables: &tables };
        let mut resources = FileResources { source: <&[u8]>::from(version.bytes.bytes()), path: "a.py", words: &mut words };
        let _ran = run.run(ryo_programs::bind::service::plan(bound), emit.node, &mut buffers, &mut inputs, &mut resources);
    };
    got(ryo_language::NumberedReader::visit(&mut *reader, request, ryo_language::RelationNeeds(&[]), &[], observe, &mut tree,
                                            &mut symbols, &mut on_file));
}

// ---------------------------------------------------------------- path (c): `tm check` through the SDK, the SDK's names only
pub fn c_tm_check(languages: ryo::linter::LanguageRegistrations, root: std::path::PathBuf, cache: std::path::PathBuf, rule: &str, glob: &str, file: &str)
                  -> Vec<Result<ryo::linter::LintReport, ryo::linter::LintError>> {
    let pool = ryo::linter::WorkerPool::from(ryo::linter::Workers(core::num::NonZeroUsize::MIN));
    let linter = ryo::linter::Linter::new(languages, pool, ryo::linter::cache::at(cache));
    let id = got(ryo::linter::RuleId::try_from(ryo::linter::WrittenText::from("TM001".to_owned())));
    let query = got(ryo::query::RyoQlQuery::try_from(ryo::query::QueryView::from(rule)));
    let include = got(ryo::linter::Glob::try_from(ryo::linter::GlobSchema::from(glob.to_owned())));
    let mut rules = std::collections::BTreeMap::new();
    rules.insert(id, ryo::linter::Rule { observations: Vec::new(), query, applicability: ryo::linter::RuleApplicability::Always,
                                         parameters: std::collections::BTreeMap::new(), include: vec![include], exclude: Vec::new() });
    let request = ryo::linter::LintRequest {
        project_inputs: ryo::linter::ProjectAuthorityInputs { repository: ryo::linter::RepositorySource::FromCorpus, inventory: ryo::linter::ClosedInventory::FromCorpus },
        given_project_inventory: Arc::default(),
        source_language: ryo::linter::SourceLanguage::Recognized,
        root,
        project_search_scope: ryo::linter::ProjectSearchScope::Undeclared,
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: ryo::linter::Corpus::Disk(ryo::linter::CorpusListing::Listed(vec![ryo::linter::FilePath::from(file.to_owned())].into())),
        beside: Vec::new(),
    };
    linter.lint(vec![request])
}
/// what Tastemaker reads back: each finding's rule, place and subject
pub fn c_read_findings(reports: &[Result<ryo::linter::LintReport, ryo::linter::LintError>]) -> Vec<(String, &ryo::linter::Slot, u32, u32)> {
    let mut out = Vec::new();
    for report in reports.iter().flatten() {
        for finding in &report.findings {
            if let ryo::linter::Place::At { line, column } = &finding.place {
                out.push((finding.rule.to_string(), &finding.subject, u32::from(*line), u32::from(*column)));
            }
        }
    }
    out
}
'''
