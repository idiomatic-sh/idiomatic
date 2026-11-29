# Review checklist: what every crate's contract must be (draft for the owner, 29 Nov)

One reviewer per crate checks every line below against that crate's `api.txt`, `sheet.md`, `summary.md` and work order
(`brief.md`, `moves.tsv`, `tests.tsv`), then revises the crate until every line passes. Each check is a statement about
the crate: the reviewer answers PASS when it holds and FAIL when it does not, citing the line that breaks it. "Script"
means a check in `checks/` decides it (PASS when the script prints nothing for the crate); "Read" means the reviewer
decides it and cites the line. The scripts' current findings for the re-review are in `checks/review-prechecks.md`.

## A. Public contract (owner: "the ONLY contracts that we should see are the use cases")
| # | Check | How |
|---|---|---|
| A1 | `api.txt` has exactly three public sections, USE CASES, PORTS and FACTORIES (not a contract), then NO LONGER PUBLIC | Script: listing sections |
| A2 | Each use case is one trait named like its directory, its methods the ones its drafted callers ask for (several methods per use case allowed, each with its contract cases beside it, `fixtures/contract.rs`); a domain crate's concept is the same: one trait per concept named for its directory; an edge's use cases are its "entry" functions (the SDK's plain functions, `Linter::new`, `Linter::instrumented`, `Linter::lint`, `query::run`, `query::validate`), not traits. [changed: RECHECK-SHARED 29 Nov: `Linter::instrumented` added (profiling.md settlement 6: the `*_metered` images' entry)] Nothing else is public except types reachable from those signatures, and the one builder and reader of a reachable type (a key maker, a record writer and reader) count as reachable. [changed: PICKS 29 Nov (owner: "sure whatever those look fine"; PENDING.md picks 3 and 10; plan 7.8, ryoql 6.7, corpus 15.7, cache 14.9, sdk 20.9): was "Each use case is one trait with one method named like it, and nothing else is public except types reachable from those signatures"] | Read + Tastemaker `use-case-methods` |
| A3 | Each port is declared by the crate that uses it, or by a shared crate when several unrelated crates use it and the sheet names them | Read |
| A4 | Everything an implementer needs to implement a port is public (trait, associated types, every type in its signatures, constructors) | Stub compile: adapters and fixtures build |
| A5 | Everything else is private, with a reason under NO LONGER PUBLIC | Stub compile: private items are `pub(crate)`; probe fails if reached |
| A6 | There is one factory per adapter, and only edges call factories | Tastemaker `factory-calls` |
| A7 | The built crate's public API will equal `api.txt` line for line. Derive-generated impls are omitted from api.txt and ignored by `checks/listing-diff.py` (the text form `-sss` drops them; in rustdoc JSON an impl carrying `#[automatically_derived]` is skipped); a type's derives are written once, `[derives: Clone, Copy, ..]` on its own line, which the stub workspace turns into `#[derive(..)]`; an `impl` line of a derivable std trait on a listing is compared only when tagged `hand-written` [changed: RECHECK-SHARED 29 Nov: the derive rule, one for every listing (recheck/inbound-lint.md, outbound-scheduler.md, outbound-corpus.md, inbound-validate.md)] | `checks/listing-diff.py` in DONE WHEN |

## B. Types in signatures (owner: "optional is moronic"; "no public contracts have plain types")
| # | Check | How |
|---|---|---|
| B1 | No `Option` is public anywhere (each is two methods, a named enum, or a port not called) | Script: `check-plain.py` |
| B2 | No bare primitives: no str/String, integers, floats, bool, char, tuples, `&[u8]` in public signatures or fields; named newtypes instead | Script: `check-plain.py` |
| B3 | One definition per concept: every type defined in exactly one listing; shared vocabulary reused, not copied | Script: `check-types.py` |
| B4 | Every enum lists its variants; every struct its fields | Stub compile |
| B5 | No layout word in a signature (rows, columns, `Vec<u64>`, slots) | Read |

