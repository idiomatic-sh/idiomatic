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
| A2 | Each use case is one trait named like its directory, its methods the ones its drafted callers ask for (several methods per use case allowed, each with its contract cases beside it, `fixtures/contract.rs`); a domain crate's concept is the same: one trait per concept named for its directory; an edge's use cases are its "entry" functions (the SDK's plain functions, `Linter::new`, `Linter::lint`, `query::run`, `query::validate`), not traits. Nothing else is public except types reachable from those signatures, and the one builder and reader of a reachable type (a key maker, a record writer and reader) count as reachable. [changed: PICKS 29 Nov (owner: "sure whatever those look fine"; PENDING.md picks 3 and 10; plan 7.8, ryoql 6.7, corpus 15.7, cache 14.9, sdk 20.9): was "Each use case is one trait with one method named like it, and nothing else is public except types reachable from those signatures"] | Read + Tastemaker `use-case-methods` |
| A3 | Each port is declared by the crate that uses it, or by a shared crate when several unrelated crates use it and the sheet names them | Read |
| A4 | Everything an implementer needs to implement a port is public (trait, associated types, every type in its signatures, constructors) | Stub compile: adapters and fixtures build |
| A5 | Everything else is private, with a reason under NO LONGER PUBLIC | Stub compile: private items are `pub(crate)`; probe fails if reached |
| A6 | There is one factory per adapter, and only edges call factories | Tastemaker `factory-calls` |
| A7 | The built crate's public API will equal `api.txt` line for line | `checks/listing-diff.py` in DONE WHEN |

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
| D1 | The crate's spec matches its namespace: `domain` for domain/, `nu-hex` 0.4.0 for application, outbound, inbound and edges, Ryo `language` for languages, plus `sdk`/`cli` on the edges | Read + tm-entries.md |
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
| G1 | Every benchmark that reaches this crate still builds against the listing and measures the same thing | Read: benchmarks sheet 5e |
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
