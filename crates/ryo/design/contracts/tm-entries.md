# Tastemaker entries: Technical Requirements

## 0. Beads

Prep owns the Ryo placements and lock (.5.1). Benchmarks owns the root benchmark placements (.5.25).
The steward owns changes to shared definitions and the proof for each new version (.4.179.3).

## 1. Purpose

Tastemaker places the product and its tools from two complete manifests. Both are under [tm-assets](tm-assets).
Install the selected releases at their matching repository paths. Each entry uses paths relative to its manifest.

## 2. Scope

There are 24 review folders. The grouped languages contract covers nine packages. The benchmark contract covers
several packages and standalone workspaces. The inventory below assigns the structural spec.

| Review folders | Packages or package roots | Structural spec |
|---|---|---|
| Nine domain | measure, table, tree, symbols, relations, operators, ryoql, plan, programs | domain |
| Three application | screen, execute, cross_file (project) | nu-hex |
| Six outbound | language, store, cache, corpus, scheduler, profile | nu-hex |
| Two inbound | lint, validate | nu-hex |
| Two edges | idiomatic-sh-ryo-sdk, idiomatic-sh-ryo | sdk, cli respectively |
| Languages | css, go, html, json, markdown, python, rust, toml, typescript | language |
| Benchmarks | harness, contracts, observer library, images, three linter integrations | sections 5.5 and 9c |

## 3. Definitions

An entry places a spec, template or rule. A package dependency makes its definitions available to a workspace.
An internal-package allowlist checks a Cargo dependency's resolved package identity, including a renamed binding.
A lock records the definition releases. Workspace entries use package/name. A spec may pin a nested release.

## 4. Context

The source for package identities is each active sheet's IMPORTS and its brief's manifest. The source for interface
shape is its live api.txt up to NO LONGER PUBLIC. PATTERN.md section 6.4 assigns the namespace specs.

## 5. Contract

### 5.4 Workspace and variables

The [root manifest](tm-assets/tastemaker.toml) imports idiomatic.arch, idiomatic.benchmarks and idiomatic.ryo.
The [Ryo manifest](tm-assets/crates/ryo/tastemaker.toml) imports idiomatic.arch and idiomatic.ryo.
Each owns the internal-packages variable consumed by its allowlists. Ryo also supplies domain-libraries,
domain-packages and confined-derived-names. Land both manifests after installing the definitions.

Prep resolves service-takes-instruments, instruments-composed-at-edge and no-normal-dependencies from the
versioned idiomatic.ryo rules. Require clean placements and planted failures, including each normal dependency
declaration (renamed, workspace-inherited and target-specific) and a dev-only control for measure.

### 5.5 Package placements

Each Ryo package has an identity allowlist. The language spec owns each provider's Cargo.toml, README, crate root
and case harness. Provider-package 0.1.1 retains the closed crate layout, package rules, integration tests and benches.
Cargo-workspace 0.13.1 includes the crate and language placements in the member list.
Table takes its injected kit from measure for bulk index construction. Relations imports table and tree.
Operators imports relations, table, tree,
symbols and measure. Plan imports tree as well as table, symbols, relations, operators, ryoql and measure.
Tree has four public concepts: tree_read, tree_text, tree_write and locate; numbering is private.
The SDK's reexports parameter contains one resource, path and as table for each live pub use in
edges/sdk/api.txt above NO LONGER PUBLIC.
The shared Rust spec takes test-contracts as path tables, cli as the CLI directory and apart as the language directory.
Row 125 requires ryo::linter::LanguageConnection and ryo::linter::cache::KeptRun. Its cache contracts name
off, memory, at, memory_with and at_with in ryo::linter::cache.

### 5.6 Build 139 placement crosswalk

Numbers identify rows in the pinned Ryo manifest. Section 5.4 links the manifests containing the parameters and paths.