## C. Dependency injection (owner: "it makes testing so much easier"; PATTERN.md rule 3, section 7)
| # | Check | How |
|---|---|---|
| C1 | Long-lived dependencies (factories, catalogs, scheduler, cache, corpus) are injected once, through `new` | Read |
| C2 | No method of a use case or port takes or returns the worker's store or a store type (a `Tables`-bound parameter, `Self::Store`, `ryo_store::Store`, `StoreFactory`, `ryo_store::Stores`); only `new` and factory functions take a store factory, and none takes a worker store, so per-worker state is made from the injected factory into the worker's scratch. No exemption: the buffers own the worker's store privately and do its work for their callers (`FileBuffers::{prepare, write, read, answers, pack, population, release}`; operators 5.10; owner, 29 Nov: "that should be DI'd in") [changed: PICKS 29 Nov] | Script: `checks/check-di.py` |
| C3 | Methods take only what they act on (a file, a request, a rule), plus the worker's dictionary and store writers lent within one call and never kept (PATTERN.md section 7) [changed: PICKS 29 Nov: pick 1] | Read |
| C4 | Injected types are generic parameters, and a service with more than three dependencies, or holding another crate's service, has exactly one environment trait | Read |
| C5 | `dyn` appears only where crossed once per call or per file, and never on a domain trait (except the fill sink) | Tastemaker `static-domain-interfaces` |
| C6 | Only edges name concrete implementations | Tastemaker `factory-calls` |
| C7 | A test fixture can implement each use case and port in a few lines; at least one test drives the crate through fakes | Read: tests.tsv names it |

## D. Pattern and layout (owner: "one pattern everywhere"; "file names are design primitives")
| # | Check | How |
|---|---|---|
| D1 | The crate's spec matches its namespace (PATTERN.md section 4): `domain` for domain/, `nu-hex` 0.4.0 for application, outbound and inbound, Ryo `language` for languages, `sdk` for edges/sdk and `cli` for edges/cli (an edge places no `nu-hex`) [changed: RECHECK-SHARED 29 Nov: was "`nu-hex` 0.4.0 for application, outbound, inbound and edges .. plus `sdk`/`cli` on the edges"; PATTERN.md section 4 gives each edge its own spec alone and no owner word says otherwise (owner, 28 Nov: "i want us to have a pattern everywhere", the pattern PATTERN.md writes; tm-entries.md edges/sdk and edges/cli place no `nu-hex`), so PATTERN wins] | Read + tm-entries.md |
| D2 | Every destination path in `moves.tsv` and every file in the sheet's section 5t Files list is a concept directory plus a primitive file name (`interface.rs`, `service.rs`, `types.rs`, `value.rs`, `constants.rs`, `errors.rs`, `item.rs`, `fixtures.rs` and `fixtures/`, `*_test.rs`; outside `domain/` the nu-hex and edge spec roles), the crate root, a manifest, or a `<dir>.rs` module file beside its directory that the sheet shows holding only `mod` lines | Script: `checks/check-files.py` |
| D3 | Each concept's behaviour is one trait in `interface.rs`, implemented in `service.rs`, no I/O in domain | Read |
| D4 | No file over the length rule; no catch-all names (common, utils, shared, helpers) | Tastemaker |
| D5 | Imports only what the directions allow; the sheet's IMPORTS line equals the work order's MAY IMPORT | Script: `check-graph.py` |

## E. Tastemaker
| # | Check | How |
|---|---|---|
| E1 | No open row in `tm-violations.md` for the crate | Read |
| E2 | `crate-<name>` and its spec entry exist in `tm-entries.md`, pointing at the new path | Read |
| E3 | Any rule that hard-codes an old path has its new version listed | Read |
| E4 | Every new rule the crate relies on (`no-cell-copies`, `static-domain-interfaces`, `env-beside-struct`, `test-only-features`) is drafted with its intent and globs | Read |

