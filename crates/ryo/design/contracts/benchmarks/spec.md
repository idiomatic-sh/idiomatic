# benchmarks: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.27 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.25 | the crate's build | open |

## 1. Purpose

The benchmarks measure Ryo: rule-by-rule parity with Ruff, Oxlint and Clippy, and the speed, memory, start-up and warm
figures of every cell of the bar table, each compared with build 139. They are not a Ryo crate and own no product
concept. They are kept apart from Ryo so that they call it only through the front door (the SDK and each language's
`linked(kit)`), crossing once per batch (the verification linter serves successive cases): no benchmark names an
engine crate, so moving engine code can never break
a measurement, and the same measurements judge the rebuild against build 139. At build 139 the work is the shared
harness `benchmark` (72,000 lines, 292 tests, plus `profile_tools` and `benchmark_contracts`), three linter benches
(Ruff 418, Oxlint 96 and Clippy 70 rules, 16,888 pack entries for 16,869 scored cases), four whole-run images
(`vec`, `vec_ts`, `vec_rust`
beside the executor, `tm` in
Tastemaker), the Asymptote locks and about twenty gate scripts in the evidence repository; eight internal Ryo names are
reached by benchmarks there, and none after the rebuild.

The scored population is Ruff 13,167, Oxlint 2,687 and Clippy 1,015. A multiset comparison by (rule, case name)
against the frozen Ruff cases.json leaves exactly these 19 pack-only identities and zero scored-only identities.

- I001/namespace-directory-from-import-firstparty-clean
- I001/namespace-directory-from-import-firstparty-misordered
- I001/namespace-directory-import-firstparty-clean
- I001/namespace-directory-missing-child-import-external-misordered
- I001/namespace-directory-missing-child-import-external-clean
- I001/namespace-directory-missing-child-from-import-external-clean
- I001/trailing-comment-passes-line-from-import-wraps
- I001/trailing-comment-reaches-line-from-import-fits
- I001/trailing-comment-passes-line-single-from-import
- I001/trailing-comment-passes-line-plain-import-stays
- I001/trailing-comment-passes-line-two-members
- I001/trailing-noqa-comment-passes-line
- I001/trailing-comment-passes-line-aliased-member
- I001/long-trailing-comment-short-from-import
- PYI047/stub_forward_reference_in_annotation
- PYI047/future_forward_reference_in_annotation
- PYI047/stub_forward_reference_in_nested_annotation
- PYI047/stub_noqa_flake8_pyi_code
- PYI047/stub_unused_private_alias

## 2. Scope

| In | Out |
|---|---|
| the harness `tools/benchmark` (binary `benchmark-collector`), `tools/benchmark_contracts`, `tools/profile_tools` | any Ryo crate's code (each crate's own micro-bench lives in its crate) |
| the lint images `vec`, `vec_ts`, `vec_rust` and their `*_metered` twins, in `crates/ryo/benchmarks/lint_images` | the Tastemaker product: it stays pinned to build 139's Ryo |
| the three linter benches under each language's `benchmarks/linters/` | the python and go provider benches (the languages work order) |
| the replay image `crates/tastemaker/benchmarks/project/live`: Tastemaker's captured calls replayed as one SDK `lint` call | judging a bar cell on a `*_metered` image |
| the Asymptote run templates and locks; the replay image and its receipt checks | the 294 frozen Tastemaker cases (they stay with Tastemaker) |
| the gate's bar table and the scripts that measure it (evidence repository) | a measuring point of its own inside Ryo |
| the profile runs, through the tools' profiler package `tools/profiler` (`ryo-profile`, `ryo-profile-alloc`) | the profiler package itself (outbound/profile's pages, ledger L77) |

## 3. Definitions

