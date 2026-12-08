# Review checklist: Technical Requirements

## Accepted feedback review

Review the changed code with these questions. In the crate’s `qa.md`, link the evidence for this revision.
For a check due at a later stage, name its owner and work order.

- [ ] Which caller needs each public operation? [Domain ownership](../../../../.agents/skills/ryo-domain-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Tastemaker placements](tm-entries.md#55-package-placements)
- [ ] Can I replay a real fixture with just this package? [Replay contract](profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](QA-DOCS.md#current-review-evidence)

For each accepted finding, update the permanent check, show that it catches the original defect, and link its passing rerun before closing the review.

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.133 | The pass/fail review checklist, agreed with the owner | closed |
| ryo-fmx3.1.13.23.4.166 | Section 6.N: every crate measured every way | open |
| ryo-fmx3.1.13.23.4.171.3 | This page in the spec template | open |
| ryo-fmx3.1.13.23.4.178.28.34 | Document QA verdict and cited findings | see QA-DOCS.md |

## 1. Purpose

Every crate's contract is reviewed against one list of pass/fail checks. This page is that list: what each check
requires, and whether a script or a reader decides it.

## 2. Scope

Review api.txt, sheet.md, spec.md and the work order (brief.md, moves.tsv, tests.tsv and tests/fit.rs) for every crate.
Use fresh results. checks/review-prechecks.md is a precheck snapshot. The joined gate is specified in
gate-outcome.md and gate-nocopy.md.

## 3. Definitions

| Term | Meaning |
|---|---|
| PASS | Every applicable part holds, with the evidence named for this stage. |
| FAIL | Cite the breaking line, missing evidence or failing receipt. |
| N/A | Cite the listing, brief or matrix cell and reason the role is absent. |
| Script | Run on the complete intended inputs. Check exit status and diagnostics for this row. |
| Read | Compare the named pages or receipts and cite the deciding lines. |
| Listing | A crate's api.txt, its exact public interface. |
| Build 139 | Reference commit `2a207464c`. |
| NF | The cell's measured noise floor from nf139. Compare both arms in the same window, three passes each. |
| G1–G6 | Use gate-nocopy.md section 6 verbatim for every requirement, image and control. |
| P1–P40 | The measures in profiling.md section 8.2. P10 is retired, leaving 39 active measures. |
| Instruments | The injected trait `instrumentation::Instruments`. The standalone package provides `instrumentation::Off`. |

G1 applies on fastapi, dagster, hono, ripgrep and root replay. On each, both total Ir and each non-std crate with at
least 1% of baseline workload Ir must stay within +0.2% of build 139. Smaller crates count in the total only.
G2 judges peak memory. N31 preserves the session keys. G3 caps allocator calls at +0.5%.
Apply G4, G5 and G6 in full, including their symbol patterns, images, dependency, build and install checks (N54).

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

1. Before the build, the reviewer checks every applicable line for each of the 24 contract folders. Read the pages,
   run the scripts on those pages and use the locked stub compile wherever specified. Check the actual input inventory:
   missing input, a failed invocation or silence from a check that skipped its input cannot establish a pass.
2. “Before” in Verified by names the deciding contract evidence. For every “Build” entry, read the work order
   for the named executor, inputs, command, expected result and order. Cite the brief row. A joined result becomes
   due when the builder or integrator has the real code, images or gate. Keep the two verdicts distinct.
   Verify the dependency waves in BUILD.md step 3, one builder per crate and at most five active builders.
   One coordinator resolves cross-crate changes and releases the next wave only after the integrator's wave gate passes.
3. Record PASS, FAIL or a cited scope decision for every ID. Require every applicable row to pass before starting to
   code. Record the document verdict and line findings on its QA bead. At the build, record the actual built API,
   test, Tastemaker, profile and gate receipts on the corresponding builder or integration bead.
4. For C and N, trace each behavior choice to the adapter passed through new, in the pages now and the code at build.
   BUILD.md section 7 forbids a behavior-selecting Cargo feature, cfg, environment read, mode or boolean. D8 forbids
   Cargo
   features for tests in every crate, including `fixtures`. For a measured service use its injected kit. For a tool or
   edge inspect its actual composition.

### 6.A Public contract

Why: "the ONLY contracts that we should see are the use cases".

| ID | Requirement | Verified by |
|---|---|---|
| A1 | Listing sections | Before: section inventory below. |
| A2 | Caller-facing methods | Before: listing and cases. Build: E1 rule. |
| A3 | Port ownership | Before: read sheet and callers. |
| A4 | Public implementer surface | Before: stub compile of adapters and local fixtures. |
| A5 | Private and removed items | Before: read reasons and compile visibility probes. |
| A6 | One factory per adapter | Before: read wiring. Build: inspect calls and run factory-calls. |
| A7 | Built public API equals the listing | Before: read listing and probes. Build: diff, rustdoc and compile. |

**A1.** Check all 24 listings with the A1 inventory in section 7. The 23 product listings have exactly three public
sections in order: USE CASES, PORTS and FACTORIES (construction, not a contract), then NO LONGER PUBLIC. The
benchmark process/tool listing identifies its consumers and groups declarations under the owning tool or image.

**A2.** Each use case has one trait named for its directory and may have several methods. Match each method to its
caller and the implementing crate's own tests. A domain concept also has one trait named for its directory.

An edge's use cases are its "entry" functions
(the SDK's plain functions, `Linter::new`, `Linter::instrumented`, `Linter::lint`, `query::run`, `query::validate`),
not traits. Nothing else is public except types reachable from those signatures, and the one builder and reader of a
reachable type (a key maker, a record writer and reader) count as reachable. Compare the applicable use-case-methods
placement and rule fixtures under E1.

**A3.** Each port is declared by the crate that uses it, or by a shared crate when several unrelated crates use it
and the sheet names them.

**A4.** Everything an implementer needs to implement a port is public (trait, associated types, every type in its
signatures, constructors).

**A5.** Everything else is private, with a reason under NO LONGER PUBLIC. Check that a retained private item is
`pub(crate)` and a downstream probe that reaches it fails.

**A6.** Count one factory per adapter and trace every concrete construction and factory call to its composition
root. Edges compose the product. The benchmark tool and image mains compose their own processes. Check
factory-module references with Tastemaker and inspect the construction sites it cannot see.

**A7.** The built crate's public API will equal `api.txt` line for line. Derive-generated impls are omitted from
api.txt and ignored by `checks/listing-diff.py` (the text form `-sss` drops them, and in rustdoc JSON an impl
carrying `#[automatically_derived]` is skipped). A type's derives are written once, `[derives: Clone, Copy, ..]` on
its own line, which the stub workspace turns into `#[derive(..)]`. An `impl` line of a derivable std trait on a
listing is compared only when tagged `hand-written`. Run checks/listing-diff.py as specified in DONE WHEN. Compare
full rustdoc paths, re-exports, lifetimes, generics and where clauses and compile downstream uses that depend on
those paths and bounds.

### 6.B Types in signatures

Why: "optional is moronic"; "no public contracts have plain types".

| ID | Requirement | Verified by |
|---|---|---|
| B1 | No public Option | Before: check-plain.py, Option diagnostics. |
| B2 | Named public types | Before: check-plain.py, primitive diagnostics. |
| B3 | One owner per type | Before: check-types.py and caller review. |
| B4 | Complete public shapes | Before: read listing and probe opaque values. Build: compare rustdoc. |
| B5 | Layout-independent signatures | Before: read and probe. Build: run backend contract cases. |

**B1.** Product listings follow the signed no-public-Option rule. Require ordinary inputs, and name states that callers
must distinguish. An external wire format may omit a field when omission has a documented meaning. Decode that
meaning at the boundary and test missing, invalid and present inputs (QA3).

**B2.** No bare primitives: no str/String, integers, floats, bool, char, tuples, `&[u8]` in public signatures or
fields. Use named newtypes instead.

**B3.** One definition per concept: every type defined in exactly one listing. Reuse shared vocabulary. Trace
equivalent types across callers even when their spellings differ.

**B4.** List every enum variant and public field from the real interface. Mark opaque representations explicitly and
probe their public constructors and readers. A synthetic stub field supplies no evidence about the real layout.

**B5.** No signature exposes physical storage or ownership (slot arrays, column buffers or owned cell vectors).
Logical counts, shapes and projections such as table’s named `rows_in` and `rows_out` counters and its `ColumnNumber` keep their domain meanings. Exercise
a second backend through the same signatures (PATTERN.md section 6.5).

### 6.C Dependency injection

Why: "it makes testing so much easier" (PATTERN.md rule 3, section 7).

| ID | Requirement | Verified by |
|---|---|---|
| C1 | Inject long-lived collaborators | Before: read constructors and callers. |
| C2 | Worker store stays private | Before: checks/check-di.py and listing. |
| C3 | Call-scoped loans | Before: read method signatures and lifetimes. |
| C4 | Generic injection and environment | Before: read constructor and held types. |
| C5 | Static dispatch on hot paths | Before: read crossings. Build: rule and sink cases. |
| C6 | Concrete composition | Before: read A6 wiring. Build: factory-calls and construction sites. |
| C7 | Fixture implementations | Before: read tests.tsv. Build: run the fake-driven tests. |

**C1.** Long-lived dependencies (factories, catalogs, scheduler, cache, corpus) are injected once, through `new`.

**C2.** Inject the store factory at construction. Its factory method `StoreFactory::worker` returns `Self::Store`
so FileBuffers can create its private store on the worker. No other use-case or port method takes or returns the
worker store, takes a factory or requires a Tables-bound store parameter. Constructors and factory functions may
receive the injected factory. This holds for every crate: the buffers own the worker's store privately and do its
work for their
callers (`FileBuffers::{prepare, write, read, write_answers, population, release} and its PackTables implementation`, see operators decision
5.10). See domain/operators/api.txt, FileBuffers::write, write_filled and write_answers for the writer, filler and
typed answer writer.

**C3.** Methods take only what they act on (a file, a request, a rule), plus the worker's dictionary and store
writers lent within one call and never kept (PATTERN.md section 7).

**C4.** Injected types are generic parameters, and a service with more than three dependencies, or holding another
crate's service, has exactly one environment trait.

**C5.** Keep dynamic dispatch at once-per-call or once-per-file seams except for the borrowed domain sinks in
static-domain-interfaces 0.1.0. The language borrows TableFill once per filled relation and calls take and column
for each column to obtain and return the store's spare buffer. ProjectEngine::project borrows RowWriter per project
read and emits rows through it. ProjectEngine::file_rows takes concrete ProjectFileRows. Cell reads stay static.

**C6.** Only the composition roots in A6 name concrete collaborators. Check the factory inventory and actual
construction sites against the injected interfaces.

**C7.** A test fixture can implement each use case and port in a few lines. At least one test drives the crate
through local fakes.

### 6.D Pattern and layout

Why: "one pattern everywhere"; "file names are design primitives".

| ID | Requirement | Verified by |
|---|---|---|
| D1 | Namespace and package patterns | Before: read spec and tm-entries.md. |
| D2 | Role files and modules | Before: checks/check-files.py and file inventory. |
| D3 | Interface and implementation | Before: read concept and move inventory. |
| D4 | File length and names | Before: read moves. Build: Tastemaker and file lengths. |
| D5 | Import directions | Before: check-graph.py and compare both lists. |

**D1.** The crate's spec matches its namespace (PATTERN.md section 6.4): `domain` for domain/, `nu-hex` 0.4.0 for
application, outbound and inbound, Ryo `language` for languages, `sdk` for edges/sdk and `cli` for edges/cli (an
edge places no `nu-hex`). For benchmarks follow benchmarks/spec.md section 2 and the placements in tm-entries.md
section 5: tools/benchmark, tools/benchmark_contracts, tools/profile_tools, crates/ryo/benchmarks/lint_images, the
language linter benches and crates/tastemaker/benchmarks/project/live.

**D2.** Match each effective destination in moves.tsv and the package tree to a positive role in its applicable
spec. For domain sources, concept directories contain the approved role files (including schema, types, service,
interface and declared constants where applicable); module shells declare the prescribed modules. Nu-hex and edge
packages use the roles in their own placements. Historical source basenames in the move ledger do not define
roles. For domain package tests and benchmarks use the additional paths in the
[domain test suites](PATTERN.md#domain-test-suites). Check each applicable Cargo root and its suite wiring
against the TM placement. Independently verify that Cargo ran the expected named tests under each target.
Run allocation cases serially with fresh profiler state. Keep the crate's native UI and BDD checks.

**D3.** When a concept requires a shared interface, declare its trait in `interface.rs` and implement local
behavior in `service.rs`. Keep plain records free of caller-specific behavior. A
contract-only concept has no local service: table declares StoreFactory and outbound/store implements it. Domain has
no I/O.

**D4.** No file over 400 lines. No catch-all names (common, utils, shared, helpers). Zero applicable violations
under E1.

**D5.** Check the sheet graph and compare the complete normalized IMPORTS and MAY IMPORT sets in the sheet and
brief. Languages import only language and reach Instruments through its re-export. Reject either an extra or missing
entry in either set, and a forbidden import present in both. Check each mismatch on a failing example.

### 6.E Tastemaker

| ID | Requirement | Verified by |
|---|---|---|
| E1 | Zero applicable violations | Before: read rule, scope and fixtures. Build: Tastemaker. |
| E2 | Package and spec placements | Before: read tm-entries.md. |
| E3 | Versioned path changes | Before: read placements and E4 receipts. |
| E4 | Usable rules and specs | Before: inspect assets and stub receipts. Build: Tastemaker. |

**E1.** Require zero applicable violations in tm-entries.md section 5.15 and on the built crate. Check A2 against
the use-case-methods rule, its use-case 0.1.4 SDK-facing contract placement and passing and failing fixtures.
Each implementation covers its caller-facing methods with its own cases (A2, H3). A one-method remediation or a
closed but excused row cannot establish a pass. BUILD.md section 7 forbids per-item exemptions, suppressions and
baselines.

**E2.** `crate-<name>` and its spec entry exist in `tm-entries.md`, pointing at the new path.

**E3.** Any rule that hard-codes an old path has its new version listed. Check every changed rule and spec at its
new version, asset path, placement and include scope.

**E4.** Every new rule the crate relies on (`no-cell-copies`, `static-domain-interfaces`, `env-beside-struct`,
`test-only-features`) is specified by its intent and globs. Include all profiling rules. Read the real versioned
assets and live placements, with positive and planted-failure fixtures, build 139 validation and stub-tree execution
receipts (tm-entries.md section 6).

### 6.F Performance

Why: keep the performance wins.

| ID | Requirement | Verified by |
|---|---|---|
| F1 | Every live gain retained | Before: read perf-gains.tsv, listing and moves. |
| F2 | Borrow hot data | Before: read signatures. Build: no-cell-copies. |
| F3 | Allocation and crossing tests | Before: read tests.tsv. Build: run listed tests. |
| F4 | Landing bars and improvements | Before: read success criteria. Build: joined gate. |

**F1.** Every live gain the crate carries (`perf-gains.tsv`) names an item on its listing that keeps it. Reconcile
upgrades.md sections 0–7 with the first move: winning revision and range, destination, listing item, test, measured
target and retained gains for each assigned crate.

**F2.** Keep stored tables in place. Readers borrow, cursors are Copy, and inner loops use static dispatch.
For an explicit transfer of owned columns, verify that the receiving adapter preserves compact constant, sequence and delta encodings,
and reuses the owned allocation when full width is required. Check decoded values, retained bytes, allocation counts
and original-column sharing.

**F3.** Allocation and crossing tests are listed wherever the crate touches hot data.

**F4.** Read PERF TO HOLD or section 2 Success criteria against gate-outcome.md. Name every assigned cell and
expected figure, or record “none of its own”. Compare same-window medians of three against build 139 using the
cell's nf139 floor (additive bytes for store), and apply the full G1 rule in section 3. Verify F1's assigned
upgrades from the first build, identical bench answers and inter-call reuse. Price the candidate-linked live Root
product check at the original worker count: equal SARIF and at most 35,393,101,848 Ir retain the 7.3% gain.
Judge replay separately on its own receipts against matched build-139 replay (gate-outcome.md section 8.3). Record a
missed expected improvement as OWED on its crate's perf bead under
gate-outcome.md section 8.4.

### 6.G Benchmarks

Why: keep the benchmarks we wrote.

| ID | Requirement | Verified by |
|---|---|---|
| G1 | Bench builds and measures equivalent work | Before: trace callers. Build: joined benchmarks. |
| G2 | Stderr keys and tracing events | Before: read process contracts. Build: smoke tests and N31/N48. |

For a domain or nu-hex package, check [the three TM replay rules](tm-entries.md#10e-component-replays)
using its real source layout. Verify that a clean checkout runs the crate target with the pinned capture,
calls the production implementation, and reproduces the expected outputs. Check that the comparison uses the
same capture digest and collector settings on both arms. File placement establishes the static layout.
N49 and N53 cover production forwarding and root composition. N59 requires actual tool evidence from the
exercised whole-program path. Use the [delivery checkpoints](BUILD.md#isolated-replay-and-the-whole-program-run)
to attribute the isolated and integrated results.

**G1.** Trace every baseline caller in benchmarks/sheet.md sections 5 and 8 to its current listing signature and
specify the reference request, answer, receipt and metric meaning. Build the named targets and compare the same
workloads, replay receipts, pricing, locks and installed-command smoke tests on the joined images
(benchmarks/brief.md section 5).

**G2.** Stderr keys and tracing events the gate reads are still produced. Check the conditional records, live
placeholders, separate metered clocks and the harness event under N3, N31, N32 and N48.

### 6.H Modularity

Why: change one part fast.

| ID | Requirement | Verified by |
|---|---|---|
| H1 | One responsibility | Before: read the ownership line. |
| H2 | Independent local implementation | Before: read levers, contracts and cells. |
| H3 | Self-contained crate | Before: read (a)–(d) and check (a)–(c) by script. Build: run its tests alone. |

**H1.** "Owns" is one thing, without "and".

**H2.** Each crate can change its local implementation without reaching into another crate's internals. For a shared
lever, name the collaborators, their shared contract and joint acceptance cells (levers.md L24). For the frozen
prepared set, execute, programs, operators and screen share the target of 412 requirement_bindings at every worker
count. For L28 a provider can add a language-owned named relation locally through named_declarations/named.
A shared addition changes the domain/relations catalog and outbound/language generated Fillers and awaits
declarations (levers.md L28).

**H3.** The crate builds and runs its tests on its own. No crate uses another crate's test code or test inputs.
PASS only if all four conditions hold. FAIL on any one, citing the line. Check (a)–(c) against the manifests,
dependencies
and exports with `checks/self-contained.py` when available. Read the pages and local tests for the pre-build verdict.

- (a) Its normal and dev dependencies are exactly the Ryo crates on its sheet's `IMPORTS:` line plus external crates.
- (b) No crate declares a Cargo feature for tests, including `fixtures`, or enables one on a normal or dev dependency.
- (c) No crate exports test code. Check the listing and exports for shared fakes, doubles, recorders,
  counting stores and shared contract cases.
- (d) Each crate's tests and probes cover only that crate. They use local inputs and mock other crates' traits
  locally. A crate implementing another crate's trait tests its own implementation with its own cases.

### 6.I Work order

Why: "when we build we just follow instructions".

| ID | Requirement | Verified by |
|---|---|---|
| I1 | Closed choices and executable checks | Before: check-workorders.py and resolve IDs. |
| I2 | Complete source moves | Before: coverage.py and revision/range review. |
| I3 | Existing tests and contract cases | Before: read test and mechanism traces. Build: run cases. |
| I4 | Runnable commands and expected results | Before: read resolved rows. Build: named executor runs them. |
| I5 | Contracts compile together | Before: locked stub compile, all targets and features. |

**I1.** No open owner or builder choice or alternative remains. Apply the phrases checked by
checks/check-workorders.py. Resolve each DONE WHEN ID to its section 5 Builder or Integrator row and each keyed
command block. Legacy briefs give literal commands under the two executor headings.

**I2.** `moves.tsv` covers every file of the crate's concept, each source path and range real at its revision.
Reconcile the first move, test and measured target for every assigned winning source with F1.

**I3.** `tests.tsv` carries every test of the old code or says why not. Each adapter's crate tests its implementation
locally.
Trace moved producers, consumers, behaviors and tests to their code. Apply all five PATTERN.md section 6.5 interface
tests (callers, crossing, fixture, second backend, words). Exercise the applicable cases under K4.

**I4.** Every DONE WHEN command runs as written: its arguments are paths, flags and values, not prose, and its
expected result is stated after it. Verify working directory, inputs, order, command, expected result and executor
after following I1's references.

**I5.** The contracts still compile together.

### 6.J Proof and quotes

| ID | Requirement | Verified by |
|---|---|---|
| J1 | Exact source quotations | Before: check-quotes.py and full-signature comparison. |
| J2 | Fate for each ledger trait | Before: checks/check-ledger.py. |
| J3 | Accurate summary | Before: read summary against api.txt. |

**J1.** Enumerate signature quotes in spec.md, brief.md, api.txt, sheet.md and tests/fit.rs. Compare the complete
declaration including multiline parameters and bounds at the named revision. Cite the full source for each manual
check. The script checks annotated prefixes in the listing and sheet.

**J2.** The ledger has no trait without a fate.

**J3.** The one-page summary matches the listing, in plain words.

### 6.K Data flow

Why: "we need to prove the data flow before we commit."

| ID | Requirement | Verified by |
|---|---|---|
| K1 | Graph matches listing | Before: read dataflow.dot against api.txt. |
| K2 | Graph proof | Before: checks/dataflow.py. |
| K3 | Composition probe compiles | Before: locked cold stub compile of the probe. |
| K4 | All fit probes compile | Before: read and compile fit probes. Build: run behavior cases. |

**K1.** The crate's nodes and edges in `dataflow.dot` match its listing: each use case, port, environment and
factory is a node. Represent each held collaborator with a `calls` edge, each impl an `implements` edge, each
composition an edge's `builds` edge.

**K2.** `checks/dataflow.py` passes: no cycle, every interface implemented, every use case reached from an edge,
every consumed type made upstream, no hot data leaving the store outside pack/lend, decode-at-the-end and the cache
write. Trace every path step on the listings.

**K3.** The composition probe type-checks: `idiomatic-sh-ryo-probe`, written by `checks/stub-workspace.py` from
`checks/dataflow_paths.py`, cold with `-D warnings`, 0 errors 0 warnings. A failure is fixed in the sheets, never in
the probe.

**K4.** The crate's `tests/fit.rs` checks that its own listing composes, using local inputs and mocks. It asserts nothing
about another crate's behaviour. It compiles with its stub: probes that use the listing as the moved code must, naming
only
the crate, its `IMPORTS:` crates, `std` and the stub's external crates, each with a `///` line naming the finding it
proves and the build 139 line it mirrors. A reviewer reads it as evidence, and a finding a compiler can prove is
proven there. Require tests/fit.rs for every active package dossier, including the benchmark consumer. The nine language packages use the provider dossier. Apply BUILD.md's mechanism test to every difference: a
non-REVERT mechanisms.md fate, an Accepted, Settled or Measured decision, or cited owner words or measurement. A
Made row can
record structure or the code's way. Use upgrades.md for the winning mechanism. Verify the behavior cases below in I3
and the joined tests.

For the applicable moved paths, trace each case to its test before the build and exercise it on the joined code:

- D1/D7: share the records listed in upgrades.md section 4 once per call for each (target, compatible load),
  including unclaimed targets.
  Seed the frozen subset from that load's Programs. Other records bind at first ask per worker and survive a second
  file. A failing pattern faults only files that reach it.
- D2: read Python's indent-region and Rust's mention via the named-relation path. Check dagster suppression and the
  Tastemaker mention readers.
- D3: lint lowers each rule, checks a refused rule for its diagnostic and runs a rule that lowers. Validate always
  performs the full typed check.
- D4: exercise file, memory and the one-call off adapter at their assigned callers. The discard store serves tests.
  Check reuse across lint calls of answered pairs, project populations, program/schema admissions, interned host
  tables and the selection memo. Each loaded Programs keeps its ScreenRequirements across calls (M19).
- D5/D6: verify the separate install under N54 and the injected session report and measured outputs under N31/N48.

### 6.L No leaks

Why: no language concept and no benchmark rule leaks into a Ryo crate.

| ID | Requirement | Verified by |
|---|---|---|
| L1 | No language leak | Before: leaks.py and moves. Build: read code/tests and Tastemaker. |
| L2 | No rule-specific behavior | Before: leaks.py and moves. Build: inspect code and tests. |
| L3 | Catalog and named declarations | Before: leaks.py and catalog review. Build: exercise named path. |
| L4 | Benchmark packs stay outside Ryo | Before: leaks.py, check-graph.py and moves. Build: inspect readers. |

**L1.** Engine listings, sheets, moved code and tests contain no language name or language-specific node kind,
field, relation or word. Language providers own their vocabulary. Edge composition and its end-to-end tests may name
the languages they link, including the CLI registry's nine languages. Inspect engine behavior under L2 and L3.

**L2.** No linter or benchmark rule concept in any Ryo crate: no rule id or code (Ruff, Oxlint, Clippy, e.g. `E722`,
`F401`), no relation, column, operator, function or special case that exists for one rule or one linter. Trace
behavior even under neutral names. The vocabulary scan only supplies candidates.

**L3.** The sealed catalog owns 78 shared relations. Language-specific relations, kinds and words come through the
language contract. Python declares indent-region and Rust declares mention on the named path. Trace declarations and
readers through surviving programs, with partials kept apart. Check actual engine code and tests for hidden special
cases.

**L4.** Benchmark rule packs, cases and references live only under `tools/` and `languages/*/benchmarks/`. No Ryo
crate reads them.

### 6.M Semantic analysis is not boxed out

Why: "the point is to not box us out of it".

| ID | Requirement | Verified by |
|---|---|---|
| M1 | Additive relations | Before: read contracts against PATTERN.md 6.10. |
| M2 | Independent providers | Before: read contracts against PATTERN.md 6.10. |
| M3 | Repository-wide facts | Before: read contracts against PATTERN.md 6.10. |
| M4 | Earlier phase | Before: read contracts against PATTERN.md 6.10. |
| M5 | Semantic fidelity | Before: read contracts against PATTERN.md 6.10. |

**M1.** A new family of semantic relations (types, resolved references, call targets) can be added through the
catalog or a language's declarations without changing this crate's contract shape.

**M2.** Nothing in this crate assumes a relation is filled by the parser. A relation could be backed by another
library (a type checker).

**M3.** Repository-wide answers can reach the rules that need them. Nothing assumes facts are per file only.

**M4.** A phase before the per-file one (whole-program knowledge first, then per-file rules using it) could be added
without breaking this crate's contract.

**M5.** Nothing semantic is folded or dropped.

How a pass before the per-file phase and a type-checker-backed relation are added is PATTERN.md section 6.10.
Review M1–M5 against each current listing and its promises.

### 6.N Profiling

Why: "every single crate needs to have profiling for every type of profiling set on it"; "a line item for each".

Use profiling.md sections 8.2 (measures) and 8.3 (applicability). For each conditional row cite the crate's matrix
cell and its reason, or the brief's documented unmetered crossing. Measure and profile declare no measuring points of
their own. N49 and N50 apply to the measured services and points each crate actually owns. Point evidence comes from
the injected adapter, bench evidence from the public constructor and local fixtures, process evidence from the
workload, and external measurements from observers of that executable. Section 7 gives the evidence order.

#### Time

| ID | Requirement | Verified by |
|---|---|---|
| N1 | Wall time | Before: read brief. Build: profile and gate. |
| N2 | CPU time | Before: read brief. Build: profile and gate. |
| N3 | Phase clocks | Before: read brief. Build: process records and baseline phases. |
| N4 | Start-up | Before: read brief. Build: gate and startup records. |
| N5 | Warm run and one edit | Before: read brief. Build: gate. |
| N6 | CPU samples | Before: read brief. Build: positive attributed samples. |
| N7 | Off-CPU time | Before: read brief. Build: point rows. |
| N8 | Call time | Before: read brief. Build: point rows. |
| N9 | Latency distribution | Before: read brief. Build: point rows. |
| N10 | Thread utilisation | Before: read brief. Build: live-thread profile. |
| N11 | Start-up by crate | Before: read brief. Build: zero-file profile. |

**N1.** Wall time (P1), bench + run: the crate's profile reports `P1-wall`. Lint-path crates: judge `wall10` against
NF and report and mark `wall1` as info.

**N2.** CPU time (P2), bench + run: the crate's profile reports `P2-cpu`. Lint-path crates: `cpu1`, `cpu10` beyond
NF.

**N3.** Phase clocks (P3): trace ownership of prep, read_parse, first, second, project, assembly and admission from
the brief to the injected kit. All images retain the live count record with zero legacy clocks. Only the measuring
main emits one independent CHECK_SESSION clocks record. Apply N48 and compare the phases with build 139.

**N4.** Start-up (P4), run: where the crate owns start-up (sdk, cli, the images), judge `startup_wall` and
`startup_cpu` against NF, report and mark `startup_rss` as info and `HARNESS_STARTUP` keeps its three keys
process_cpu, request and provider.

**N5.** Warm and one edit (P5), run: where the crate owns them (cache, lint, sdk, images), `warm_cpu warm_wall
edit_cpu edit_wall` hold beyond NF (the one-edit bar unchanged).

**N6.** CPU samples (P6), out of process: the crate's lib appears in `P6-samples` of the run profile (lint-path
crates) or the crate's profile (others), non-zero. When the shared recorder runs, require an attributed `instrumentation::recording` frame in its metered stack evidence. Plain startup requires measured zero exclusive instrumentation Ir with a positive complete run and positive metered control (profiling.md `8.3).

**N7.** Off-CPU (P7), point: every point of the crate has `off_cpu_ns` in its clock row (where applicable).

**N8.** Call time (P8), point: every point of the crate has a clock row with `calls cpu_ns self_cpu_ns wall_ns`.

**N9.** Latency distribution (P9), point: the same clock rows carry `p50_ns p90_ns p99_ns max_ns`.

**N10.** Thread utilisation (P11), run + out of process: where the crate runs workers (scheduler), CPU sampled by
TID while workers live, with busy CPU over wall and `P11-utilisation`.

**N11.** Start-up by crate (P12), out of process: the crate's lib appears in `P12-startup-ir` of the zero-file run
profile (where applicable).

#### Instructions, counters and memory

| ID | Requirement | Verified by |
|---|---|---|
| N12 | Exclusive instructions | Before: read brief. Build: price-root-split.py and G1. |
| N13 | Inclusive instructions and calls | Before: read brief. Build: profile and point rows. |
| N14 | Simulated cache misses | Before: read brief. Build: cache simulation profile. |
| N15 | Simulated branch mispredictions | Before: read brief. Build: branch simulation profile. |
| N16 | Hardware counters | Before: read brief. Build: PMU profile and point rows. |
| N17 | Peak RSS | Before: read brief. Build: profile and info cells. |
| N18 | Peak heap | Before: read brief. Build: profile and heap gate. |
| N19 | Heap at peak by crate | Before: read brief. Build: heap profile. |
| N20 | Allocator calls | Before: read brief. Build: allocations run, profile and price-malloc-calls.py. |
| N21 | Allocated bytes | Before: read brief. Build: allocations run and profile. |

**N12.** Instructions (P13), out of process: the crate's lib appears in `P13-instructions`. Apply section 3's full
G1 share and total rule using build 139's mapped functions, and its brief carries the `PRICE_BY_CRATE=1` command.

**N13.** Inclusive instructions and calls (P14), out of process + point: the crate's lib appears in `P14-inclusive`.
Each point's counts row carries `calls`.

**N14.** Simulated cache misses (P15), out of process: the crate's lib appears in `P15-cache-misses` (I1, D1, LL).

**N15.** Simulated branch mispredictions (P16), out of process: the crate's lib appears in `P16-branch-misses`.

**N16.** Hardware counters (P17), point and run: check raw cycles, instructions, cache misses and branch misses for
the host. Compute IPC only from supported instructions and nonzero cycles. Record unsupported for unavailable events
or an unavailable ratio.

**N17.** Peak RSS (P18), bench + run: the crate's profile reports `P18-peak-rss`. Lint-path crates: `rss1`, `rss10`
(info).

**N18.** Peak heap (P19), bench + run: the crate's profile reports `P19-peak-heap`. Lint-path crates: `heap1`,
`heap10` beyond NF (G2).

**N19.** Heap at peak by crate (P20), out of process: the crate's lib appears in `P20-heap-at-peak`.

**N20.** Allocator calls (P21), out of process + point: the crate's lib appears in `P21-alloc-calls`. Each point's
allocations row carries `allocs`. On the gate workloads the total holds within +0.5% (G3).

**N21.** Allocated bytes (P22), out of process + point: the crate's lib appears in `P22-alloc-bytes`. Each point's
allocations row carries `alloc_bytes`.

#### Allocation, I/O and session measures

| ID | Requirement | Verified by |
|---|---|---|
| N22 | Allocations independent of N | Before: read tests.tsv. Build: N/4N allocation test. |
| N23 | Cell crossings | Before: read tests.tsv. Build: crossing test. |
| N24 | Retained bytes | Before: read brief. Build: retained-bytes gate. |
| N25 | Page faults | Before: read brief. Build: minor/major fault receipts. |
| N26 | Context switches | Before: read brief. Build: both switch counters. |
| N27 | CPU migrations | Before: read brief. Build: migration count. |
| N28 | System calls by kind | Before: read brief. Build: per-kind I/O receipt. |
| N29 | File bytes | Before: read brief. Build: read/write receipt. |
| N30 | Kept-store size | Before: read brief. Build: store gate and both lock entries. |
| N31 | Session counters | Before: read brief. Build: conditional process records. |
| N32 | Node counters | Before: read brief. Build: harness event. |
| N33 | Rows in and out | Before: read brief. Build: counts rows. |
| N34 | Outcomes | Before: read brief. Build: outcome rows. |

**N22.** Allocations independent of N (P23), test: where the crate is on the per-file path, tests.tsv names an
allocation test that holds the per-file count constant at N and 4N.

**N23.** Cell crossings (P24), test: where the crate touches cells, tests.tsv names a crossing test proving
`owned_cell` 0 and reads in place.

**N24.** Retained bytes (P25), run: where the crate keeps answers past the run (execute), the retained-bytes figure
(row 18) is a DONE WHEN line with its bar.

**N25.** Page faults (P26), bench: the crate's profile reports minor and major faults.

**N26.** Context switches (P27), bench: the crate's profile reports voluntary and involuntary switches.

**N27.** CPU migrations (P28), bench: the crate's profile reports migrations.

**N28.** System calls by crate (P29), out of process: the crate's lib appears in `P29-syscalls` by kind. A domain or
application crate's count is 0.

**N29.** File bytes by crate (P30), out of process: the crate's lib appears in `P30-io-bytes`, with separate read
and write bytes. Require 0 for a crate that does no I/O.

**N30.** Kept-store size (P31), run: where the crate keeps records (cache), the `store` cell holds beyond NF and
Asymptote `store-bytes`, `store-files` are seeded.

**N31.** Session counters (P32): compare each key and meaning with build 139's session/measure.rs. UNANSWERED is per
reason, ADMISSION_EPOCH reports reused_binding_entries, and TM_ROUND_COUNTS appears when a round has more than one
request. Exercise both presence and absence. CHECK_SESSION live keeps the count keys and zero legacy clocks. Use the
fifth session-report argument to Linter::instrumented (D6), the images' line reporter and the harness's node event
reporter.

**N32.** Node counters (P33), run: where the crate counts node runs (execute, lint, sdk), `ryo::node_counters` `run`
with `runs`, `nodes` is emitted.

**N33.** Rows in and out (P34), point: where the crate makes rows (an operator run, a stage, a fill), its point's
counts row carries `rows_in`, `rows_out`. With `calls` and the clock's `cpu_ns` these are the old ledger's columns.

**N34.** Outcomes (P35), point: where an answer matters (found or missing, refused or run), each answer is its own
point or an outcome counted at its point (`Instruments::outcome(point, OutcomeName)`, each `OutcomeName` a constant
of the measuring concept's `constants.rs`, referenced at each emission), so its counts appear.

#### Bench and build measures

| ID | Requirement | Verified by |
|---|---|---|
| N35 | Growth | Before: read brief. Build: N/4N outputs and keyed locks. |
| N36 | Micro-bench coverage | Before: read brief. Build: registered target and fixture runs. |
| N37 | Per-rule compile and case times | Before: read brief. Build: bench-verify receipts. |
| N38 | Binary size by image | Before: read brief. Build: linked-image size receipts. |
| N39 | Compile time by unit | Before: read brief. Build: compile-unit timing receipts. |

**N35.** Growth (P36), bench: each bench runs at N and 4N and prints `ns-per-element`, `ns-per-element-4n`,
`growth-percent`, keyed by package, benchmark and measure. Compare timings at N and 4N and their growth against a reference run using the same operations, inputs and workers.
Distinguish an observed timing from a judged regression. The current records and limits are described in
[profiling §9.2](profiling.md#92-where-the-numbers-come-out).

**N36.** Micro-bench (P37), bench: the crate registers `[[bench]]` targets covering every public use case and
service method, through its public `new` (with `instrumentation::Off`) and its own local fixtures only. Map each
method to
its registered target and actual fixture invocation.

**N37.** Per-rule compile and case times (P38), run: where the crate compiles rules (ryoql, plan, programs),
`bench-verify` `compile-ms`, `max-case-ms`, `total-ms` still run.

**N38.** Binary size by crate (P39), out of process: the crate's lib appears in `P39-binary-bytes` of the build
profile of every image that links it.

**N39.** Compile time by crate (P40), out of process: the crate appears in `P40-compile-s` for its actual
compilation unit in the build profile.

#### Measuring tools

| ID | Requirement | Verified by |
|---|---|---|
| N40 | Clock adapter | Before: read brief. Build: clock rows and Off run. |
| N41 | Allocations adapter | Before: read brief. Build: allocation-binary rows. |
| N42 | Counts adapter | Before: read tests.tsv. Build: local recording fixture and counts rows. |
| N43 | Trace adapter | Before: read brief. Build: Chrome trace spans and rows. |
| N44 | Instructions adapter | Before: read brief. Build: Callgrind artifact and rows. |
| N45 | Samples adapter | Before: read brief. Build: perf artifact and rows. |
| N46 | Heap snapshot adapter | Before: read brief. Build: heap-binary rows. |
| N47 | Hardware adapter | Before: read brief. Build: supported/unsupported events. |
| N48 | Run counters adapter | Before: read brief. Build: clock and process receipts. |

**N40.** Tool: clock. The crate's points drive `InstrumentsClockAdapter`. The metered run has a clock row per point.
With `Off`, none.

**N41.** Tool: allocations. The crate's points drive `InstrumentsAllocationsAdapter`. An allocations row per point
in the dedicated ryo-profile-alloc allocations run.

**N42.** The crate's points drive InstrumentsCountsAdapter, with a counts row per entered point. Its tests.tsv
names `<crate>_enters_every_point`, which drives its own services with a local mock of Instruments, observes every
declared point and
checks that each start is stopped.

**N43.** Tool: trace. The crate's points drive `InstrumentsTraceAdapter`. A trace span per point in the metered
run's trace file.

**N44.** Tool: instructions. The crate's points drive `InstrumentsInstructionsAdapter`. In its dedicated
instructions run under Callgrind with collection off, a trace collected at the crate's points holds only them.

**N45.** Tool: samples. The crate's points drive `InstrumentsSamplesAdapter`. A dedicated controlled perf run has
the crate's point markers.

**N46.** Tool: heap. The crate's points drive `InstrumentsHeapSnapshotAdapter`. A heap row (live bytes, blocks) per
entered point in the dedicated ryo-profile-alloc heap run.

**N47.** Tool: hardware. The crate's points drive `InstrumentsHardwareAdapter`. A hardware row per point where the
host supports it, `unsupported` elsewhere.

**N48.** Run counters: ScanClocks, spread's child_cpu, phase readings and worker_cpu are measured only through
InstrumentsRunCountersAdapter. Product and gate mains inject Off. Metered mains inject
factory::on(TraceFile(..)). Check the seven phases in N3 plus bound_proofs and worker_cpu in CHECK_SESSION clocks.
Match all nine to their build-139 sources (worker_cpu comes from child_cpu and feeds the signed admission residual).
Compare phase performance on matched measuring runs separately from the bar gate. The plain image emits neither
clocks nor METER records.

#### Injection, placement and evidence

| ID | Requirement | Verified by |
|---|---|---|
| N49 | Injected instruments | Before: profiling.py static and read. Build: Tastemaker and constructors. |
| N50 | Typed points | Before: profiling.py static and read. Build: Tastemaker and local recording fixture. |
| N51 | Hot loop placement | Before: trace moves. Build: inspect loop and receipt. |
| N52 | Swappable parts | Before: trace moves. Build: inspect injection site and receipt. |
| N53 | Composition sites | Before: read brief. Build: Tastemaker and linked mains. |
| N54 | Zero cost off | Before: read brief. Build: G1 and G4–G6 receipts. |
| N55 | Per-step landing gate | Before: profiling.py static. Build: per-step landing gate. |
| N56 | Profile work order | Before: profiling.py static and check-workorders.py. Build: resolved checks. |
| N57 | Measure imports | Before: D5, check-graph.py and profiling.py static. Build: manifests. |
| N58 | Withdrawn profiling designs | Before: profiling.py static and listing review. |
| N59 | Complete profile evidence | Before: read brief. Build: matrix, raw artifacts and point evidence. |

**N49.** For each service that owns a measurement, its public constructor (or the constructor of its enclosing
adapter or use-case) binds its required instruments at the lifetime of the observation. It takes `I:
instrumentation::Instruments` (form A) or
`E::Instruments` (form B), generic, never `dyn`, never built inside the crate. A `..Service::new` without it is
named under the brief's NOT MEASURED AT A POINT with its applicable scope. Pure operations take only their inputs.

**N50.** Typed points: for a crate with measured points, the listing has the crate's `<Crate>Point` enum (types.rs)
and its `From<<Crate>Point> for PointName`. The brief's POINTS line names each with its stable name. No `PointName(`
outside types.rs. An edge's `<Crate>Point` is private (`pub(crate)`), named on its brief's POINTS line, not on its
listing.

**N51.** No point inside a per-cell, per-row, per-element or per-token loop. The brief's NOT MEASURED AT A POINT
line names each such place, one per line, measured out of process instead. Cite moved source range, crossing and
destination. Inspect the actual loop and attach its receipt after the move. The measuring implementation has no
points of its own.

**N52.** Every part worth swapping on its own is injected through `new`, generic (the brief's SWAPPABLE PARTS line,
from the crate's `spec.md` section 9). A private part is per cell, per row, per element or per token and says so on
one line. Trace the source, crossing and destination of each private part. Inspect the built call and injection site
and attach the receipt.

**N53.** Only composition roots select tools. No engine crate names ryo_profile, profile_tools or a real tool, or
calls a clock, allocator counter, tracing span or profiler directly. Default product and unmetered gate compositions construct
observing services with Off. Profile compositions bind the recorder at the same construction sites. Follow the
dedicated profiler processes, metered image mains and SDK user's Linter::instrumented in
N40–N48. Apply instruments-composed-at-edge and no-local-timing. Verify the injected report, all enabled tools and
the Off path.

**N54.** The product and every gate image compose Off, including run counters, and emit no METER on gate
stderr. Apply G1 and every requirement of gate-nocopy.md G4–G6 as written. Inspect readable release symbol tables
for all listed images and patterns, with the planted profiler control. Separately verify manifest, source, normal
dependency tree, features, build and installed binaries. Installing idiomatic-sh-ryo builds and installs only ryo
and compiles no profiling tool crate. The standalone tools/profiler package supplies ryo-profile and
ryo-profile-alloc (D5).

**N55.** Each per-step point (a kernel run, about 1 µs) has the brief's landing-gate line "+0.2% instructions or
less against build 139 on fastapi and dagster, with Off".

**N56.** The work order states it: brief.md has its `PROFILE` item with TAKES INSTRUMENTS, POINTS, NOT MEASURED AT A
POINT, SWAPPABLE PARTS, OWNS, BENCH and its DONE WHEN commands, each with its expected result and executor resolved
as in I1/I4.

**N57.** IMPORTS: every non-language crate that takes `Instruments` names `instrumentation` in its sheet's IMPORTS line and
its brief's MAY IMPORT. A language reaches it through `ryo_language`'s re-export (`ryo_language::Instruments`), so
its IMPORTS line and MAY IMPORT set are both exactly `language` (D5 import comparison).

**N58.** No profiling code of other designs: no `Profile` ledger, `LedgerLines`, `LintRound`,
`#[metered]`/`#[unmetered]`, `Meter` port, `Timed<..>` wrapper or Env `Profile` slot on any listing.

**N59.** Each applicable per-crate measure appears for the intended target and library. Follow section 7 in order.
Fail on missing input, wrong kind, unit, target or library, missing component or key, empty required artifact,
duplicate tool row, NONZERO or any other diagnostic. Check raw receipts even when the matrix precheck exits 0.

### Evidence behind earlier QA records

The identifiers below are used in earlier review rounds.

**QA1.** **Ownership and scope.** Records carry data. Keep caller-specific policy at the caller, and shared traits limited to operations real consumers need. Compare required capabilities and dependency direction for product, project tools and independent tools. Cite the real caller and implementation. Compile the external fit on the signed API and show an excluded capability is unavailable where that restriction matters.

**QA2.** **Construction and lifetime.** Composition interprets configuration and binds required collaborators at construction for their actual lifetime (worker, job or sample). Pure operations take their algorithm inputs. Avoid per-call kits, switches and global lookups. Trace construction through a real call. Test the same operation with Off and a recorder, and check cache reuse, worker identity or independent samples where applicable.

**QA3.** **Requiredness and information.** Make required data mandatory. Model distinct domain states and failures explicitly. An optional external value is appropriate when absence has a specific meaning. Preserve meaningful zero, empty and missing results across decoding. Name the caller that distinguishes the states. Exercise valid empty/zero, absent, invalid and present inputs as applicable; show any existing sentinel has a proven contract.

**QA4.** **Layout, signatures and docs.** Use the closed roles in the applicable domain or nu-hex spec. Put domain concepts in directories and design primitives in files. Add a new role to the spec first. Keep public signatures, fits, module order, work orders and caller-facing docs synchronized. Verify the prescribed first tree, destinations, signed API and positive Tastemaker controls. Each `#[must_use]` message explains the consequence of discarding the result; each ignored test has a specific nonblank reason.

**QA5.** **Package-local proof.** Test through native Cargo targets. Follow the spec’s source-role to suite mapping, ReplayCase implementation and naming rules. Exercise the real code in isolation with immutable, versioned corpus inputs and independent expected answers. Reconcile declared and actually executed tests, including skips. Record corpus provenance/digests, the exact single-case invocation, output and an oracle mismatch that fails. For externally shared tools use an independent client and product-neutral inputs.

**QA6.** **Cost and observation.** Inject the chosen instrument throughout the program by constructing the observing services with it. Attribute points and named units at the operation that owns them. Test Off cost, hot-path allocations and scaling at realistic sizes against the approved budgets. Prove ordering with representative inputs and allocation promises with a counting control. Record the measured configuration, baseline, units, thresholds, sample scope and noise. Attach the real package replay and the linked program’s observations at its join. Use the [approved target table](BUILD.md#2-success-criteria); distinguish CPU, heap and other tool scopes.

**QA7.** **Landing order and gates.** Run the package’s all-target build, strict lint, tests, signed API and real replays, then check already migrated consumers. Use the approved project Asymptote declarations and direct Cargo commands. Run the declared local group on each commit and full applicable gates before stacking. Inventory local scripts in the existing tracker and obtain explicit owner approval for every new Asymptote registration. Cite revision, commands, exit statuses, changed consumers and the current linked-program join. Record stateless command failures directly. Tightening a verified ratchet is allowed; accepting findings or loosening a baseline requires explicit owner authorization.

**QA8.** **Review and closure.** Obtain independent review on the actual diff. Every finding needs a disposition, including valid observations confined to a later build or join. Preserve historical decisions and their evidence. Link the comment, decision and affected check ID. For a correction, link the fix, failing control and passing rerun. For rejected or superseded proposals, cite the deciding rationale or replacement; for deferred work, record owner, gate and open bead.

## 7. Behaviour

### Before the build

From the contracts folder, check A1 against the expected folders. The inventory reports each absent listing or
required section and exits nonzero on any mismatch.

```sh
python3 - <<'PY'
from pathlib import Path
import re

layers = {
    "domain": "table tree symbols relations operators ryoql plan programs",
    "application": "screen execute project",
    "outbound": "language store cache corpus scheduler profile",
    "inbound": "lint validate",
    "edges": "sdk cli",
}
folders = [Path(layer, name) for layer, names in layers.items() for name in names.split()]
folders.extend(map(Path, ("languages", "benchmarks")))
errors = []
for folder in folders:
    path = folder / "api.txt"
    if not path.is_file():
        errors.append(f"{path}: missing listing")
        continue
    lines = path.read_text().splitlines()
    if folder.name == "benchmarks":
        expected = ["# Benchmark process and tool contracts", "# tools/profile_tools", "# lint_images"]
        for heading in expected:
            if heading not in lines:
                errors.append(f"{path}: missing {heading}")
    else:
        expected = ["USE CASES", "PORTS", "FACTORIES", "NO LONGER PUBLIC"]
        pattern = r"^# (USE CASES|PORTS|FACTORIES|NO LONGER PUBLIC)(?:$| \()"
        found = [m[1] for line in lines if (m := re.match(pattern, line))]
        if found != expected:
            errors.append(f"{path}: expected {expected}, found {found}")
if errors:
    raise SystemExit("\n".join(errors))
print(f"{len(folders)} listings checked")
PY
```

Expected: exit 0 and `24 listings checked`. Read each product section for items outside its scope and the process
listing against the benchmark sheet's consumers and owning packages. Read the declared consumers and match the
process contracts to their callers.

For I5, K3 and K4 use BUILD.md step 3.3 and checks/stub-workspace.py's locked procedure. Generate the workspace from
the reviewed listings and build 139's crates/ryo/Cargo.lock. In a fresh target directory compile every generated
package and the composition probe offline with all targets, all features and warnings denied. Include all nine
language stubs and inspect the copied fit probes. For benchmarks, follow benchmarks/brief.md's stub procedure.
Register benchmark-consumer using benchmarks/probe-workspace.py and compile its copy of benchmarks/tests/fit.rs.
Record the input revision, package list and clean compiler result. Fix a broken contract in the sheets. A build of a
stub does not exercise an implementation.

```gherkin
Feature: the review checklist

  Scenario: a scripted check passes
    Given all expected listings contain neither Option nor bare primitives in public signatures or fields
    When python3 checks/check-plain.py runs from the contracts folder
    Then it exits 0 without diagnostics
    And the reviewer marks B1 and B2 PASS

  Scenario: a scripted check fails
    Given a crate's use case method takes "&mut S" where S: Tables
    When python3 checks/check-di.py runs from the contracts folder
    Then it reports the line and exits 1
    And the reviewer marks C2 FAIL, citing it

  Scenario: a read check
    Given a crate's "Owns" line reads "the tables and the tree"
    When the reviewer reads it
    Then H1 is FAIL, since "Owns" must be one thing without "and"
```

### At the joined build

From the assembled product checkout use the installed benchmark-collector and images from benchmarks/brief.md
Integrator I14. Keep its shell variable `image_dir` (the directory containing the plain and metered images).
Start with fresh output directories. Produce the profiles before running the matrix precheck:

```sh
# Contract and verifier sources for this build.
C=/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts
benchmark-collector profile crate:ryo_table --by-crate --observers all --out /tmp/ryo_table-profile
# Exit 0, /tmp/ryo_table-profile/by-crate.json and raw bench observer files.
benchmark-collector profile image:vec fastapi --by-crate --observers all --out /tmp/vec-profile
# Exit 0, /tmp/vec-profile/by-crate.json and raw workload observer files.
benchmark-collector build-profile --out /tmp/build-profile
# Exit 0, build-only P39-binary-bytes and P40-compile-s in /tmp/build-profile/by-crate.json.
python3 "$C/benchmarks/verify.py" matrix /tmp/ryo_table-profile /tmp/build-profile ryo_table
# Exit 0, no diagnostics.
python3 "$C/benchmarks/verify.py" matrix /tmp/vec-profile /tmp/build-profile ryo_table
# Exit 0, no diagnostics.
benchmark-collector profile image:vec_metered fastapi --by-crate --observers native --out /tmp/vec-metered
# Exit 0, /tmp/vec-metered/meter.txt contains the measured kit's records.
python3 "$C/benchmarks/verify.py" meter /tmp/vec-metered
# Exit 0, no diagnostics.
python3 "$C/benchmarks/verify.py" clocks "$image_dir" .
# Exit 0, matching answers, live records in both images and diagnostic readings only in the metered image.
```

For each applicable library repeat the bench and matrix checks using its library name and distinct output path.
Repeat the workload capture for vec on dagster, vec_ts on hono, vec_rust on ripgrep, root replay and each applicable
zero-file request from the benchmark work order. Read the original, separate profile files and their raw artifacts.
For N6–N47, a point row means one row per entered point
for the given emitting tool and library. The local recording fixture covers the complete declared point inventory:

- Match each exact kind, target, library, unit and required component to profiling.md sections 8.2–8.3. Require
  positive attributed P6 samples. Check live per-thread CPU over wall, faults, switches, migrations,
  per-kind syscall counts and separate read/write bytes. Verify PMU support and derived IPC. For P39 match every
  linked image
  and its symbol sizes. For P40 match the actual Cargo compilation unit and its duration.
- Reconcile each entered point and emitting library with the local recording fixture and actual workload. Require
  exactly one
  row per applicable (library, entered point, tool) in its capture, all typed keys and each applicable outcome from
  outbound/profile/spec.md section 5. The combined kit emits hardware, trace, counts, run_counters and clock. Check
  allocations and heap in their separate ryo-profile-alloc runs, instructions under controlled Callgrind and samples
  under controlled perf. Inspect paired Chrome events, the collected Callgrind region and perf point evidence.
  Check the contract's unsupported fields for unavailable hardware or observer control. Exercise Off on the same
  request, check for zero tool rows and equal answers. The matrix and meter prechecks alone cannot establish coverage.
- Read both store lock seeds and the keyed performance locks against actual N and 4N outputs and benchmark names.
  Compare phase readings and session records separately from the gate's judged bar cells.

After the integrator has collected the gate window for the joined revision (arms b139 and new) and its nf139
self-window, use the exact gate tag used for collection. For a window tagged with the nine-digit joined revision:

```sh
# Evidence scripts for the window and the tag used when collecting its two arms.
G=/workspaces/ryo-poc-evidence/next/build/tm-int/scripts
gate_tag="gate$(git rev-parse --short=9 HEAD)"
python3 -IB "$G/gate-compare.py" "$gate_tag" nf139
# Exit 0: all judged cells pass. Exit 1: failed or missing evidence. Exit 2: no verdict, rerun the window.
```

## 8. Performance

Section 6.F and 6.N hold each crate to the performance rules; the gate itself is in `gate-outcome.md` and
`gate-nocopy.md`.

## 9. Dependency injection and measurement

Sections 6.C (injection) and 6.N (measurement) hold each crate to PATTERN.md sections 7 and 9.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | A2 method count | Several methods, each tested by its implementing crate | Accepted | DECISIONS.md |
| 2 | C2 store getter | The buffers do the store's work | Accepted | "that should be DI'd in" |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| None. | | |