## F. Performance (owner's aim 1: keep the perf wins)
| # | Check | How |
|---|---|---|
| F1 | Every live gain the crate carries (`perf-gains.tsv`) names an item on its listing that keeps it | Read |
| F2 | Hot data stays in the store: readers borrow, cursors are Copy, no owned cell lists outside `store`/`table`, no per-cell crossing or `dyn` | Read + Tastemaker `no-cell-copies` |
| F3 | Allocation and crossing tests are listed wherever the crate touches hot data | Read: tests.tsv |
| F4 | The work order's PERF TO HOLD names the gate cells; states the bar-cell rule (no cell worse than build 139 beyond that cell's measured noise floor, with build 139 re-measured in the same window, medians of three passes, NF from nf139, never "+0.5%"); states the per-crate instruction bar (G1 +0.2%); and lists every improvement `gate-outcome.md` assigns to the crate, each with its expected figure and the cell that must show it, or says "none of its own" | Read, against `gate-outcome.md` |

## G. Benchmarks (owner's aim 2: keep the benchmarks we wrote)
| # | Check | How |
|---|---|---|
| G1 | Every benchmark that reaches this crate still builds against the listing and measures the same thing | Read: benchmarks sheet section 5 (e) (every Ryo item a benchmark reaches, and the listing that offers it) and section 8 [changed: RECHECK-SHARED 29 Nov: was "benchmarks sheet 5e"; the table is part (e) of section 5, the inventory section 8 (recheck/domain-programs.md)] |
| G2 | Stderr keys and tracing events the gate reads are still produced | Read |

## H. Modularity (owner's aim 3: change one part fast)
| # | Check | How |
|---|---|---|
| H1 | "Owns" is one thing, without "and" | Read |
| H2 | Each perf lever the crate carries could be changed inside this crate alone | Read |