| Source | Entry and destination |
|---|---|
| 11, 33, 40–41, 60 | Workspace-wide test layout, BDD, fixtures and interface checks |
| 12–15, 18–32 | Package allowlists at each new Cargo.toml, including the tools at the repository root |
| 16–17 | The execution seam packages are retired. The SDK spec places the exported resource surface. |
| 35–36 | crate-layers and edges-apart under crates; measure is the domain leaf |
| 37–38 | Distribution wiring at the CLI manifest and distribution proof; extension-point-ports at crates/languages |
| 42–45 | Default methods, feature gates and language leaks over the new namespaces |
| 59, 61–62, 68 | Provider collections, item contracts and fixtures, and the provider's absence citation |
| 63 | derived-view-acquisition on lint, including src/inbound/use_cases/lint/use_case.rs |
| 64 | derived-view-acquisition on execute and operators, including scan/use_case.rs and run/service.rs |
| 65 | runtime-authority on execute, operators and programs, for private PreparedProgram and BoundPrograms records |
| 66 | program-implementation-boundary on lint, programs and execute, including programs/src/load/service.rs |
| 67 | compiler-ui at outbound language's tests/compile_fail.rs; the SDK's former UI runner moves there |
| 69–74 | Operators, facts, fixture witness, catalog, grammar and relation column rules at the named owners |
| 77–83, 88–103 | Product metadata, release files, CLI build script, language UI, lint allocation, SDK public API |
| 84–87 | SDK UI files join outbound language's existing UI entries |
| 105–124, 178–183, 188–191 | Package and namespace entries of section 2, lint pipeline and benchmark harness |
| 125, 176 | Product-wide Rust and project specs, with the new CLI and language roots |
| 185–187 | Provider imports, language spec and the product's distribution directory |

### 5.7 Releases and installation order

1. Start from the prep checkout with build 139 and main as specified in builds/1-prep-branch.txt.
2. Install only the releases selected in the two locks. Shared releases are under tastemaker. Ryo releases are
   under crates/ryo/tastemaker. Preserve occupied versions, including the two originals on main.
   The combined project and Rust releases are 0.3.7 and 0.1.19.
3. Install both manifests. Resolve both locks with the pinned tm and inspect the selected releases before checking.
4. Require every new release's scenarios, all placement controls and both closed-manifest checks. Section 11 records
   outstanding proof. A check on an unplaced file cannot establish coverage.

### 5.8 Domain and injection

#### 5a. Domain spec

Domain 0.1.3 places the crate's concepts, forbids hex folders and restricts internal imports to domain packages.

#### 5b. Concept layout

Concept 0.2.4 checks domain contracts and local implementations independently. An implementing
concept names the defining crate and interface. kind-suffix and interface-shape distinguish the interface from handles.

Measure implements InstrumentsOff locally. A provider tests its own implementation. Domain concepts can keep a
private suite for their own crate, including tree, operators, ryoql, plan and programs.

#### 5c. Static domain interfaces

Readers and operators are generic. The caller lends TableFill once per relation and calls take and column per column.
ProjectEngine::project receives one borrowed RowWriter per project read and emits rows through it.
Use the generic sink for ProjectUseCase::file_rows and concrete ProjectFileRows for ProjectEngine::file_rows
(outbound/language decision 6 and ruling W4). A per-file or per-cell dynamic reader fails the rule.

#### 5d. Environments and constructors

The six use-case environments are ScanEnv, PrepareScreensEnv, CrossFileEnv, ProjectPopulationEnv, LintEnv and
ValidateEnv. The six service environments are LoadEnv, BindEnv, LowerEnv, SyntaxEnv, CheckEnv and ScreeningPassEnv.
Place each beside the struct it parameterizes.
ScanUseCaseImpl takes E bounded by ScanEnv. Its constructor receives ScreeningPass, Run, Stores, Bind, PrepareScreens,
Locate, Catalog, Terms, Openers and Instruments in that order. Openers opens the claimed languages for each worker.
Execute decision 9 retains generic dispatch at this crossing.
LintUseCaseImpl::new takes LintPorts<E>. RowsUseCase::rows takes &self and RunRequest and returns
Result<RunReport, RunError>. A use case owns a caller's operation, which can take several related methods.
V42 and the lint environment use the shared use-case 0.1.5 rule use-case-ports. Its environment-parameter scenario
passes a use case with an environment bound. Its generic-port and generic-in-arc scenarios refuse an ordinary port
stored as a generic field. Release validation includes all three. Check the built Scan and Lint use cases under
their own nu-hex placements at integration.

### 5.9 Hot data stays in the store

Tables::Reader and ScreenFile::Reader implement TableRead and Copy. ColumnRead requires Copy. PlanInputs answers
store table handles through facts, frontier, hosted, supplied and observation. FileBuffers::read borrows the handle
through its injected store and lends the reader for the operation. Inline arrays of Copy cells can themselves be Copy.