| Term | Meaning |
|---|---|
| parity | each rule's findings against its cases and against the pinned reference linter, scored the same way. |
| bar table | every gate cell: CPU and peak memory at one and ten workers, start-up, warm, one edit and store size, per workload. |
| build 139 | the perf branch tip, commit 2a207464c; its images at `/workspaces/ryo-reference-images/2a207464c/` are the reference. |
| NF | a cell's noise floor: the gap between build 139's medians in two copies of itself, raised on a timing cell to the narrower copy's pass spread. |
| nf139 | the noise-floor window: build 139's images measured against a second copy of themselves. |
| image | a release binary that runs one linter request end to end through the SDK (`vec`, `vec_ts`, `vec_rust`) or replays Tastemaker's calls (`tm`). |
| `*_metered` image | an image that passes the real measuring adapter (`ryo_profile`'s `factory::on(TraceFile)`); for diagnosis, never a judged cell. |
| `CHECK_SESSION live` | the line an image prints with build 139's count and clock keys (the seven phase placeholders `0` in every image, decision 8); the gate scripts read it by name. |
| `CHECK_SESSION clocks` | the line a `*_metered` image prints with nine measured fields (prep, read_parse, first, second, project, assembly, admission, bound_proofs, worker_cpu), from its kit's `RunClocksPort::clocks`. |
| the kit | the injected measuring adapter `instrumentation::Instruments`; the SDK's re-exported `InstrumentsOff` in every judged image. |
| the store | the kept-run adapter a linter is handed: `cache::off()` (keeps nothing), `cache::memory_with(kit.clone())` (within the process) or `cache::at(dir)` (on disk). |
| receipt | a digest of an image's answers, compared byte for byte before any timing comparison. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| sdk, python, typescript, rust (all nine languages for the replay image), measure (the `Instruments` bound of the lint images' `run`), profile (the `*_metered` images' real kit) | build 139's lock, unchanged; divan for the harness bench | Asymptote, the gate scripts (`short-check.sh`, `landing-gate.sh`, `window-nine.sh`, `gate-window.py`, `price-line-run.py`, `three-scores.py`) | request (one `lint` call); the images once per process |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
// The benchmarks offer nothing to Ryo; what is fixed is how each one is run. The process contracts (command lines,
// stderr keys, the tracing event) are listed in the table below this block; the gate scripts read each by name.
```

| Process contract (unchanged in name and meaning) | Read by |
|---|---|
| `vec\|vec_ts\|vec_rust [--retain-findings] PACK REQUEST OUTPUT`: findings JSONL out | price.py, quiet-nine.py, window-warm.py, gate-window.py |
| `tm --tm-batch MANIFEST OUT [--workers N]`: one receipt line per manifest line (`exact`/`different` with the digest and any unknowns' JSON, or `refused`), then `REFUSAL` lines on stdout | full.py, switch-reference.py, startup-nine.py, landing-pairs.sh, gate-window.py's replay part (decision 5) |
| `tm --mixed PACK REQUEST OUT` | check_scope.py, switch-reference.py |
| `tm --tm-batch-retained ROOT MANIFEST OUT` | store_matrix.py only (no gate) |
| `CHECK_SESSION live` (stderr in the lint images; stdout after the receipts in `tm`, where build 139's replay printed `CHECK_SESSION programs=..`): build 139's 27 keys in its order, `calls requests failed_calls programs bindings sources reads parses distinct_pairs skipped evaluated productive empty refused prep read_parse first second project assembly admission bound_proofs literal_positions certified_pairs requirement_programs requirement_bindings visit_projects` (sdk session/measure.rs:59-74 at 2a207464c), the clock keys `0` | full.py:48-50 (the first line that starts with `CHECK_SESSION`; asserts the seven stages present), measure.py |
| `CHECK_SESSION clocks` (stderr, `*_metered` images only): the nine keys in section 5.1 with readings, from `RunClocksPort::clocks` (ledger L86) | profile_evidence.rs (fails on a missing clock), the per-phase comparison (decision 8) |
| stderr `HARNESS_STARTUP`, `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS` | printed where lint can count them |
| tracing target `ryo::node_counters`, event `run`, fields runs, nodes (in the harness's process, from `report::node_counters_event()`) | profile_evidence.rs, writer.rs |
| `benchmark-collector bench <pack>` and `benchmark-collector profile <target>` | Asymptote |

Use the replay wrapper below. Omitted and supplied-empty indices have distinct identities. Request
repository overrides root-specific then default authority; Given and Disk(path) map directly, Scoped maps disk or
Given plus Declared roots. Explicit closed list (including empty) overrides the root index. Intern canonical ordered
paths by content in Arc<[FilePath]> across distinct keys, cache index reads by path. Put selected corpus and
independent ProjectAuthorityInputs { repository, inventory } on every request; given entry observations are distinct
evidence. Retained identity includes both indices and inherited inventory content. Reserve slots by first
(pack,request,explicit closed path); register read/decode/registration failures there and batch only valid requests
once. Digest each distinct answer inside the measured process before fan-out. In manifest order including repeated
ids write {id}\texact|different\t{digest} plus any unknown pairs, or {id}\trefused\t\n. Count reasons per
invocation, print REFUSAL\t{n}\t{reason} sorted by reason. --mixed refuses a partial with "partial answer requires
typed unknown output" before writing output. One worker enters WorkerPool::current_thread(kit.clone()) on main;
multiple workers use Workers(nonzero).

Read counts from the first CHECK_SESSION live record; read prep read_parse first second project assembly admission
bound_proofs worker_cpu from CHECK_SESSION clocks, compare the first seven, accept signed admission. Reject missing
or malformed readings on diagnostic runs. Only archived logs use live/unqualified timings. Preserve each
library/point/tool METER row.

### 5.2 Ports (what the crate needs or implements)

```rust
// What a benchmark may call in Ryo: the SDK and each language's `linked(kit)`, nothing else (edges/sdk/api.txt:77-91,
// :146-148; languages/api.txt:41-67). `Linter::new` has no benchmark caller: every benchmark prints build 139's session lines
// or reads its event, so each passes a report adapter (owner D6, ledger L49).

/// Builds a linter that also takes a measuring adapter and a session-report adapter; every image and the harness's
/// local engine adapter call it, with the store build 139's cache maps to (decision 10) and the SDK's
/// `InstrumentsOff` (the `*_metered` images: `ryo_profile`'s `factory::on(TraceFile)`).
pub fn ryo::linter::Linter::instrumented<C: KeptRun + 'static, K: Instruments, R: SessionReportPort + 'static>(languages: LanguageRegistrations<K>, pool: WorkerPool, cache: C, kit: K, report: R) -> Linter;

/// Lints a batch of requests, one report or error per request, in order; a lint image makes one call per process,
/// the replay image one batch over the manifest's successfully registered distinct requests (decision 1).
pub fn ryo::linter::Linter::lint(&self, requests: Vec<LintRequest>) -> Vec<Result<LintReport, LintError>>;

/// The store that keeps nothing: a one-call process (the cold images, `--mixed`, a harness run on a fresh state).
pub fn ryo::linter::cache::off() -> impl KeptRun;
/// The store that keeps answers within the process: a linter called again (the replay, the harness's
/// per-verification linter).
pub fn ryo::linter::cache::memory() -> impl KeptRun;
/// The store on disk, build 139's `Cache::At(dir)`; refused with the store's text when the running build cannot be
/// identified at request time. The warm and one-edit images, `--tm-batch-retained`, a harness run on a retained state.
pub fn ryo::linter::cache::at(directory: PathBuf) -> impl KeptRun;

/// The report that writes build 139's `CHECK_SESSION live` lines; its clones share one tally, so an image keeps a
/// clone and calls `write(&mut dyn Write)` after `lint`.
pub fn ryo::linter::report::check_session_line() -> CheckSessionLineAdapter<InstrumentsOff>;
/// A diagnostic line report observes the composing kit across all worker joins.
pub fn ryo::linter::report::check_session_line_with<I: Instruments>(I) -> CheckSessionLineAdapter<I>;
/// The metered harness reports node counters through its own kit.
pub fn ryo::linter::report::node_counters_event_with<I: Instruments>(I) -> impl SessionReportPort;
/// The report that emits the `ryo::node_counters` `run` event the harness reads.
pub fn ryo::linter::report::node_counters_event() -> impl SessionReportPort;

/// A pool of `n` workers; explicitly sized images use a NonZeroUsize (decision 13).
impl From<Workers> for ryo::linter::WorkerPool;

/// Links metadata for schema readers; a fixed word stated twice or empty
/// is refused, printed through its `Display` (ledger L53).
pub fn ryo_<language>::linked<I: Instruments>(kit: I) -> Result<LanguageConnection, FixedNamesError>;
/// Python with parser settings, where a bench sets the target version.
pub fn ryo_python::linked_with_settings<I: Instruments>(settings: PythonParserSettings, kit: I) -> Result<LanguageConnection, FixedNamesError>;

// The harness keeps its own hex surface (39 public traits with `ProfileUseCase` and `ProfileToolsPort` restored);
// its `EnginePort`, its one door to the SDK, is carried unchanged (decision 7).
```

### 5.3 Factories (how an edge builds it)

```rust
// Each image is its own [[bin]] whose `main` picks its kit; there is no cargo feature that picks a tool.

/// A plain image (`vec`, `vec_ts`, `vec_rust`): build 139's Jemalloc allocator module; calls the shared
/// `ryo_lint_images::run(provider, finalize_findings, instrumentation::Off, written_nothing)`, which composes
/// `Linter::instrumented(languages, WorkerPool::from(Workers(n)), store, kit, report::check_session_line())`, the
/// store `cache::at_with(root.join(".ryo_cache"), kit.clone())` for `--retain-findings`, else `cache::off()`, and after `lint` writes
/// the report's lines to stderr where build 139 called `print_measurement()`.
fn main();
/// A measuring image (`vec_metered`, `vec_ts_metered`, `vec_rust_metered`): its own `main` with the same allocator
/// module, no `include!`; passes `run` the kit `factory::on(TraceFile(..))` and a `written` that prints the kit's
/// clocks and per-tool rows after the report, then calls kit.finish() before returning.
fn main();
/// The replay image (`tm`): `--tm-batch` over `cache::memory_with(kit.clone())`, `--tm-batch-retained` over `cache::at_with(namespace, kit.clone())`,
/// `--mixed` over `cache::off()`, each with `InstrumentsOff` and a `report::check_session_line()` clone (decision 1).
fn main();
```

### 5.4 Key types

Production lint, replay and validation build sdk::LanguageRegistrations::default() and pass the same mutable bundle to
each provider’s register(kit.clone(), &mut languages) in caller order. Configured Python calls register_with_settings.
The SDK records each checked connection and its typed worker at the same ordinal. Linter::instrumented consumes
LanguageRegistrations<K> with the matching kit. Direct connection metadata reads can still call linked.

ReportTitle and ProviderSetting own opaque text with both String conversions and AsRef<str>. WorkerCommand returns
its original borrowed argument through the inverse conversion. The heap formatter reads u64::from(&heap.allocations)
and u128::from(&heap.bytes) from the same borrowed totals in both ordinary and companion image branches.

The product query-run and zero-file registrations use command_test.rs FUNCTIONS over sample and empty roots.
Run `ryo query run --root ROOT --text FUNCTIONS` from the command fixture; zero-file uses a fresh empty directory.
Record the actual root-relative file paths and SHA-256 digests in input-files.json: the pinned sample has only
lib.rs and the zero-file map is empty. Each capture saves its query bytes in query.ryoql.
Capture the launched product PID in work/product.pid and keep
perf script headers with comm and pid/tid. Attribute CLI samples to that PID, P12 to zero-file, P39 to the linked
release ryo image and P40 to the actual compilation unit.

```rust
// The benchmarks define no type in Ryo's tree. The harness's own types (its contracts in tools/benchmark_contracts)
// use PhaseObservation for the optional worker intervals and WorkerProtocol for command dispatch (api.txt).
```

The wrapper takes subcommand, retained root if used, manifest, output, workers and independently optional index
paths. Clear both TM_CORPUS_INVENTORIES and TM_CORPUS_PROJECTS; export only supplied paths for the 139 child with
historical argv. Candidate receives --inventories PATH and/or --projects PATH only when supplied, neither
environment variable. Verify actual argv and child environment against each layout, compare logical inputs, digests,
workers, receipts and ordered REFUSAL lines at one and ten workers. Plant one changed authority.
Select namespace under the supplied root using framed index presence and content digests plus inherited inventory
content. Hash once per distinct input, distinguish omitted and present-empty, preserve per-request differences and
existing namespaces. Change index bytes with identical resolved paths and verify a miss under the same root.
In inline_skipped join by file and start_line and retain byte order. Restrict that binding’s skip-line regex to
comments whose (file,start_line) occurs in import_positions. Keep skip_positions for other consumers, scan all
comments for skip_file and off/on, preserve multiline, final-line and suppression semantics.

The shared image converts a provider refusal to its Display text before propagation through main. All six mains
therefore retain the rejected spelling on stderr before creating the requested output.

Only profile_tools::observe and collect call observe_before. Keep that helper and its Deadline private.
The sheet identifies each retained entry point and its moved caller or public contract bound.

All benchmark packages have zero Cargo features and export only production items. Unit tests own their mocks.
The BDD, performance and collector targets keep their own setup. Each package tests the adapters it implements.
Its tests construct local inputs and assert results, errors and side effects directly. tests.tsv records the behaviors.
Ruff, Clippy and Oxlint each test their own preparation directory, operational errors, rule configuration,
canonical identity texts, deterministic settings and pinned version. No test imports another package’s test code.
The image probe passes a local provider, kit, findings finalizer and completion callback to the listed run function.
The replay process test compares the benchmark’s receipt order, refusal records and output bytes.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-BENCHMARKS-1 | Parity MUST be each rule's findings against its cases and against the pinned reference linter, scored the same way (Ruff from its frozen case file, Oxlint and Clippy from the packs' own cases). | scenarios `Finding order does not change agreement`, `A duplicate finding is significant`, `Both contestants agree`, `A language bench passes when every default passes and writes only the deterministic measures of the worker's document` |
| REQ-BENCHMARKS-2 | Each workload-specific cell (the eight corpus sets and six replay cells in section 8) MUST be measured by `gate-window.py`, which runs build 139's images and the new images through each layout’s physical command for the same logical input in one window, and judged by `gate-compare.py`. | `gate-compare.py` exits 1 on missing/extra cells, incorrect physical invocation or changed logical arguments, inputs or workers, failed producer, an unequal answer, an arm without three passes or on another CPU set (test `gate_G13_planted_failure`, plant-9-gate-compare.sh) |
| REQ-BENCHMARKS-3 | Benchmark execution MUST use the SDK and language connections linked with the injected kit, crossing once per batch (the verification linter serves successive cases); none MAY name an engine crate. | `internal-package-allowlist` on every benchmark manifest; the front-door greps (brief section 5) |
| REQ-BENCHMARKS-4 | Measuring MUST cost no more than at build 139: every judged image passes the SDK's `InstrumentsOff`, so it reads no clock in Ryo's code; the harness keeps build 139's five process-time samples bounding four worker intervals (measurement/phases.rs, `samples: [Duration; 4]`); the replay computes its digest in its own process, as build 139. | gate-nocopy.md G1 (instructions +0.2% or less) and G5 (no real-tool symbol in `tm`, `vec`, `vec_ts`, `vec_rust`), four_worker_intervals (complete and incomplete worker records), brief S8 and S12 |
| REQ-BENCHMARKS-6 | Rewrite I001 over general relations from the start. Keep cases, Ruff parity and 587 byte-equal fastapi findings. | 413 M finishing Ir, 0.22 s isolated fastapi, fastapi and dagster CPU1 better beyond NF (i001_fastapi); record remainder under upgrades section 7.6. |
| REQ-BENCHMARKS-5 | The reference findings, pinned images and frozen pack MUST be checked by digest before any comparison, and the gate MUST fail, never warn, on a changed answer or a cell worse than build 139 beyond its noise floor. | scenarios `Mutated workload loses certification`, `Certified workload changed`; tests `gate_G2_planted_failure`, `gate_G13_planted_failure` |

The shared replay runner owns report formatting, parsing and their regression tests in its dev-tooling package.
Engine packages consume the runner through development dependencies.

For component replays, the collector records the selected case, capture digest, revisions, tool settings,
checked result and measured work. Compare reference and candidate only after both pass verification on that
same capture. For the metered executable, validate the independent workload expectations and retain raw tool
outputs. Use the expected production point, input identity and workload settings to relate the two runs.
The [shared runner contract](../profiling.md#replaycase-and-the-shared-runner) defines the sample boundary.
The existing SDK replay identity, N/4N growth and release-bar measurements keep their own receipts.

## 7. Behaviour

```gherkin
Feature: the gate against build 139

  Scenario: a changed answer
    Given the twelve workloads and their reference findings
    When short-check runs on the new tree and one finding differs
    Then the step is red and the gate fails

  Scenario: a cell worse than build 139
    Given build 139 and the new images measured in one quiet window, three passes each
    When a judged cell's median is above build 139's median times one plus its noise floor
    Then gate-compare exits 1 and the cell FAILs

  Scenario: a noisy window
    Given a window whose build 139 pass spread on a cell is more than twice its nf139 spread
    When gate-compare reads that cell
    Then it exits 2 and the window is run again

  Scenario: a changed reference
    Given a reference image or the frozen pack whose digest no longer matches
    When any comparison starts
    Then it stops before measuring

Feature: front door only

  Scenario: a benchmark manifest names an engine crate
    Given a benchmark Cargo.toml that lists an engine crate
    When Tastemaker checks the manifest
    Then internal-package-allowlist fails it

Feature: measuring images

  Scenario: a plain image
    When `vec` runs a request
    Then it passes InstrumentsOff, prints its CHECK_SESSION live line with the seven phase placeholders at 0, and prints no
      CHECK_SESSION clocks line

  Scenario: a metered image
    When `vec_metered` runs the same request
    Then it prints the CHECK_SESSION clocks line with build 139's clock keys and readings, and one METER row per entered point and emitting tool
    And no gate cell reads it

Feature: the harness's event

  Scenario: node counters in process
    Given the harness's local engine adapter composed with report::node_counters_event()
    When it runs a request under the harness's tracing subscriber
    Then the subscriber records a ryo::node_counters run event with runs and nodes

Feature: the replay image

  Scenario: byte-equal receipts through the SDK
    Given a captured Tastemaker manifest replayed on build 139
    When it is replayed through the SDK as one lint call over its successfully registered distinct requests
    Then the receipts, the unknowns' JSON and the refused lines equal the executor path's byte for byte
```

The eight configured Ruff links (commands twice, measure, context_case, future_directives, prepared_engine and
suppression_fragment twice) pass PythonParserSettings::new(target) and the selected kit, preserving the Py314 and
Py315/Latest conversions. Propagate each fixed-name error before running the case.

## 8. Performance

Root retains the measured 7.3% join gain at 35,393,101,848 Ir or fewer. For the replay, the six judged keys
are cpu1, wall1, wall10, heap1, heap10 and startup_wall. Use the same keys for self-floors and comparisons.

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| perf row 57: each linter image ends without dropping its session (fastapi one core -141.4 M instructions, -0.74%) | `exit_process` in lint_images/main.rs (main.rs:209 at build 139), moved as is | lint's promise that every kept record is on disk before `lint` returns |
| perf row 37: the binary picks the allocator | `allocator.rs` in the images (the `*_metered` mains include the same module) and the replay image | none |
| the replay's own teardown skip: `std::process::exit(0)` in the `--tm-batch` completion callback | tm_main.rs (L56-59 at build 139), carried | lint's promise that every kept record is kept before `lint` returns |
| every live row's measurement | quiet-nine.py, startup-nine.py, window-warm.py, the `CHECK_SESSION` counters, price-line-run.py (brief item 7) | the process contracts of section 5.1, unchanged |

| Mechanism it must not change | Why |
|---|---|
| no clock read in Ryo's code on a judged image (`InstrumentsOff`); the harness's five samples bounding four worker intervals | every cell would move by the clocks' cost and lose its comparison with build 139 |
| the replay's batching: one `lint` over the manifest's successfully registered distinct requests (decision 1) | every replay cell's CPU, wall, heap and start-up is set by it |
| the replay's digest computed in its own process, as build 139 | the gate times the replay process whole (`wait4`), so the replay cells stay comparable |
| M45: the Tastemaker image replays through the SDK | the replay image links no Tastemaker product code |
| the nine clocks keys and the seven phase-comparison meanings | the per-phase comparison with build 139 (decision 8) |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| every judged bar cell (brief section 2) | build 139's median, re-measured in the same window | median(new) <= median(b139) x (1 + NF); store: + NF bytes |
| gate-nocopy.md G1 instructions per crate and total | Callgrind on fastapi, dagster, hono, ripgrep and the replay over the ryo manifest (decision 5) | +0.2% for total and crates with at least 1% share; smaller crates only in total. Root also retains the 7.3% gain. |
| gate-nocopy.md G3 allocator calls | `price-malloc-calls.py` | +0.5% or less |
| parity scores | Ruff 12,770 of 13,167; Oxlint 2,644 of 2,687; Clippy 1,015 of 1,015 | unchanged |

Check physical argv and child environment per layout; require equal logical inputs, digests and workers. Replay
judges CPU1, wall1, wall10, peak1,
peak10 and empty-manifest startup only; ordinary workloads keep warm/edit/store. Generate floors from identical
build-139 replay arms. Fail for missing, extra or regressed cells or unsuccessful child; plant all four and changed
workers/argv in real two-arm commands. Include root in G1/G3; G1 counts sub-1% shares in total only. Store uses
additive byte floor.

Measure the same operation on fixed N and 4N inputs with identical workers, pinned inputs and collector on both
arms. Emit ns-per-element=tN/N, ns-per-element-4n=t4N/(4N), growth-percent=100*((t4N/(4N))/(tN/N)-1); compare all
three. Restored harness runs against the pinned implementation too.

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `Linter::instrumented` | languages, `WorkerPool::from(Workers(n))`, `cache::off()` or `cache::at_with(root.join(".ryo_cache"), kit.clone())`, `instrumentation::Off`, `report::check_session_line()` | the shared `run` of each plain image |
| `Linter::instrumented` | the diagnostic kit from `factory::on(TraceFile(..))`, its `check_session_line_with(kit.clone())` report, the same languages, pool and store | the shared `run` of each `*_metered` image |
| `Linter::instrumented` | languages, current_thread(kit.clone()) at one worker or from(Workers(nonzero)), `cache::memory_with(kit.clone())` (`--tm-batch`), `cache::at_with(namespace, kit.clone())` (`--tm-batch-retained`) or `cache::off()` (`--mixed`), `instrumentation::Off`, `report::check_session_line()` | the replay image, once per process |
| `Linter::instrumented` | languages, `WorkerPool::try_default(kit.clone())?`, `cache::memory_with(kit.clone())` (the per-verification linter), `cache::off()` (a fresh run) or `cache::at_with(path, kit.clone())` (a retained run), `instrumentation::Off`, `report::node_counters_event()` | the harness's local engine adapter |
| `ryo-profile`, `ryo-profile-alloc` | the tools' profiler package `tools/profiler`, built with the tools' manifest (ledger L77, L86) | the collector's profile runs |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| an engine crate's type or service | the SDK composes it behind `Linter` |
| a real measuring tool in a plain image's `main` or in the `ryo` binary | only the `*_metered` images pass `factory::on(TraceFile(..))` |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| F1 the lint images' `bench-hooks` feature and `sdk::print_measurement()` | the `report::check_session_line()` adapter, written where build 139 called `print_measurement()` |
| F5 kept-run storage | Pass at_with for retained, memory_with for reusable, off for one-call. Each constructor receives the report and selected kit. |
| F13 the collector's `heap-profile` cargo feature | one separately linked system-allocator worker per linter, selected before sealing |
| F16 the harness's `fixtures = ["ryo/fixtures"]` | the harness declares no features and has no self dev-dependency |
| the lint images' `metered` feature and `RYO_INSTRUMENTS` | the `*_metered` images are their own `[[bin]]`s with their own `main`; each passes `factory::on(TraceFile(..))` |

| Measuring point | Where | Rows in / out |
|---|---|---|
| none | the benchmarks are the measuring side: they read the SDK's and the engine crates' points through the images and attribute every observer by crate (`--by-crate`) | no |

Places with deliberately no point: one instruction, sample, heap site or allocator call attributed to a crate (per
element).

Construct Linter::instrumented separately in each store arm with languages, pool, concrete store, kit.clone(),
report.clone(); return the common Linter. Use cache::at_with(path, kit.clone()) for retained,
cache::memory_with(kit.clone()) for reusable and cache::off() for fresh. Open/build errors are per-request
Execution; failed publication preserves answers.

Create one LanguageRegistrations<K> in run. Pass target, kit.clone() and &mut registrations to the callback.
Use its returned LanguageName for SourceLanguage::Named and move the populated bundle into Linter::instrumented.
Default registers the image’s provider. Python also registers Py310 for python-target=3.10. Each callback returns
its canonical name (python, typescript or rust) after registration succeeds. Any other explicit target returns
ProviderError::Unsupported with the original spelling before opening output.
Inject a finalizer once on
sorted findings: Python deduplicates locations; Rust and TypeScript keep them. Preserve newline, flush and status.
Plain mains exit before session teardown; metered mains write report, clocks and METER after join, call
InstrumentsPort::finish on the kit, then return.

The replay image writes one record per input in manifest order, including repeated IDs and per-request refusals.
The process check compares those bytes with the captured output.
Controlled observers share one session per FIFO, with per-thread Callgrind transitions. The combined kit uses five
in-process tools. Keep raw calls, cycles, instructions, cache_misses and branch_misses and derive IPC only when
instructions and cycles are supported and cycles are nonzero.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | How the `tm` image replays once the executor goes | as build 139's `batch_mode_with_workers` through the SDK: one result slot (registration refusal or SDK result) per distinct (pack, request, inventory) key in first-line order and ONE `lint` over valid requests; per manifest line `{id}\t{exact\|different}\t{digest}` with `\t` and the unknowns' JSON (each [file path, reason]) when there are any, or `{id}\trefused\t`, then `REFUSAL\t{n}\t{reason}` on stdout; the digest is sha256 over `write_finding`'s byte form, lines sorted, `\n` for none, computed once per distinct answer before fan-out in the process; the `--tm-batch` flags and output kept; both paths run on build 139 first with byte-equal receipts, otherwise stop and send both receipts to the owner before any rebaseline | Accepted | the owner accepted the replay through the SDK; the batching, the receipt line and the unknowns' form are the code's (2a207464c:crates/ryo/crates/executor/src/check_session/replay.rs:122-140, :175-221, :250-277; check_session.rs:1521) |
| 2 | Where the three lint images go | `crates/ryo/benchmarks/lint_images`, its own workspace beside `retention`; the build script reads the path from one place | Accepted | their crate is deleted; one place keeps the image build stable |
| 3 | The harness's three `values` strings | the harness owns the inactive execution and resource-route compatibility targets; its node-counters target has a live emitter | Accepted | it already holds its own ten; `values` goes |
| 4 | `ProfileUseCase` and `ProfileToolsPort` | restored as main had them (main's `linux` adapter, jeprof and perf, called by the three linters' `composition/profile.rs`); `profile_tools` stays the collector's `profile` library and implements no port | Accepted | a designed contract is never dropped; an adapter over `profile_tools` would change what the port measures |
| 5 | Repair the gate before the build | Price the candidate-linked live product independently at its original worker count, equal Root SARIF and at most 35,393,101,848 Ir; warm/edit/store remain due at migration (gate-outcome §8.3).  landed (build/ports/stage2/gate-repair.md, plants 1 to 9): sheet defect rows G1, G2, G3, G4, G5, G6, G7, G12, G13 and G16 (nf139); before bead .26 builds its first image, the script changes for this build, each with a plant: the identity steps check receipts through `--tm-batch` and `--mixed` (and check_scope) only; gate-window.py's `check` part becomes a `replay` part (`tm --tm-batch` at one and ten workers, under the heap observer, and empty-manifest start-up) and `gate_rule.BENCHES` names `replay` for `check`; price-line-run.py's `root` workload becomes the replay over the ryo manifest; landing-pairs.sh runs `--tm-batch`; tip-pack.sh and images.sh read the pack paths and the replay package's lock by revision (build 139's layout, or the new tree's with the replay package's own checked-in lock), with a plant that runs a build 139 arm and a new-layout arm in one window; known-test-failures.txt is emptied once bead .2 lands; Check physical argv and child environment per layout; require equal logical inputs, digests and workers. Replay judges CPU1, wall1, wall10, peak1, peak10 and empty-manifest startup only; ordinary workloads keep warm/edit/store. Generate floors from identical build-139 replay arms. Fail for missing, extra or regressed cells or unsuccessful child; plant all four and changed workers/argv in real two-arm commands. Include root in G1/G3; G1 counts sub-1% shares in total only. Store uses additive byte floor. G10 and G11 are integration gates: G10 is this work order's `crates/ryo/asymptote.toml` row, run by bead .26 once lint joins, and G11 is the languages work order's `fillers` registration, benchmarks registers and compares its operation lock at integration | Precondition | the gate judges aims 1 and 2 and could pass a broken tree; on the new tree `tm` has no `check` |
| 6 | The four pre-build failures (three benchmark cases plus a_fresh_language_compiles_and_lacks_no_part) | fixed before the build; one whose behaviour is gone on purpose is ruled on by name and the test changes, never skipped | Accepted | no record-as-known |
| 7 | The harness's `EnginePort` | carried unchanged in `tools/benchmark` | Accepted | it is the harness's one door to the SDK |
| 8 | The live counters and independent nine-key clock record | the names and meanings are kept: every image's `CHECK_SESSION live` line carries build 139's keys with the clock keys `0`, so full.py's presence check holds; the `*_metered` images print the readings as one `CHECK_SESSION clocks` line from their kit's `RunClocksPort::clocks` (ledger L86) | Accepted | the per-phase comparison with build 139 survives on the measuring images |
| 9 | Fourteen costs only the built crates can show | measured at each crate's landing gate as named lines of its report | Accepted | each is bounded by the bar table; a spike per item would rebuild most of the crate |
| 10 | Which store each benchmark hands the SDK | Retained: at_with(path, kit.clone()). Reusable verification and replay: memory_with(kit.clone()). Cold, fresh and mixed: off(). Each arm returns a Linter. | Accepted | Owner D4: "you should do what is best for ryo's perf profile and tm will figure it out after"; store mapping is the PM's application. |
| 11 | How the benchmarks get build 139's session lines and event | every image and the harness build through `Linter::instrumented` with a report adapter: `report::check_session_line()` in the images (written after `lint`), `report::node_counters_event()` in the harness; no benchmark calls `Linter::new` | Accepted | owner (D6): "6. we want maxium instrumentation so we can default make great decisions" (ledger L49) |
| 12 | Where the profile runs get `ryo-profile` | from the tools' profiler package `tools/profiler` (`idiomatic-sh-ryo-profiler`, binaries `ryo-profile` and `ryo-profile-alloc`), a member of `tools/Cargo.toml` built with the tools' manifest; never from the `ryo` package | Accepted | owner (D5): "5. agreed shouldbnt be part of ryo" (ledger L48, L77, L86) |
| 13 | The harness and replay pools | WorkerPool::try_default(kit.clone())? creates one default pool and uses its actual count. The outer scoped task scheduler remains independent. Single-worker replay runs inline on main; explicit counts use Workers(nonzero). | Made | reading of adapter.rs:80-87 and tm_main.rs:50-59 |
| 14 | Which I001 implementation enters the build | Rewrite the general query first; retain its findings and price evaluation. | Accepted | owner D7: "i thought we were aligning on moving the speed upgrades in right off the bat"; upgrades.md section 7 |
| 15 | Who registers the lint-image worker? | Each provider registers in the bundle owned by run and returns the name for the request. | Made | U10 and build 139 lint_image/main.rs:55–58,141–145. |
| 16 | Where do tests obtain doubles? | Each target owns its mocks. All test code stays private. Each implementation has its own direct tests. | Accepted | D8, owner: "crates should be self contained" / "you can just mock the fixutr". |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| Table contract speed S1 | integrator | Use comparable paired G1 measurements. |
| the replay image's byte-equal probe (decision 1) | builder | designed, not run: the bench package does not exist yet |
| I001 evaluation remainder | builder | Named import relations need an owner decision; keyed joins and prepared regex remain general levers. Record the measured remainder if the text falls short. |
| dagster and the TypeScript and Rust references against the restored inputs | integrator | only fastapi, django and pandas were re-run |
| why each of the three failing benchmark tests fails (decision 6) | builder | not traced; the fix is not designed here |

## QA checklist

- [ ] Which caller needs each public operation? [Interface ownership](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](../PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Tastemaker placements](../tm-entries.md#55-package-placements)
- [ ] Can I replay a real fixture with just this package? [Replay contract](../profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](../BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](../BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](qa.md)

[How to record this review](../REVIEW-CHECKLIST.md#accepted-feedback-review).