## I. Work order (owner: "when we build we just follow instructions")
| # | Check | How |
|---|---|---|
| I1 | The work order holds no open choice (no BLOCKED ON OWNER, "builder decides", "TBD", "to be decided", "choose", or an open "either ... or") and every DONE WHEN line starts with a command | Script: `checks/check-workorders.py` |
| I2 | `moves.tsv` covers every file of the crate's concept, each source path and range real at its revision | Script: `coverage.py` |
| I3 | `tests.tsv` carries every test of the old code or says why not; contract tests for each port's adapters | Read |
| I4 | Every DONE WHEN command runs as written: its arguments are paths, flags and values, not prose, and its expected result is stated after it | Read (I1's script judges only the first word) |
| I5 | The contracts still compile together | Script: `stub-workspace.py` + type-check, 0 errors 0 warnings |

## J. Proof and quotes
| # | Check | How |
|---|---|---|
| J1 | Every quoted signature matches the code at its revision | Script: `check-quotes.py` |
| J2 | The ledger has no trait without a fate | Script: `check-ledger.py` |
| J3 | The one-page summary matches the listing, in plain words | Read |

## K. Data flow (owner, 29 Nov: "we're going to need to create a DAG of every single interface. we need to prove the data flow before we commit.")
| # | Check | How |
|---|---|---|
| K1 | The crate's nodes and edges in `dataflow.dot` match its listing: each use case, port, environment and factory is a node; each held collaborator a `calls` edge, each impl an `implements` edge, each composition an edge's `builds` edge | Read: `dataflow.dot` against `api.txt` (bead ryo-fmx3.1.13.23.4.132) |
| K2 | `checks/dataflow.py` passes: no cycle, every interface implemented, every use case reached from an edge, every consumed type made upstream, no hot data leaving the store outside pack/lend, decode-at-the-end and the cache write; every path step on the listings | Script: `checks/dataflow.py` |
| K3 | The composition probe type-checks: `idiomatic-sh-ryo-probe`, written by `checks/stub-workspace.py` from `checks/dataflow_paths.py`, cold with `-D warnings`, 0 errors 0 warnings; a failure is fixed in the sheets, never in the probe | Script: `stub-workspace.py` + `cargo check -p idiomatic-sh-ryo-probe` (stub-compile.md section 1) |

## L. No leaks (owner, 29 Nov: "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates")
| # | Check | How |
|---|---|---|
| L1 | No language concept in any crate outside `languages/`: no language name (Python, TypeScript, Rust, Go, ...), no language-specific node kind, field, relation or word in a listing, sheet, moved file or test | Script: `checks/leaks.py` + Tastemaker `no-language-names` |
| L2 | No linter or benchmark rule concept in any Ryo crate: no rule id or code (Ruff, Oxlint, Clippy, e.g. `E722`, `F401`), no relation, column, operator, function or special case that exists for one rule or one linter | Script: `checks/leaks.py` |
| L3 | Every relation, kind and word the engine names is declared by a language through the language contract, never hard-coded in `domain`, `application`, `outbound`, `inbound` or the edges | Script: `checks/leaks.py` + Read |
| L4 | Benchmark rule packs, cases and references live only under `tools/` and `languages/*/benchmarks/`; no Ryo crate reads them | Script: `checks/leaks.py` + `check-graph.py` |

## M. Semantic analysis is not boxed out (owner, 2026-10-01: "we will eventually also do semantic analysis we msut support it all"; 2026-11-27: "the point is to not box us out f it")
| # | Check | How |
|---|---|---|
| M1 | A new family of semantic relations (types, resolved references, call targets) can be added through the catalog or a language's declarations without changing this crate's contract shape | Read |
| M2 | Nothing in this crate assumes a relation is filled by the parser; a relation could be backed by another library (a type checker) | Read |
| M3 | Repository-wide answers can reach the rules that need them; nothing assumes facts are per file only | Read |
| M4 | A phase before the per-file one (whole-program knowledge first, then per-file rules using it) could be added without breaking this crate's contract | Read |
| M5 | Nothing semantic is folded or dropped | Read |

## N. Profiling (owner, 29 Nov: "every single crate needs to have profiling for every type of profiling set on it"; "it must be a first class thing"; "that must be added to your pass/fail rubric. a line item for each"; "B"; "we should have a data structure which holds all of our tools and we inject that"; "Yes and then this needs to be enforced for Tastemaker")

SIMPLER and ADAPTERS 29 Nov (owner, 29 Nov: "yes you've amde it too comoplex simplify it"; then: "the "feature flags" should be different adapters passed in"): the kit of nine slots is gone. `ryo_measure` holds one trait, `Instruments` (`enter`, `leave`, `outcome`), its newtypes and one Off, `InstrumentsOff`, which every default composition passes (the product, every gate image, `Linter::new`, the `ryo` binary). Every real tool is one adapter of the same trait in `ryo_profile` (`InstrumentsClockAdapter`, `InstrumentsAllocationsAdapter`, `InstrumentsCountsAdapter`, `InstrumentsTraceAdapter`, `InstrumentsInstructionsAdapter`, `InstrumentsSamplesAdapter`, `InstrumentsHeapSnapshotAdapter`, `InstrumentsHardwareAdapter`, `InstrumentsRunCountersAdapter`, and `InstrumentsOnAdapter` for every tool): what is measured is decided by the adapter an edge passes to `new`. No cargo feature and no runtime tool list anywhere; the command line package ships two binaries, `ryo` (passes `InstrumentsOff`, links no ryo_profile code) and `ryo-profile` (passes `InstrumentsOnAdapter` or the one adapter `--tool <name>` names); the `*_metered` images pass an adapter in their `main`. Build 139's printed clock keys are `InstrumentsRunCountersAdapter`' readings at the owners' points (no engine crate reads a clock; execute's `ScanClocks`, scheduler's `ChildCpu`, project's `workers_cpu` are removed). G5 is checked per binary (0 tool symbols in `ryo`, `tm`, `vec`, `vec_ts`, `vec_rust`); G6 is "the `ryo` binary links no ryo_profile code"; `every-tool-has-off` is retired (one Off for the one trait). Text below that speaks of slots, a kit or a `profile` feature is the record. [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"] Each N line reads with the new names: "the kit" is the `I: Instruments` adapter, "every slot Off" is `InstrumentsOff`, "a real tool" is a `ryo_profile` adapter. [changed: ON-ADAPTER 29 Nov: owner "simplify it": was `InstrumentsOnService`, an application service over nine adapters]

PROFILING 29 Nov (bead ryo-fmx3.1.13.23.4.166; profiling.md, PATTERN.md section 9). Each line says how its measure is obtained:
**point** (the injected kit at the crate's own typed points, read from the METER rows of the metered run or of the crate's bench
run with the real kit), **out of process** (`benchmark-collector profile <target> --by-crate`, no code), **bench** (the crate's
`benches/performance.rs` through its public `new` and `fixtures`), **run** (a run-level figure or key build 139 already prints).
"The crate's profile" is `benchmark-collector profile crate:<lib> --by-crate --observers all` over its bench binary; "the run
profile" is the same over the gate workloads (`image:vec fastapi`, `image:vec dagster`, `image:vec_ts hono`,
`image:vec_rust ripgrep`, and the zero-file request of each). A line marked "where applicable" passes with `n` when
profiling.md section 3 gives `n` for the crate and its note's reason holds.

