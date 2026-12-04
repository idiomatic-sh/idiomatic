# Review checklist: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.133 | The pass/fail review checklist, agreed with the owner | closed |
| ryo-fmx3.1.13.23.4.166 | Section 6.N: every crate measured every way | open |
| ryo-fmx3.1.13.23.4.171.3 | This page in the spec template | open |

## 1. Purpose

Every crate's contract is reviewed against one list of pass/fail checks. This page is that list: what each check
requires, and whether a script or a reader decides it.

## 2. Scope

| In | Out |
|---|---|
| Every check a crate's `api.txt`, `sheet.md`, `spec.md` and work order (`brief.md`, `moves.tsv`, `tests.tsv`) must pass | The scripts' current findings (`checks/review-prechecks.md`); the gate on the built code (`gate-outcome.md`, `gate-nocopy.md`) |

## 3. Definitions

| Term | Meaning |
|---|---|
| PASS / FAIL | The reviewer's answer per check: PASS when the statement holds, FAIL (citing the breaking line) when it does not. |
| Script | A check in `checks/` decides it: PASS when the script prints nothing for the crate. |
| Read | The reviewer decides it and cites the line. |
| Listing | A crate's `api.txt`: its exact public interface. |
| Build 139 | The reference build of today's engine, commit `2a207464c`. |
| NF | The noise floor of a bar cell: build 139 re-measured in the same window, medians of three passes (`gate-outcome.md`). |
| G1 .. G6 | The gate's rows (`gate-nocopy.md`): G1 instructions per crate +0.2% or less; G2 heap and session keys; G3 allocator calls +0.5% or less; G4 no test-only symbols in release; G5 no real measuring tool in a product or gate image; G6 the `ryo` binary links no `ryo_profile` code. |
| P1 .. P40 | The measures of `profiling.md` section 3, one per kind of profile. |
| `Instruments` | The measuring trait every measurable service takes through `new` (`domain/measure`); `InstrumentsOff` is its no-op. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| None: this page reviews every crate. | None. | One reviewer per crate; the integrator | crate |

## 5. Contract

### 5.1 Use cases (what the crate offers)

None.

### 5.2 Ports (what the crate needs or implements)

None.

### 5.3 Factories (how an edge builds it)

None.

### 5.4 Key types

None.

## 6. Requirements

How a review runs:

1. One reviewer per crate checks every line below against the crate's files.
2. The reviewer answers PASS or FAIL per line, citing the line that breaks it.
3. The crate is revised until every line passes.

### 6.A Public contract

Why: "the ONLY contracts that we should see are the use cases".

