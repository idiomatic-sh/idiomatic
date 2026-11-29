# Review checklist: what every crate's contract must be (draft for the owner, 29 Nov)

One reviewer per crate checks every line below against that crate's `api.txt`, `sheet.md`, `summary.md` and work order
(`brief.md`, `moves.tsv`, `tests.tsv`), then revises the crate until every line passes. "Script" means a check in
`checks/` proves it; "Read" means the reviewer judges it and cites the line.

## A. Public contract (owner: "the ONLY contracts that we should see are the use cases")
| # | Check | How |
|---|---|---|
| A1 | `api.txt` has exactly three sections: USE CASES, PORTS, FACTORIES (not a contract) | Script: listing sections |
| A2 | Use cases: one trait per use case, one method named like it; nothing else public except types reachable from those signatures | Read + Tastemaker `use-case-methods` |
| A3 | Ports: declared by the crate that uses them, unless several unrelated crates use them (named on the sheet) | Read |
| A4 | Everything an implementer needs to implement a port is public (trait, associated types, every type in its signatures, constructors) | Stub compile: adapters and fixtures build |
| A5 | Everything else is private, with a reason under NO LONGER PUBLIC | Stub compile: private items are `pub(crate)`; probe fails if reached |
| A6 | Factories: one per adapter, called only by edges | Tastemaker `factory-calls` |
| A7 | The built crate's public API will equal `api.txt` line for line | `checks/listing-diff.py` in DONE WHEN |

## B. Types in signatures (owner: "optional is moronic"; "no public contracts have plain types")
| # | Check | How |
|---|---|---|
| B1 | No `Option` anywhere public: two methods, a named enum, or a port not called | Script: `check-plain.py` |
| B2 | No bare primitives: no str/String, integers, floats, bool, char, tuples, `&[u8]` in public signatures or fields; named newtypes instead | Script: `check-plain.py` |
| B3 | One definition per concept: every type defined in exactly one listing; shared vocabulary reused, not copied | Script: `check-types.py` |
| B4 | Every enum lists its variants; every struct its fields | Stub compile |
| B5 | No layout word in a signature (rows, columns, `Vec<u64>`, slots) | Read |

## C. Dependency injection (owner: "it makes testing so much easier"; PATTERN.md rule 3, section 7)
| # | Check | How |
|---|---|---|
| C1 | Long-lived dependencies (factories, catalogs, scheduler, cache, corpus) injected once through `new` | Read |
| C2 | Per-worker state (the worker's store, dictionary layer) created from an injected factory into the worker's scratch, never passed per method | Read + Script: no method signature names the store |
| C3 | Methods take only what they act on (a file, a request, a rule) | Read |
| C4 | Injected types are generic parameters; one environment trait once a service has more than three dependencies or holds another crate's service | Read |
| C5 | `dyn` only where crossed once per call or per file; never on a domain trait (except the fill sink) | Tastemaker `static-domain-interfaces` |
| C6 | Only edges name concrete implementations | Tastemaker `factory-calls` |
| C7 | A test fixture can implement each use case and port in a few lines; at least one test drives the crate through fakes | Read: tests.tsv names it |

## D. Pattern and layout (owner: "one pattern everywhere"; "file names are design primitives")
| # | Check | How |
|---|---|---|
| D1 | Crate spec matches its namespace: `domain` for domain/, `nu-hex` 0.4.0 for application, outbound, inbound and edges, Ryo `language` for languages, plus `sdk`/`cli` on the edges | Read + tm-entries.md |
| D2 | Concepts, values and items are directories; files named only by primitive (`interface.rs`, `service.rs`, `types.rs`, `value.rs`, `constants.rs`, `errors.rs`, `item.rs`); `<dir>.rs` holds only `mod` lines | Read: sheet 5t Files |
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
| F3 | Allocation and crossing tests listed where the crate touches hot data | Read: tests.tsv |
| F4 | The work order's PERF TO HOLD does four things. It names the gate cells. It states the bar-cell rule: no cell worse than build 139 beyond that cell's measured noise floor, with build 139 re-measured in the same window (medians of three passes, NF from nf139), never "+0.5%". It states the per-crate instruction bar (G1 +0.2%). It lists every improvement `gate-outcome.md` assigns to the crate, each with its expected figure and the cell that must show it, or says "none of its own" | Read, against `gate-outcome.md` |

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
| I1 | No open choice: no BLOCKED ON OWNER line, no "builder decides" | Script: grep |
| I2 | `moves.tsv` covers every file of the crate's concept, each source path and range real at its revision | Script: `coverage.py` |
| I3 | `tests.tsv` carries every test of the old code or says why not; contract tests for each port's adapters | Read |
| I4 | DONE WHEN lines are commands | Read |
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