#### 6a. Copy and feature scope

The copy rule includes source, tests, fixtures and benches. Table defines the cell contract and store owns its layout.
Every other crate compares through the lent reader or writes expected rows through the sink.

#### 6b. Copy checks

no-cell-copies checks owned cell containers and copies from lent views. The table, store and consuming crates'
crossing tests count actual reads and owned cells. gate-nocopy.md prices the built implementations.

#### 6c. Cargo features

No crate declares a `fixtures` feature or any other Cargo feature for test support. Unit tests keep helpers
under `#[cfg(test)]`. Integration tests, benches and compile probes own the support and inputs they need.
No-fixtures-feature rejects a local declaration, even when unused. Foreign-fixtures checks dependency features
and forwarding, including dev dependencies, renamed dependencies and weak forwarding through a workspace binding.

#### Domain package placement

For each domain build, compare every path with the crate's first-tree inventory
under [closed domain package inventory](PATTERN.md#closed-domain-package-inventory).
Select the current domain role placement and record the exact resolved version.
Add the package's listed collection and unit-test group placements where needed.
Model package roots, test and bench wiring, native harnesses and manifest-declared case
payloads before checking for extra files or directories. This is a build requirement.
The [baseline placement matrix](PATTERN.md#closed-domain-package-inventory) identifies
the seven packages that still select the legacy domain placement before their build PRs.

#### Domain test placement

The domain placement derives required contract and allocation suites from the owning package's specified
proofs. Resolve each applicable contract or budget to its subject, suite kind and named cases as part of the
work order. Apply the crate's old-to-new path crosswalk to the inventory first, deriving the Cargo target,
subject module and exact test name. Preserve the identity from the owning native harness for UI and BDD.
A domain service's presence alone requires its component replay under §5.13 10e below.
Its test-suite obligations depend on what the domain promises.

| Placement check | Refusal plant |
|---|---|
| The applicable Cargo target is `tests/contracts.rs` or `tests/allocations.rs`. It wires the matching `tests/suites/<subject>/contract.rs` or `allocations.rs` file. | Remove a required module declaration while leaving its source file in place. |
| Suites use ordinary Rust tests. Shared support is confined to the port's `fake.rs` or `recorder.rs`, or the concept's `builder.rs`, under `tests/support/`. | Place a shared helper outside a declared role. |
| A file-backed case has `tests/fixtures/<subject>/<case>/case.toml` with provenance, relative file paths, roles and digests. Resolve each declared payload within that case. | Remove an expected file, change its bytes or leave a payload unlisted. |

CI takes its expected suite and case identities from the package contract and test inventory, then runs the
applicable Cargo targets. Compare this independent inventory with the tests that actually executed and
passed. A missing module, an ignored case or a filter that selects zero tests must fail that proof.
Run allocator cases with the process isolation or serialization defined in the
[domain test suites](PATTERN.md#domain-test-suites). Preserve native UI and BDD runners and their outcomes.
These domain test checks are separate from the three replay checks.

#### 6d. Self-contained crates and minimal public surface

No crate exports test code or consumes another crate’s test code or test inputs. Each crate’s tests and probes cover
only itself. An implementer exercises its own implementation and mocks foreign interfaces locally.
Each `fit.rs` checks that its own crate’s listing composes with those mocks.

The section 2 inventory uses the following checks. This includes all nine language providers
and the benchmark libraries. Production call sites establish external uses. Each placement uses its
member's manifest, Rust source and tests.

| Checklist | Tastemaker selection |
|---|---|
| H3(a) | internal-package-allowlist 0.3.0 and required-imports 0.1.0 compare Cargo identities with IMPORTS. |
| H3(b) | foreign-fixtures 0.3.0 rejects test-only feature declarations and dependencies enabling them. |
| H3(c) | contract-fixture-surface and contract-case-functions 0.2.0 refuse exported test code. |
| H3(d) | local-test-doubles 0.1.0 checks fixture references and concrete types supplied for foreign traits. |
| H3(e) | contract-runner 0.2.0 refuses foreign suites, including for a package that implements the trait. |
| H4 | minimal-surface 0.1.0 follows public signatures from external production uses. |

From the contracts folder, run the checklist against the generated members and the benchmark consumer:

```sh
python3 -B checks/checklist-workspace.py
```

Expect exit 0 when all selected rules pass. Exit 1 reports the source and rule for each finding.
The runner checks dependency declarations against each sheet. Rustdoc supplies exported declarations and signature
types. Rust-analyzer supplies resolved references. Rustc supplies bounds and concrete test-call arguments.
The test ledger identifies foreign case references when the listings omit the test bodies.

At build time, set `PRODUCT_ROOT` to the assembled checkout. From the contracts folder run:

```sh
python3 -B checks/checklist-workspace.py --sources "${PRODUCT_ROOT:?set PRODUCT_ROOT to the assembled checkout}"
```

Expect exit 0 when the same rules pass on the actual manifests, Rust source and tests.
A test target that the compiler cannot type produces a coverage finding.

### 5.10 Package proof

From the contracts directory, prepare a fresh offline workspace:

```sh
work=$(mktemp -d)/workspace
python3 tm-assets/proof/prepare.py "$work"
```

Expect exit 0 and a stub-workspace summary. The setup copies pinned packages and the replay roles, then generates the
current interfaces and places the stubs in their package directories. In the same shell run:

```sh
snapshot="$(dirname "$work")/snapshot"
python3 tm-assets/proof/check-packages.py "$work" "$snapshot"
```

Expect exit 0. The root and Ryo summaries each report zero failing releases in the selected inventory.
The input tree retains every version. The isolated snapshot omits versions the two locks do not select.
To exercise the named placements on that snapshot, run:

```sh
python3 tm-assets/proof/plant-language.py "$snapshot"
python3 tm-assets/proof/plant-placements.py "$snapshot"
python3 tm-assets/proof/plant-measure.py "$snapshot"
```

Expect exit 0 from each script. The first prints one finding for the engine language plant and zero for its controls.
The placement script reports each forbidden dependency, clock, Rayon use, copy or fixtures declaration, then zero
after removal. The measure script reports both target-specific aliases and zero after restoring the manifest.

### 5.11 Reading the receipts

The 220 held, zero failed receipt in tm-assets/proof/validate.txt covers the shared package only.
The 245 held, two failed receipt lacked replay roles. The archived open-manifest stub and plant receipts name their
own inputs. Only results from the two section 5.4 manifests count for landing.

### 5.12 Package-specific checks

#### 9a. Program ownership

Derived-view-acquisition 0.3.1 confines FileInputs and FileResources to execute's domain/scanning.
Runtime-authority 0.3.1 checks the paths and private fields of BoundPrograms and PreparedProgram.
Program-implementation-boundary 0.5.1 checks consumers of the load and bind implementations in the programs crate.

Each compatible load retains its split rule plans. Before spreading workers the owner merges the selected bindings
and prepares one graph per call, compatible load and language target. Each worker reads the shared result.
Matcher-free selects, kernel recipes, static file tests and compiled literal patterns are shared. Regex selects,
constant tables and the remaining operators decision 12 records bind on first ask per worker. A failed preparation
is retried for each file that reaches that node. See upgrades.md section 4.

#### 9b. Languages

Language 0.5.3 uses private test support in each provider. The provider code reaches ryo_language. Python declares
indent-region and Rust declares mention through WalkUseCase::named_declarations.
Fillers::named writes the seven or five columns respectively through the sink.
The other seven declare neither. Check each owner's named fill and its frozen key against languages/sheet.md section 5L.

#### 9c. Benchmarks and tools

The root owns tools/benchmark, tools/benchmark_contracts, tools/profile_tools and tools/profiler. The Ryo workspace
owns benchmarks/lint_images and the three language linter benches. Benchmark-linter 0.2.6 places composition/profile.rs.
The profiler package is unpublished. Its two binaries are ryo-profile and ryo-profile-alloc. Its permitted internal
dependencies are the CLI library, profile, measure, language and scheduler.
The product CLI normal dependency allowlist excludes profile. Its package builds only ryo.
Require gate-nocopy.md G6 to prove the installed file set and normal dependency closure.

#### 9d. Rule placement

Lint lowers each rule. Only an eligible lowering refusal uses the injected diagnostic port for the full check.
no-path-to checks references in every included role. The scheduler owns pool construction. Rust’s private
JobSchedulingPort Rayon adapter may schedule on the caller’s pool. Creating a pool there is forbidden.
The SDK rule refuses process-global state and allocator selection. The language-name rule includes engine tests and
fixtures. The language allocation target owns AllocatingLanguage and its engines in tests/allocating/mod.rs.
The languages' own implementations and legitimate edge wiring sit outside the engine.

#### 9e. Path globs

Lint owns the path_globs port, schemas and factory. Corpus supplies files. The nu-hex-lint entry lists path_globs.

### 5.13 Measurement

#### 10a. Measure

Domain-measure selects instruments in contracts and local-contracts. Concept 0.2.4 requires its local service and
service test. Private cases exercise only measure. Each consumer owns its own test cases and doubles.
Measure-is-pure selects no-normal-dependencies 0.1.1. It reports each normal declaration at the binding span.
Measure supplies Instruments and InstrumentsOff. Consumers keep their recording doubles in their own tests.

#### 10b. Injection and composition

Classify constructors by the measured crossings listed in the sheets and their TAKES INSTRUMENTS inventory.
The service rule receives the classified source files, including environment constructors taking E::Instruments.
Check that measured children receive the inherited kit. A domain free function takes it for a bulk operation.
Pure per-element services have no measurement constructor. Source and type-bound review covers the injected factories.
No engine role reads a local clock. No-local-timing includes adapters, tests, fixtures and edge compositions.

#### 10c. Image controls

The SDK default, ryo and the three plain image mains compose Off. Their required clock keys read zero.
The three metered mains compose ryo_profile::outbound::instruments::factory::on(TraceFile) in the lint image package.
The real phase readings come from the metered kit. Compare default and metered process output at the profiling gate.

#### 10d. Profile

Profile is an outbound library, published separately, with distribution = "absent" in the crate spec.
The library-only condition recognizes a public outbound root with no inbound module. The port places tools.rs,
tools/<tool>.rs and tools/<tool>/service.rs beside adapters. The FIFO belongs to instruments/tools/samples/service.rs.
G6 and the metered process test belong to the build.

#### 10e. Component replays

Apply the Ryo replay placement to domain and nu-hex packages. Use the component and implementation file
roles supplied by their architecture placements, including private implementations. The prefix of a case
type and the names of operations come from the owning crate.

| Covered implementation in the package | Required path in the same package |
|---|---|
| Domain service in `src/<concept>/service.rs` | `benches/suites/<concept>.rs` |
| Nu-hex inbound use case in `src/inbound/use_cases/<name>/use_case.rs` | `benches/inbound/use_cases/<name>.rs` |
| Nu-hex application service in `src/application/<name>/service.rs` | `benches/application/<name>.rs` |
| Nu-hex domain service in `src/domain/<concept>/service.rs` | `benches/domain/<concept>.rs` |
| Nu-hex concrete adapter in `src/outbound/<port>/adapters/<adapter>/adapter.rs` | For a port with one adapter use `benches/outbound/<port>.rs`. For multiple adapters use `benches/outbound/<port>/<adapter>.rs` per implementation. |

The replay placement has three checks.

1. Each covered source file has its corresponding bench file.
2. Each corresponding bench file contains at least one implementation of the shared `ReplayCase` trait.
3. Every type implementing that trait in the corresponding file has a name ending in `Replay`.

Run each refusal independently against a passing fixture in each placement. Remove a required bench file,
remove its trait implementation while keeping the file, then rename a valid implementing type to drop the suffix.
Require a finding at the affected component each time and a clean result after restoration. A bench file may
contain several implementations. Schemas, port declarations and the Cargo runner are outside the source-role mapping.

Production kit injection and forwarding use the separate measurement rules in §5.13 10b–10c. The
[shared runner](profiling.md#replaycase-and-the-shared-runner) and CI exercise and verify the implementations.

### 5.14 Rules that reach Ryo

The root and Ryo lock inventories identify the selected rules and nested specs. Validate their positive and
negative scenarios. Then check placement on the actual paths; a passing rule scenario alone proves no placement.

### 5.15 Violation audit

Rows below track the listing changes. Their implementation gate is the selected spec and its scenarios over the
built crate. Zero means no numbered violation was assigned to that folder. Each listed design must pass a general
versioned rule with positive and negative scenarios. A design decision grants no suppression.

| Review folder | Finding IDs | Listing disposition |
|---|---|---|
| domain/measure | · | `domain-measure` places `idiomatic.arch/domain@0.2.0` on the measure package. The instruments concept has no collections. |
| domain/table | V10, V55, V60 | `domain-table` places `idiomatic.arch/domain@0.2.0` on `crates/domain/idiomatic-sh-ryo-table`, with `collections = []` and the workspace package lists. Its `table`, `row_key`, `row_lookup` and `store_factory` directories group files by role. The package also selects the local `domain-benchmarks` spec. Implement the three component replay checks in §5.13 10e for each service role, with its fixture-backed replay in `benches/suites/<concept>.rs`. |
| domain/tree | V61, V84 | Corrected listing |
| domain/symbols | V9, V22, V28, V39, V40, V53, V54, V83 | Corrected listing |
| domain/relations | V7 | Corrected listing |
| domain/operators | V4, V18, V29, V34, V35, V62, V80 | Corrected listing |
| domain/ryoql | V8, V21, V37, V38, V68, V74, V82 | Corrected listing |
| domain/plan | V5, V19, V36, V44, V73, V76 | Corrected listing |
| domain/programs | V6, V20, V45, V81 | Corrected listing |
| application/screen | V3, V17, V33, V52, V58, V79 | Corrected listing |
| application/execute | V1, V15, V31, V56, V57, V77, V42 | Form B, section 5d |
| application/project | V2, V16, V32, V43, V78 | Corrected listing |
| outbound/language | V14, V27, V30, V59, V70, V71, V86 | Corrected listing |
| outbound/store | V66, V87 | Corrected listing |
| outbound/cache | V12, V85 | Corrected listing |
| outbound/corpus | V13, V26, V41, V63, V64, V75 | Corrected listing |
| outbound/scheduler | V65 | Corrected listing |
| inbound/lint | V24, V50 | Form B, section 5d |
| inbound/validate | V25, V51 | Corrected listing |
| edges/sdk | V69, V88 | Corrected listing |
| languages | V89, V90, V91, V92 | Corrected listing |
| domain/measure | 0 | Pure measurement contract, section 10a |
| outbound/profile | 0 | Outbound-only layout, section 10d |
| edges/cli | 0 | Dedicated CLI templates, section 5.5 |
| benchmarks | 0 | Tool and image placements, section 9c |

V67 covers factory re-exports in scheduler, cache, lint and ryoql. Factories use the port's factory module.
V11, V23, V46–49 and V72 belonged to the dropped describe crate. Its product paths and placements are retired.

## 6. Requirements

Every package needs its namespace placement, identity allowlist and applicable rules. Every new release must validate
and every changed placement must pass a clean and planted check. No baseline, ignored finding or excused path may
substitute for a passing rule. Each public field and signature uses named types.

From the contracts root run:

```sh
python3 checks/check-plain.py .
```

Expect exit 0, empty stdout and stderr `check-plain: 0 lines with a bare primitive or an Option`.

## 7. Behaviour

A copied cell in an engine fixture is a finding. Declaring a fixtures feature is a finding.
An engine test naming a language is a finding. Repeat each plant with the offending declaration removed.

## 8. Performance

Fastapi must record 412 requirement bindings at every worker count, including one and six shards.
The real Root check must stay at or below
35,393,101,848 Ir, preserving the 7.3% gain over the 38,181,567,215 Ir pre-join control. Price Root itself.
The six replay cells must meet the replay gate and preserve their receipts. See upgrades.md and gate-outcome.md.

## 9. Dependency injection and measurement

Use the constructor inventory and composition checks in section 5.13. The SDK's instrumented constructor keeps the
session report argument. Plain and metered callers traverse the same services with the adapters each edge hands in.

## 10. Decisions

The owner accepted the domain spec for logic-only crates. The owner's rules on D2, D5 and D7 govern the named
relations, profiler package and prepared set described here.

## 11. Open items and not checked

The integration gate requires both resolved manifests, all new releases and their placement controls to pass.
CLI 0.14.3 passes RootPath, WorkerCount, CommandLine and the result of ryo_measure::instruments::service::off() from main to run.
See tm-assets/proof/landing.txt for placement evidence. Runtime crossings, installation,
Root and replay measurements are the builders' gates.