| ID | Requirement | Verified by |
|---|---|---|
| A1 | `api.txt` has exactly three public sections, USE CASES, PORTS and FACTORIES (not a contract), then NO LONGER PUBLIC | Script: listing sections |
| A2 | Each use case is one trait named like its directory, its methods the ones its callers ask for (several methods per use case allowed, each with its contract cases beside it, `fixtures/contract.rs`); a domain crate's concept is the same: one trait per concept named for its directory; an edge's use cases are its "entry" functions (the SDK's plain functions, `Linter::new`, `Linter::instrumented`, `Linter::lint`, `query::run`, `query::validate`), not traits. Nothing else is public except types reachable from those signatures, and the one builder and reader of a reachable type (a key maker, a record writer and reader) count as reachable. | Read + Tastemaker `use-case-methods` |
| A3 | Each port is declared by the crate that uses it, or by a shared crate when several unrelated crates use it and the sheet names them | Read |
| A4 | Everything an implementer needs to implement a port is public (trait, associated types, every type in its signatures, constructors) | Stub compile: adapters and fixtures build |
| A5 | Everything else is private, with a reason under NO LONGER PUBLIC | Stub compile: private items are `pub(crate)`; probe fails if reached |
| A6 | There is one factory per adapter, and only edges call factories | Tastemaker `factory-calls` |
| A7 | The built crate's public API will equal `api.txt` line for line. Derive-generated impls are omitted from api.txt and ignored by `checks/listing-diff.py` (the text form `-sss` drops them; in rustdoc JSON an impl carrying `#[automatically_derived]` is skipped); a type's derives are written once, `[derives: Clone, Copy, ..]` on its own line, which the stub workspace turns into `#[derive(..)]`; an `impl` line of a derivable std trait on a listing is compared only when tagged `hand-written` | `checks/listing-diff.py` in DONE WHEN |

### 6.B Types in signatures

Why: "optional is moronic"; "no public contracts have plain types".

| ID | Requirement | Verified by |
|---|---|---|
| B1 | No `Option` is public anywhere (each is two methods, a named enum, or a port not called) | Script: `check-plain.py` |
| B2 | No bare primitives: no str/String, integers, floats, bool, char, tuples, `&[u8]` in public signatures or fields; named newtypes instead | Script: `check-plain.py` |
| B3 | One definition per concept: every type defined in exactly one listing; shared vocabulary reused, not copied | Script: `check-types.py` |
| B4 | Every enum lists its variants; every struct its fields | Stub compile |
| B5 | No layout word in a signature (rows, columns, `Vec<u64>`, slots) | Read |

### 6.C Dependency injection

Why: "it makes testing so much easier" (PATTERN.md rule 3, section 7).

| ID | Requirement | Verified by |
|---|---|---|
| C1 | Long-lived dependencies (factories, catalogs, scheduler, cache, corpus) are injected once, through `new` | Read |
| C2 | No method of a use case or port takes or returns the worker's store or a store type (a `Tables`-bound parameter, `Self::Store`, `ryo_store::Store`, `StoreFactory`, `ryo_store::Stores`); only `new` and factory functions take a store factory, and none takes a worker store, so per-worker state is made from the injected factory into the worker's scratch. This holds for every crate: the buffers own the worker's store privately and do its work for their callers (`FileBuffers::{prepare, write, read, answers, pack, population, release}`; operators decision 5.10) | Script: `checks/check-di.py` |
| C3 | Methods take only what they act on (a file, a request, a rule), plus the worker's dictionary and store writers lent within one call and never kept (PATTERN.md section 7) | Read |
| C4 | Injected types are generic parameters, and a service with more than three dependencies, or holding another crate's service, has exactly one environment trait | Read |
| C5 | `dyn` appears only where crossed once per call or per file, and never on a domain trait (except the fill sink) | Tastemaker `static-domain-interfaces` |
| C6 | Only edges name concrete implementations | Tastemaker `factory-calls` |
| C7 | A test fixture can implement each use case and port in a few lines; at least one test drives the crate through fakes | Read: tests.tsv names it |

### 6.D Pattern and layout

Why: "one pattern everywhere"; "file names are design primitives".

| ID | Requirement | Verified by |
|---|---|---|
| D1 | The crate's spec matches its namespace (PATTERN.md section 4): `domain` for domain/, `nu-hex` 0.4.0 for application, outbound and inbound, Ryo `language` for languages, `sdk` for edges/sdk and `cli` for edges/cli (an edge places no `nu-hex`) | Read + tm-entries.md |
| D2 | Every destination path in `moves.tsv` and every file in the sheet's section 5t Files list is a concept directory plus a primitive file name (`interface.rs`, `service.rs`, `types.rs`, `value.rs`, `constants.rs`, `errors.rs`, `item.rs`, `fixtures.rs` and `fixtures/`, `*_test.rs`; outside `domain/` the nu-hex and edge spec roles), the crate root, a manifest, or a `<dir>.rs` module file beside its directory that the sheet shows holding only `mod` lines | Script: `checks/check-files.py` |
| D3 | Each concept's behaviour is one trait in `interface.rs`, implemented in `service.rs`, no I/O in domain | Read |
| D4 | No file over the length rule; no catch-all names (common, utils, shared, helpers) | Tastemaker |
| D5 | Imports only what the directions allow; the sheet's IMPORTS line equals the work order's MAY IMPORT | Script: `check-graph.py` |

### 6.E Tastemaker

| ID | Requirement | Verified by |
|---|---|---|
| E1 | No open violation row for the crate in `tm-entries.md` section 5.15 | Read |
| E2 | `crate-<name>` and its spec entry exist in `tm-entries.md`, pointing at the new path | Read |
| E3 | Any rule that hard-codes an old path has its new version listed | Read |
| E4 | Every new rule the crate relies on (`no-cell-copies`, `static-domain-interfaces`, `env-beside-struct`, `test-only-features`) is drafted with its intent and globs | Read |

### 6.F Performance

Why: keep the performance wins.

| ID | Requirement | Verified by |
|---|---|---|
| F1 | Every live gain the crate carries (`perf-gains.tsv`) names an item on its listing that keeps it | Read |
| F2 | Hot data stays in the store: readers borrow, cursors are Copy, no owned cell lists outside `store`/`table`, no per-cell crossing or `dyn` | Read + Tastemaker `no-cell-copies` |
| F3 | Allocation and crossing tests are listed wherever the crate touches hot data | Read: tests.tsv |
| F4 | The work order's PERF TO HOLD names the gate cells; states the bar-cell rule (no cell worse than build 139 beyond that cell's measured noise floor, with build 139 re-measured in the same window, medians of three passes, NF from build 139's noise-floor run, never "+0.5%"); states the per-crate instruction bar (G1 +0.2%); and lists every improvement `gate-outcome.md` assigns to the crate, each with its expected figure and the cell that must show it, or says "none of its own" | Read, against `gate-outcome.md` |

### 6.G Benchmarks

Why: keep the benchmarks we wrote.

| ID | Requirement | Verified by |
|---|---|---|
| G1 | Every benchmark that reaches this crate still builds against the listing and measures the same thing | Read: benchmarks sheet section 5 (e) (every Ryo item a benchmark reaches, and the listing that offers it) and section 8 |
| G2 | Stderr keys and tracing events the gate reads are still produced | Read |

### 6.H Modularity

Why: change one part fast.

| ID | Requirement | Verified by |
|---|---|---|
| H1 | "Owns" is one thing, without "and" | Read |
| H2 | Each perf lever the crate carries could be changed inside this crate alone | Read |

### 6.I Work order

Why: "when we build we just follow instructions".

| ID | Requirement | Verified by |
|---|---|---|
| I1 | The work order holds no open choice: nothing left blocked on the owner, nothing left for the builder to settle, no open alternative (the exact phrases are the ones `checks/check-workorders.py` rejects) and every DONE WHEN line starts with a command | Script: `checks/check-workorders.py` |
| I2 | `moves.tsv` covers every file of the crate's concept, each source path and range real at its revision | Script: `coverage.py` |
| I3 | `tests.tsv` carries every test of the old code or says why not; contract tests for each port's adapters | Read |
| I4 | Every DONE WHEN command runs as written: its arguments are paths, flags and values, not prose, and its expected result is stated after it | Read (I1's script judges only the first word) |
| I5 | The contracts still compile together | Script: `stub-workspace.py` + type-check, 0 errors 0 warnings |

### 6.J Proof and quotes

| ID | Requirement | Verified by |
|---|---|---|
| J1 | Every quoted signature matches the code at its revision | Script: `check-quotes.py` |
| J2 | The ledger has no trait without a fate | Script: `check-ledger.py` |
| J3 | The one-page summary matches the listing, in plain words | Read |

### 6.K Data flow

Why: "we need to prove the data flow before we commit.".

| ID | Requirement | Verified by |
|---|---|---|
| K1 | The crate's nodes and edges in `dataflow.dot` match its listing: each use case, port, environment and factory is a node; each held collaborator a `calls` edge, each impl an `implements` edge, each composition an edge's `builds` edge | Read: `dataflow.dot` against `api.txt`  |
| K2 | `checks/dataflow.py` passes: no cycle, every interface implemented, every use case reached from an edge, every consumed type made upstream, no hot data leaving the store outside pack/lend, decode-at-the-end and the cache write; every path step on the listings | Script: `checks/dataflow.py` |
| K3 | The composition probe type-checks: `idiomatic-sh-ryo-probe`, written by `checks/stub-workspace.py` from `checks/dataflow_paths.py`, cold with `-D warnings`, 0 errors 0 warnings; a failure is fixed in the sheets, never in the probe | Script: `stub-workspace.py` + `cargo check -p idiomatic-sh-ryo-probe` (the command in `checks/stub-workspace.py`) |
| K4 | The crate's `fit.rs`, where it has one, compiles with its stub: probes that use the listing as the moved code must, naming only the crate, its `IMPORTS:` crates, `std` and the stub's external crates, each with a `///` line naming the finding it proves and the build 139 line it mirrors; a reviewer reads it as evidence, and a finding a compiler can prove is proven there | Script: `stub-workspace.py` + `cargo check -p <package> --all-targets --all-features` (the stub writes `fit.rs` as `tests/fit.rs`) |

### 6.L No leaks

Why: no language concept and no benchmark rule leaks into a Ryo crate.

| ID | Requirement | Verified by |
|---|---|---|
| L1 | No language concept in any crate outside `languages/`: no language name (Python, TypeScript, Rust, Go, ...), no language-specific node kind, field, relation or word in a listing, sheet, moved file or test | Script: `checks/leaks.py` + Tastemaker `no-language-names` |
| L2 | No linter or benchmark rule concept in any Ryo crate: no rule id or code (Ruff, Oxlint, Clippy, e.g. `E722`, `F401`), no relation, column, operator, function or special case that exists for one rule or one linter | Script: `checks/leaks.py` |
| L3 | Every relation, kind and word the engine names is declared by a language through the language contract, never hard-coded in `domain`, `application`, `outbound`, `inbound` or the edges | Script: `checks/leaks.py` + Read |
| L4 | Benchmark rule packs, cases and references live only under `tools/` and `languages/*/benchmarks/`; no Ryo crate reads them | Script: `checks/leaks.py` + `check-graph.py` |

### 6.M Semantic analysis is not boxed out

Why: "the point is to not box us out of it".

| ID | Requirement | Verified by |
|---|---|---|
| M1 | A new family of semantic relations (types, resolved references, call targets) can be added through the catalog or a language's declarations without changing this crate's contract shape | Read |
| M2 | Nothing in this crate assumes a relation is filled by the parser; a relation could be backed by another library (a type checker) | Read |
| M3 | Repository-wide answers can reach the rules that need them; nothing assumes facts are per file only | Read |
| M4 | A phase before the per-file one (whole-program knowledge first, then per-file rules using it) could be added without breaking this crate's contract | Read |
| M5 | Nothing semantic is folded or dropped | Read |

How a pass before the per-file phase and a type-checker-backed relation are added is PATTERN.md section 6.10. The
drafted contracts were assessed against M1 to M5: 22 crates, 110 checks, 107 PASS; the 3 FAIL were promise wordings
narrower than their signatures (outbound/language promise 2, outbound/corpus promise 1, inbound/lint promise 4), each
reworded with no signature changed.

### 6.N Profiling

Why: "every single crate needs to have profiling for every type of profiling set on it"; "a line item for each".

Each line says how its measure is obtained (profiling.md; PATTERN.md section 9). `Instruments` is the trait every
measurable service takes; `InstrumentsOff` turns every tool off; a real tool is a `ryo_profile` adapter. The ways a
measure is obtained: **point** (the injected `Instruments` at the crate's own typed points, read from the METER rows of
the metered run or of the crate's bench run with a real adapter), **out of process** (`benchmark-collector profile
<target> --by-crate`, no code), **bench** (the crate's `benches/performance.rs` through its public `new` and
`fixtures`), **run** (a run-level figure or key build 139 already prints). "The crate's profile" is `benchmark-collector
profile crate:<lib> --by-crate --observers all` over its bench binary; "the run profile" is the same over the gate
workloads (`image:vec fastapi`, `image:vec dagster`, `image:vec_ts hono`, `image:vec_rust ripgrep`, and the zero-file
request of each). A line marked "where applicable" passes with `n` when profiling.md section 3 gives `n` for the crate
and its note's reason holds.

| ID | Requirement | Verified by |
|---|---|---|
| N1 | Wall time (P1), bench + run: the crate's profile reports `P1-wall`; lint-path crates: `wall1`, `wall10` at build 139 or better beyond NF | Script: `profiling.py outputs` + `gate-compare.py` |
| N2 | CPU time (P2), bench + run: the crate's profile reports `P2-cpu`; lint-path crates: `cpu1`, `cpu10` beyond NF | Script: `profiling.py outputs` + `gate-compare.py` |
| N3 | Phase clocks (P3), run: where the crate produces one of `prep read_parse first second project assembly admission`, it is printed under its build-139 name and meaning (benchmarks decision 8, M18; read through the run counters adapter, profiling.md O9 and 1.7: a reading only in the measuring images, `*_metered` with `RYO_INSTRUMENTS=run_counters`; 0 with `InstrumentsOff`) | Read: brief OWNS line against `CHECK_SESSION` of a measuring image |
| N4 | Start-up (P4), run: where the crate owns start-up (sdk, cli, the images), `startup_wall`, `startup_cpu`, `startup_rss` hold beyond NF and `HARNESS_STARTUP` keeps its three keys | Script: `gate-compare.py` |
| N5 | Warm and one edit (P5), run: where the crate owns them (cache, lint, sdk, images), `warm_cpu warm_wall edit_cpu edit_wall` hold beyond NF (the one-edit bar unchanged) | Script: `gate-compare.py` |
| N6 | CPU samples (P6), out of process: the crate's lib appears in `P6-samples` of the run profile (lint-path crates) or the crate's profile (others), non-zero | Script: `profiling.py outputs` |
| N7 | Off-CPU (P7), point: every point of the crate has `off_cpu_ns` in its clock row (where applicable) | Script: `profiling.py outputs` |
| N8 | Call time (P8), point: every point of the crate has a clock row with `calls cpu_ns self_cpu_ns wall_ns` | Script: `profiling.py outputs` |
| N9 | Latency distribution (P9), point: the same clock rows carry `p50_ns p90_ns p99_ns max_ns` | Script: `profiling.py outputs` |
| N10 | Thread utilisation (P11), run + out of process: where the crate runs workers (scheduler), per-thread CPU at exit and `P11-utilisation` | Script: `profiling.py outputs` |
| N11 | Start-up by crate (P12), out of process: the crate's lib appears in `P12-startup-ir` of the zero-file run profile (where applicable) | Script: `profiling.py outputs` |
| N12 | Instructions (P13), out of process: the crate's lib appears in `P13-instructions`; on the gate workloads its exclusive Ir is within +0.2% of build 139's mapped functions (G1), and its brief carries the `PRICE_BY_CRATE=1` command | Script: `price-root-split.py` + `profiling.py static` |
| N13 | Inclusive instructions and calls (P14), out of process + point: the crate's lib appears in `P14-inclusive`; each point's counts row carries `calls` | Script: `profiling.py outputs` |
| N14 | Simulated cache misses (P15), out of process: the crate's lib appears in `P15-cache-misses` (I1, D1, LL) | Script: `profiling.py outputs` |
| N15 | Simulated branch mispredictions (P16), out of process: the crate's lib appears in `P16-branch-misses` | Script: `profiling.py outputs` |
| N16 | Hardware counters (P17), point + run: on a host where `perf stat -e cycles` is supported, the hardware rows and the crate's profile report cycles and IPC; elsewhere `unsupported`, never a number | Script: `profiling.py outputs` |
| N17 | Peak RSS (P18), bench + run: the crate's profile reports `P18-peak-rss`; lint-path crates: `rss1`, `rss10` (info) | Script: `profiling.py outputs` |
| N18 | Peak heap (P19), bench + run: the crate's profile reports `P19-peak-heap`; lint-path crates: `heap1`, `heap10` beyond NF (G2) | Script: `profiling.py outputs` + `gate-compare.py` |
| N19 | Heap at peak by crate (P20), out of process: the crate's lib appears in `P20-heap-at-peak` | Script: `profiling.py outputs` |
| N20 | Allocator calls (P21), out of process + point: the crate's lib appears in `P21-alloc-calls`; each point's allocations row carries `allocs`; on the gate workloads the total holds within +0.5% (G3) | Script: `profiling.py outputs` + `price-malloc-calls.py` |
| N21 | Allocated bytes (P22), out of process + point: the crate's lib appears in `P22-alloc-bytes`; each point's allocations row carries `alloc_bytes` | Script: `profiling.py outputs` |
| N22 | Allocations independent of N (P23), test: where the crate is on the per-file path, tests.tsv names an allocation test that holds the per-file count constant at N and 4N | Read: tests.tsv |
| N23 | Cell crossings (P24), test: where the crate touches cells, tests.tsv names a crossing test proving `owned_cell` 0 and reads in place | Read: tests.tsv |
| N24 | Retained bytes (P25), run: where the crate keeps answers past the run (execute), the retained-bytes figure (row 18) is a DONE WHEN line with its bar | Read: brief |
| N25 | Page faults (P26), bench: the crate's profile reports minor and major faults | Script: `profiling.py outputs` |
| N26 | Context switches (P27), bench: the crate's profile reports voluntary and involuntary switches | Script: `profiling.py outputs` |
| N27 | CPU migrations (P28), bench: the crate's profile reports migrations | Script: `profiling.py outputs` |
| N28 | System calls by crate (P29), out of process: the crate's lib appears in `P29-syscalls` by kind; a domain or application crate's count is 0 | Script: `profiling.py outputs` |
| N29 | File bytes by crate (P30), out of process: the crate's lib appears in `P30-io-bytes`; 0 for a crate that does no I/O | Script: `profiling.py outputs` |
| N30 | Kept-store size (P31), run: where the crate keeps records (cache), the `store` cell holds beyond NF and Asymptote `store-bytes`, `store-files` are seeded | Script: `gate-compare.py` |
| N31 | Session counters (P32), run: every `CHECK_SESSION live`, `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS` key the crate feeds is still printed with build 139's name and meaning (G2) | Read + process-contract smoke test |
| N32 | Node counters (P33), run: where the crate counts node runs (execute, lint, sdk), `ryo::node_counters` `run` with `runs`, `nodes` is emitted | Read |
| N33 | Rows in and out (P34), point: where the crate makes rows (an operator run, a stage, a fill), its point's counts row carries `rows_in`, `rows_out`; with `calls` and the clock's `cpu_ns` these are the old ledger's columns | Script: `profiling.py outputs` |
| N34 | Outcomes (P35), point: where an answer matters (found or missing, refused or run), each answer is its own point or an outcome counted at its point (`Instruments::outcome(point, OutcomeName)`, each `OutcomeName` a constant of the crate's `types.rs`, never a literal at a call site), so its counts appear | Read: brief POINTS + Script: `profiling.py outputs` |
| N35 | Growth (P36), bench: each bench runs at N and 4N and prints `ns-per-element`, `ns-per-element-4n`, `growth-percent`, held by `performance/<crate>` lock entries | Script: `profiling.py static` + Asymptote |
| N36 | Micro-bench (P37), bench: the crate registers `[[bench]]` targets covering every public use case and service method, through its public `new` (with `InstrumentsOff::new()`) and its `fixtures` only | Script: `profiling.py static` |
| N37 | Per-rule compile and case times (P38), run: where the crate compiles rules (ryoql, plan, programs), `bench-verify` `compile-ms`, `max-case-ms`, `total-ms` still run | Read: benchmarks sheet |
| N38 | Binary size by crate (P39), out of process: the crate's lib appears in `P39-binary-bytes` of the build profile of every image that links it | Script: `profiling.py outputs` |
| N39 | Compile time by crate (P40), out of process: the crate appears in `P40-compile-s` of the build profile | Script: `profiling.py outputs` |
| N40 | Tool: clock. The crate's points drive `InstrumentsClockAdapter`; the metered run has a clock row per point; with `InstrumentsOff`, none | Script: `profiling.py outputs` |
| N41 | Tool: allocations. The crate's points drive `InstrumentsAllocationsAdapter`; an allocations row per point in the metered run | Script: `profiling.py outputs` |
| N42 | Tool: counts. The crate's points drive `InstrumentsCountsAdapter`; a counts row per point; tests.tsv has `<crate>_enters_every_point` (the crate's services over `RecordingInstruments`, `RecordingInstruments::new()`: every POINTS entry seen, every start stopped) | Script: `profiling.py static` + `outputs` |
| N43 | Tool: trace. The crate's points drive `InstrumentsTraceAdapter`; a trace span per point in the metered run's trace file | Script: `profiling.py outputs` |
| N44 | Tool: instructions. The crate's points drive `InstrumentsInstructionsAdapter`; under Callgrind with collection off, a trace collected at the crate's points holds only them | Script: `profiling.py outputs` |
| N45 | Tool: samples. The crate's points drive `InstrumentsSamplesAdapter`; a perf run of the metered image has the crate's point markers | Script: `profiling.py outputs` |
| N46 | Tool: heap. The crate's points drive `InstrumentsHeapSnapshotAdapter`; a heap row (live bytes, blocks) per point | Script: `profiling.py outputs` |
| N47 | Tool: hardware. The crate's points drive `InstrumentsHardwareAdapter`; a hardware row per point where the host supports it, `unsupported` elsewhere | Script: `profiling.py outputs` |
| N48 | Tool: run counters. Build 139's printed run counters (`ScanClocks`, `spread`'s `child_cpu`, the `CHECK_SESSION live` phase keys, `worker_cpu`) are read through `InstrumentsRunCountersAdapter` only; the product and gate images compose `InstrumentsOff`, so the clock keys print 0 there; the measuring images (`*_metered` with `RYO_INSTRUMENTS=run_counters`, passing `InstrumentsRunCountersAdapter`) print build 139's keys, and the per-phase comparison against build 139 runs on them (profiling.md O9, 1.7) | Read + Script: `gate-compare.py` (the phase keys, from the measuring images only) |
| N49 | Instruments in every service: every public constructor of a service, adapter or use-case implementation whose interface is CROSSED per file, step, worker or request (`Stores::new`, the adapters' factories, every `<Name>UseCaseImpl::new`) takes `I: ryo_measure::Instruments` (form A) or `E::Instruments` (form B), generic, never `dyn`, never built inside the crate; a `..Service::new` without it is named under the brief's NOT MEASURED AT A POINT with its per-element reason | Tastemaker `service-takes-instruments` + Script: `profiling.py static` |
| N50 | Typed points: the listing has the crate's `<Crate>Point` enum (types.rs) and its `From<<Crate>Point> for PointName`; the brief's POINTS line names each with its stable name; no `PointName(` outside types.rs. An edge's `<Crate>Point` is private (`pub(crate)`), named on its brief's POINTS line, not on its listing | Script: `profiling.py static` |
| N51 | No point inside a per-cell, per-row, per-element or per-token loop; the brief's NOT MEASURED AT A POINT line names each such place, one per line, measured out of process instead | Read + Script: `profiling.py static` |
| N52 | Every part worth swapping on its own is injected through `new`, generic (the brief's SWAPPABLE PARTS line, from the crate's `spec.md` section 9); a private part is per cell, per row, per element or per token and says so on one line | Read: `spec.md` section 9 against the listing |
| N53 | Only edges pick tools: no engine crate names `ryo_profile`, `profile_tools` or a real tool, and no product or gate composition holds a real tool (run counters included); only the `ryo-profile` binary, the `*_metered` images and an SDK user's `Linter::instrumented` compose `ryo_profile`'s adapters; no engine crate calls a clock, an allocator counter, a tracing span or a profiler itself | Tastemaker `instruments-composed-at-edge`, `no-local-timing` + Script: `profiling.py static` |
| N54 | Zero cost off: the product and every gate image compose `ryo_measure::InstrumentsOff` (every tool off, run counters included); G1 (+0.2% instructions per crate against build 139), G4 (test-only symbols) and G5 (0 real-tool symbols: `ryo_profile`, `idiomatic_sh_ryo_profile`, `profile_tools`, `InstrumentsRunCountersAdapter`, `RecordingInstruments` in `tm`, `vec`, `vec_ts`, `vec_rust` and the default `ryo`); G6 (the `ryo` binary links no `ryo_profile` code); no METER line on a gate image's stderr | Script: G5 (`nm`) + `price-root-split.py` |
| N55 | Each per-step point (a kernel run, about 1 µs) has the brief's landing-gate line "+0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff" | Script: `profiling.py static` |
| N56 | The work order states it: brief.md has its `PROFILE` item with TAKES INSTRUMENTS, POINTS, NOT MEASURED AT A POINT, SWAPPABLE PARTS, OWNS, BENCH and its DONE WHEN commands, each with its expected result | Script: `profiling.py static` + `check-workorders.py` |
| N57 | IMPORTS: every crate that takes `Instruments` names `measure` in its sheet's IMPORTS line and its brief's MAY IMPORT; a language reaches it through `ryo_language`'s re-export (`ryo_language::Instruments`), so its IMPORTS line is `language` | Script: `check-graph.py` + `profiling.py static` |
| N58 | No profiling code of other designs: no `Profile` ledger, `LedgerLines`, `LintRound`, `#[metered]`/`#[unmetered]`, `Meter` port, `Timed<..>` wrapper or Env `Profile` slot on any listing | Script: `profiling.py static` |
| N59 | The crate appears in every per-crate measure's output: `profiling.py outputs` over the run profile and the crate's profile prints no `MISSING <measure> <lib>` line | Script: `profiling.py outputs` |

## 7. Behaviour

```gherkin
Feature: the review checklist

  Scenario: a scripted check passes
    Given a crate whose api.txt has no Option in any public line
    When python3 checks/check-plain.py runs
    Then it prints nothing for the crate
    And the reviewer marks B1 PASS

  Scenario: a scripted check fails
    Given a crate's use case method takes "&mut S" where S: Tables
    When python3 checks/check-di.py runs
    Then it prints the line
    And the reviewer marks C2 FAIL, citing it

  Scenario: a read check
    Given a crate's "Owns" line reads "the tables and the tree"
    When the reviewer reads it
    Then H1 is FAIL, since "Owns" must be one thing without "and"
```

## 8. Performance

Section 6.F and 6.N hold each crate to the performance rules; the gate itself is in `gate-outcome.md` and
`gate-nocopy.md`.

## 9. Dependency injection and measurement

Sections 6.C (injection) and 6.N (measurement) hold each crate to PATTERN.md sections 7 and 9.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | One method per use case? (A2) | Several methods per use case are allowed, each with its contract cases | Accepted | DECISIONS.md |
| 2 | Does the store getter stay outside injection? (C2) | No: the buffers do the store's work | Accepted | "that should be DI'd in" |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| None. | | |