| # | Check | How |
|---|---|---|
| N1 | Wall time (P1), bench + run: the crate's profile reports `P1-wall`; lint-path crates: `wall1`, `wall10` at build 139 or better beyond NF | Script: `profiling.py outputs` + `gate-compare.py` |
| N2 | CPU time (P2), bench + run: the crate's profile reports `P2-cpu`; lint-path crates: `cpu1`, `cpu10` beyond NF | Script: `profiling.py outputs` + `gate-compare.py` |
| N3 | Phase clocks (P3), run: where the crate produces one of `prep read_parse first second project assembly admission`, it is printed under its build-139 name and meaning (benchmarks decision 8, M18; the clock it reads: the kit's RunCounters slot, profiling.md O9 and 1.7: a reading only in the measuring images, `*_metered` with `RYO_INSTRUMENTS=run_counters`; 0 with `InstrumentsOff`) | Read: brief OWNS line against `CHECK_SESSION` of a measuring image |  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]] [changed: SIMPLER 29 Nov: owner "simplify it"]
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
| N24 | Retained bytes (P25), run: where the crate keeps answers past the run (execute), the retained-bytes figure (row 18) is a DONE WHEN line with its bar [changed: RECHECK-SHARED 29 Nov: was "(execute, store)"; profiling.md section 3 gives the store `n` for P25 and no work order holds a retained-bytes command for it (recheck/outbound-store.md)] | Read: brief |
| N25 | Page faults (P26), bench: the crate's profile reports minor and major faults | Script: `profiling.py outputs` |
| N26 | Context switches (P27), bench: the crate's profile reports voluntary and involuntary switches | Script: `profiling.py outputs` |
| N27 | CPU migrations (P28), bench: the crate's profile reports migrations | Script: `profiling.py outputs` |
| N28 | System calls by crate (P29), out of process: the crate's lib appears in `P29-syscalls` by kind; a domain or application crate's count is 0 | Script: `profiling.py outputs` |
| N29 | File bytes by crate (P30), out of process: the crate's lib appears in `P30-io-bytes`; 0 for a crate that does no I/O | Script: `profiling.py outputs` |
| N30 | Kept-store size (P31), run: where the crate keeps records (cache), the `store` cell holds beyond NF and Asymptote `store-bytes`, `store-files` are seeded | Script: `gate-compare.py` |
| N31 | Session counters (P32), run: every `CHECK_SESSION live`, `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS` key the crate feeds is still printed with build 139's name and meaning (G2) | Read + process-contract smoke test |
| N32 | Node counters (P33), run: where the crate counts node runs (execute, lint, sdk), `ryo::node_counters` `run` with `runs`, `nodes` is emitted | Read |
| N33 | Rows in and out (P34), point: where the crate makes rows (an operator run, a stage, a fill), its point's counts row carries `rows_in`, `rows_out`; with `calls` and the clock's `cpu_ns` these are the old ledger's columns | Script: `profiling.py outputs` |
| N34 | Outcomes (P35), point: where an answer matters (found or missing, refused or run), each answer is its own point or an outcome counted at its point (`Instruments::outcome(point, OutcomeName)`, each `OutcomeName` a constant of the crate's `types.rs`, never a literal at a call site), so its counts appear [changed: RECHECK-SHARED 29 Nov: "or an outcome counted at its point" added: domain/measure counts answers with `Instruments::outcome` (api.txt USE CASES) and the locked specs use it (recheck/outbound-cache.md, outbound-language.md)] | Read: brief POINTS + Script: `profiling.py outputs` |
| N35 | Growth (P36), bench: each bench runs at N and 4N and prints `ns-per-element`, `ns-per-element-4n`, `growth-percent`, held by `performance/<crate>` lock entries | Script: `profiling.py static` + Asymptote |
| N36 | Micro-bench (P37), bench: the crate registers `[[bench]]` targets covering every public use case and service method, through its public `new` (with `InstrumentsOff::new()`) and its `fixtures` only | Script: `profiling.py static` | [changed: SIMPLER 29 Nov: owner "simplify it"]
| N37 | Per-rule compile and case times (P38), run: where the crate compiles rules (ryoql, plan, programs), `bench-verify` `compile-ms`, `max-case-ms`, `total-ms` still run | Read: benchmarks sheet |
| N38 | Binary size by crate (P39), out of process: the crate's lib appears in `P39-binary-bytes` of the build profile of every image that links it | Script: `profiling.py outputs` |
| N39 | Compile time by crate (P40), out of process: the crate appears in `P40-compile-s` of the build profile | Script: `profiling.py outputs` |
| N40 | Tool: clock. The crate's points drive the kit's clock slot; the metered run has a clock row per point; with `InstrumentsOff`, none | Script: `profiling.py outputs` | [changed: SIMPLER 29 Nov: owner "simplify it"]
| N41 | Tool: allocations. The crate's points drive the allocations slot; an allocations row per point in the metered run | Script: `profiling.py outputs` |
| N42 | Tool: counts. The crate's points drive the counts slot; a counts row per point; tests.tsv has `<crate>_enters_every_point` (the crate's services over `RecordingInstruments`, `RecordingInstruments::new()`: every POINTS entry seen, every start stopped) | Script: `profiling.py static` + `outputs` | [changed: SIMPLER 29 Nov: owner "simplify it"]
| N43 | Tool: trace. The crate's points drive the trace slot; a trace span per point in the metered run's trace file | Script: `profiling.py outputs` |
| N44 | Tool: instructions. The crate's points drive the instructions slot; under Callgrind with collection off, a trace collected at the crate's points holds only them | Script: `profiling.py outputs` |
| N45 | Tool: samples. The crate's points drive the samples slot; a perf run of the metered image has the crate's point markers | Script: `profiling.py outputs` |
| N46 | Tool: heap. The crate's points drive the heap slot; a heap row (live bytes, blocks) per point | Script: `profiling.py outputs` |
| N47 | Tool: hardware. The crate's points drive the hardware slot; a hardware row per point where the host supports it, `unsupported` elsewhere | Script: `profiling.py outputs` |
| N48 | Tool: run counters. Build 139's printed run counters (`ScanClocks`, `spread`'s `child_cpu`, the `CHECK_SESSION live` phase keys, `worker_cpu`) are read through the kit's RunCounters slot only; the product and gate images compose `InstrumentsOff`, RunCounters Off, so the clock keys print 0 there; the measuring images (`*_metered` with `RYO_INSTRUMENTS=run_counters`, RunCounters real: `ryo_profile`'s `InstrumentsRunCountersAdapter`) print build 139's keys, and the per-phase comparison against build 139 runs on them (profiling.md O9, 1.7) | Read + Script: `gate-compare.py` (the phase keys, from the measuring images only) |  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]: was "the product and gate images compose `ryo_scheduler::GateKit`, whose one real slot is RunCounters, so `CHECK_SESSION` prints build 139's keys (O8)"] [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
| N49 | The kit in every service: every public constructor of a service, adapter or use-case implementation whose interface is CROSSED per file, step, worker or request (`Stores::new`, the adapters' factories, every `<Name>UseCaseImpl::new`) takes `I: ryo_measure::Instruments` (form A) or `E::Instruments` (form B), generic, never `dyn`, never built inside the crate; a `..Service::new` without it is named under the brief's NOT MEASURED AT A POINT with its per-element reason | Tastemaker `service-takes-instruments` + Script: `profiling.py static` |
| N50 | Typed points: the listing has the crate's `<Crate>Point` enum (types.rs) and its `From<<Crate>Point> for PointName`; the brief's POINTS line names each with its stable name; no `PointName(` outside types.rs. An edge's `<Crate>Point` is private (`pub(crate)`), named on its brief's POINTS line, not on its listing [changed: RECHECK-SHARED 29 Nov: the edge line added (recheck/edges-sdk.md: `SdkPoint`, profiling-beads/20-sdk.md)] | Script: `profiling.py static` |
| N51 | No point inside a per-cell, per-row, per-element or per-token loop; the brief's NOT MEASURED AT A POINT line names each such place, one per line, measured out of process instead | Read + Script: `profiling.py static` |
| N52 | Every part worth swapping on its own is injected through `new`, generic (the brief's SWAPPABLE PARTS line, from the crate's locked spec in profiling-beads/); a private part is per cell, per row, per element or per token and says so on one line | Read: profiling-beads/<bead>-<crate>.md against the listing |
| N53 | Only edges choose tools: no engine crate names `ryo_profile`, `profile_tools`, a real tool, `Kit::all_on` or a non-Off slot, and no product or gate composition holds a real tool (RunCounters included); only the command line's `profile` build, the `*_metered` images and an SDK user's `Linter::instrumented` compose `ryo_profile`'s tools [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]] [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"]]; no engine crate calls a clock, an allocator counter, a tracing span or a profiler itself | Tastemaker `instruments-composed-at-edge`, `no-local-timing` + Script: `profiling.py static` |
| N54 | Zero cost off: the product and every gate image compose `ryo_measure::InstrumentsOff` (every slot Off, RunCounters included); G1 (+0.2% instructions per crate against build 139), G4 (test-only symbols) and G5 (0 real-tool symbols: `ryo_profile`, `idiomatic_sh_ryo_profile`, `profile_tools`, `InstrumentsRunCountersAdapter`, `RecordingInstruments` in `tm`, `vec`, `vec_ts`, `vec_rust` and the default `ryo`); G6 (an install with cargo's defaults leaves `profile` off) [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"]]; no METER line on a gate image's stderr | Script: G5 (`nm`) + `price-root-split.py` |  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was `ryo_scheduler::GateKit` (every slot Off but RunCounters, O8); now `AllOff` in the product and every gate image, build 139's clock keys read in the measuring images (profiling.md 1.7)] [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
| N55 | Each per-step point (a kernel run, about 1 us) has the brief's landing-gate line "+0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff" | Script: `profiling.py static` | [changed: SIMPLER 29 Nov: owner "simplify it"]
| N56 | The work order states it: brief.md has its `PROFILE` item with TAKES INSTRUMENTS, POINTS, NOT MEASURED AT A POINT, SWAPPABLE PARTS, OWNS, BENCH and its DONE WHEN commands, each with its expected result | Script: `profiling.py static` + `check-workorders.py` |
| N57 | IMPORTS: every crate that takes the kit names `measure` in its sheet's IMPORTS line and its brief's MAY IMPORT; a language reaches it through `ryo_language`'s re-export (`ryo_language::Instruments`), so its IMPORTS line is `language` [changed: RECHECK-SHARED 29 Nov: was "name `measure` (every crate but measure itself and the tools)"; the rule `checks/profiling.py` applies, stated as the rule] | Script: `check-graph.py` + `profiling.py static` |
| N58 | No profiling code of the withdrawn designs: no `Profile` ledger, `LedgerLines`, `LintRound`, `#[metered]`/`#[unmetered]`, `Meter` port, `Timed<..>` wrapper or Env `Profile` slot on any listing | Script: `profiling.py static` |
| N59 | The crate appears in every per-crate measure's output: `profiling.py outputs` over the run profile and the crate's profile prints no `MISSING <measure> <lib>` line | Script: `profiling.py outputs` |
