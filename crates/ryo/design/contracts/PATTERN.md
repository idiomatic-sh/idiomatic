# One pattern for every crate: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.107 | One pattern of design primitives for every crate | closed |
| ryo-fmx3.1.13.23.4.114 | Injection in execute, project, screen, lint and operator inputs | closed |
| ryo-fmx3.1.13.23.4.116 | Hot data never copied outside the store, enforced | closed |
| ryo-fmx3.1.13.23.4.166 | Every crate measurable by every tool (review checklist section N) | open |
| ryo-fmx3.1.13.23.4.171.3 | This page in the spec template | open |

## 1. Purpose

Every Ryo crate is built to one pattern, so any crate reads like any other and any part can be rewritten or swapped
quickly. This page states that pattern: how logic is cut into concepts, how files and directories are named, how
dependencies are injected, how hot data stays in the store, how every service is measured, and how semantic analysis
stays possible. Each spec applies it. Listings and fit probes check interface shape, fixtures exercise behaviour,
and the gate measures cost. Tastemaker checks the placed source rules in tm-entries.md. Reviewers check ownership,
environment shape and the named second backend against its callers (6.5 and REVIEW-CHECKLIST.md C1 and C4).

## 2. Scope

| In | Out |
|---|---|
| Layout, contracts, injection, measurement and no-copy rules | Each crate's work order and assigned mechanisms |

Use BUILD.md, “Dependency injection and no flags” and section 7. Give each shared concept one definition. Engine
behaviour comes from an injected adapter. No behaviour-selecting environment read, mode, boolean or Cargo feature.
No suppression, baseline or excused finding.
Apply REVIEW-CHECKLIST.md L1–L4:
engine crates contain no language names or benchmark rules. Languages declare their own named relations. Benchmark
packs, cases and references live under tools/ or languages/*/benchmarks/. Apply upgrades.md section 0 before coding.

## 3. Definitions

| Term | Meaning |
|---|---|
| Concept | A directory for one interface and its implementation, except a contract concept (6.3). |
| Primitive | A domain source role listed in 6.2. Other namespaces use their own listed roles. |
| Contract concept | A concept whose implementations all live in other crates. |
| Edge | SDK or CLI, the product composition roots. See 6.7 for clients, tools, images and fixtures. |
| Crossing | One call across an interface; counted per set, file, step, request or cell. |
| Static dispatch | A generic call resolved at compile time, permitting inlining. |
| Worker scratch | The per-thread state a worker opens: its store and its dictionary layer. |
| Lend | Pass a `&mut` borrow to a callee for one call; the callee never keeps it. |
| `Instruments` | The one measuring trait in `tools/perf/instrumentation/interface`; `Off` is its no-op implementation. |
| Build 139 | The reference build of today's engine, commit `2a207464c`. |
| nu-hex | Layout for single-use-case hexagonal workflows (`workflows/{query,validate}`), version 0.5.0: plain `#[test]`, static generic / `Env` DI, single-level `concepts/`, unbypassable `role-filenames`, localized `src/outbound/`. |
| domain-adapter | Layout for pure in-memory domain crates with opaque private-field handles (`kernel/table/adapters/store`, `engine`, `languages/interface`), version 0.1.0: pure `domain` concept layout with zero hex layers and zero I/O. |
| interface / adapters | Universal crate-family convention (`tools/perf/instrumentation/{interface, adapters}`, `kernel/table/{interface, adapters}`, `languages/{interface, adapters}`): contract crate beside its concrete implementations. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| None: this page is a rule, not a crate. | None. | Every crate's `spec.md`, `brief.md` and review | n/a |

## 5. Contract

### 5.1 Use cases (what the crate offers)

None: the pattern offers no calls. It fixes the shape of every crate's use cases (6.1, 6.7).

### 5.2 Ports (what the crate needs or implements)

The one port every measurable service takes, and its tool adapters:

```rust
// tools/perf/instrumentation/interface
/// The measuring seam every measurable service takes through `new`, so tools are injected, never compiled in.
pub trait Instruments: core::clone::Clone + core::marker::Send + core::marker::Sync + 'static {
    /// What `enter` hands to `leave`; `Unmeasured` (zero-sized) for `Off`, so an off point costs nothing.
    type Start;                                            // Unmeasured for Off
    /// Starts a measured point and returns its start, so every tool sees the same span.
    fn enter(&self, point: PointName) -> Self::Start;
    /// Close each span once on its originating thread, innermost first, including refusals and early returns.
    /// Ends the point begun by `enter`, with its caller-defined observation units.
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]);
    /// Counts one named answer at a point (found, missing, refused), so answers that matter show in the counts.
    fn outcome(&self, point: PointName, outcome: OutcomeName);
}
/// Stable dotted name shared by all tools. Each emitting crate maps its own point enum to this type.
pub struct PointName(&'static str);
/// One named count in a borrowed slice at span close.
pub struct MeasurementCount { pub name: CountName, pub value: CountAmount }
pub struct CountName(&'static str);
pub struct CountAmount(u64);
/// A counted answer's name, a constant of the concept's `constants.rs`, never a literal at a call site.
pub struct OutcomeName(&'static str);
// Off: every tool off; compiles away.

// ryo_profile (outbound/profile): one adapter per tool, built by a factory
/// A real measuring tool: an `Instruments` adapter supplying METER rows to the edge.
pub trait InstrumentsPort: instrumentation::Instruments {
    /// The tool's METER rows in point order, for the edge to print.
    fn lines(&self) -> MeterLines;
    /// Finalizes output after workers join. Repeated calls are harmless.
    fn finish(&self);
}
/// Builds the adapter that records thread CPU and wall time per point.
pub fn clock() -> impl InstrumentsPort;

/// Combines clock, counts, trace, hardware and run counters for the profiler.
pub fn on(file: TraceFile) -> impl RunClocksPort;
```

### 5.3 Factories (how an edge builds it)

```rust
/// Constructs the parser from independent syntax and measurement collaborators.
impl<S: Syntax, I: Instruments> ParseService<S, I> {
    /// Takes the syntax and the instruments once, at construction to keep both replaceable.
    pub fn new(syntax: S, instruments: I) -> Self;
}

/// Names the collaborators that a scan takes from its composition root.
pub trait ScanEnv: Sized + Send + Sync {
    /// Screens files using this store and locator before dispatching rules.
    type ScreeningPass: ScreeningPass<<Self::Stores as StoreFactory>::Store, Self::Locate>;
    /// Runs the prepared plan against the worker's buffers.
    type Run: Run<<Self::Stores as StoreFactory>::Store> + Send + Sync;
    /// Constructs a store on each worker thread.
    type Stores: StoreFactory + Send;
    /// Binds the requested programs before dispatch.
    type Bind: Bind;
    /// Builds the screens shared by the workers.
    type PrepareScreens: PrepareScreensUseCase;
    /// Locates source positions for reported answers.
    type Locate: Locate + Clone + Send + Sync;
    /// Supplies the catalog used when binding inputs.
    type Catalog: Catalog + Send + Sync;
    /// Supplies relation terms to the scan.
    type Terms: Terms + Send + Sync;
    /// Opens each active claimed provider ordinal once when its worker opens.
    type Openers: WholeFileOpeners<Self> + Send + Sync;
    /// Records approved scan points.
    type Instruments: Instruments;
}
/// Implements a scan using the supplied environment.
pub struct ScanUseCaseImpl<E> { /* private fields */ }

```

### 5.4 Key types

The [standalone instrumentation package](../../../../tools/perf/instrumentation/interface/README.md) owns the observation types in section 5.2. The consumer supplies its own measurement units.

## 6. Requirements

Other pages cite "PATTERN.md section N" and "PATTERN.md rule N": section N is subsection 6.N below, and rule N is rule N
of 6.1.

### 6.1 The rule in four lines

1. Each domain directory under `src` names a concept. Give the concept only the roles it needs.
2. New and migrated domains use the role files in 6.2. The legacy pin retains its original layout until migration.
   Only the module file `<dir>.rs` carries the concept's name. It holds only mod declarations.
3. **Dependencies are injected at construction** (6.7). A composed service receives its long-lived collaborators;
   per-worker state is made from an injected factory; an operation takes the entity it acts on and what its caller
   lends it for one call. The composition root supplies concrete collaborators; tests inject the same interfaces.
4. **`kernel/`** crates are pure relational building blocks (`domain@0.2.8` or `domain-adapter@0.1.0`, zero hex layers); **`languages/`** pairs the plugin `interface/` (`domain-adapter@0.1.0`) with nine isolated parser `adapters/`; **`engine/`** is one pure in-memory query VM crate (`screen`, `scan`, `cross_file` under `domain-adapter@0.1.0`) with zero I/O; **`workflows/`** holds two independent single-use-case `nu-hex@0.5.0` crates (`query`, `validate`) with localized `src/outbound/` ports and **zero `workflows -> workflows` imports**; **`edges/`** (`sdk`, `cli`) composes them. Dependencies flow strictly one way: **`edges -> workflows -> engine -> languages -> kernel`** (enforced on `Cargo.toml` by `idiomatic.arch/layer-order` and `idiomatic.arch/internal-package-allowlist`).

| Id | Requirement | Verified by |
|---|---|---|
| REQ-PAT-1 | Domain source MUST use 6.2. Elsewhere use the namespace roles in 6.4. | D2 path check and source review |
| REQ-PAT-2 | Libraries MUST inject concrete collaborators and hide the store (6.7). | C1 source review, C2 listing |
| REQ-PAT-3 | Domain MUST contain only concepts (6.3). | Tastemaker domain release selected for the package (6.4) |

### 6.2 Domain roles and operation ownership

Table uses `idiomatic.arch/domain@0.2.6` for its constructor-injected concrete service. Other domain crates retain the version selected in their own placements. A concept
has a module file and a directory. Put named data and derived comparisons in
`types.rs`. Handwritten `From`, `Into`, `AsRef` and `AsMut` implementations belong
there when their bodies directly wrap, unwrap or borrow the representation.
A parent-visible free function in the same file may directly wrap one argument in a
private tuple representation (a const function), or directly project its field.
Keep manual comparisons, hashing and conversions that call other operations in
the role that owns that behavior. Put a data
contract describing structure in `schema.rs`, domain failures
in `errors.rs`, named constants in `constants.rs`, and consumer-facing traits
in `interface.rs`. Accessors, validation and lookup belong to the service that uses the schema.
Keep operations with the use case or domain concept that owns them. A pure operation can be a module
function. When a measured service needs a collaborator across calls, put its private dependency and its
constructor in `service.rs`. For example, construct `IndexBuilder::new(kit)` once, then call
`indexes.build(keys, spare)`. The index and reusable buffers remain plain data.

Keep an operation private when its callers share a module. Give it the
smallest visibility its callers require. Data shared by several use cases
can remain one record while each use case owns the operations it performs.
Define domain traits in `interface.rs` and implement their contracts or Rust
traits in the owning role. Keep constants at module scope. Group operations by
the responsibility they serve.

Unit tests sit beside the role whose behavior they prove. Only declared
collections have nested entry directories. See the
[Ryo domain ownership skill](../../../../.agents/skills/ryo-domain-ownership/SKILL.md).

### Closed domain package inventory

The first tree in each domain spec enumerates the package's files and directories. Match
the built package to that tree before accepting its PR. Adding a role, directory, fixture
file or native harness changes the spec and its corresponding placement in the same PR.

| Path family | What the placement admits |
|---|---|
| Package root and `src/lib.rs` | The package metadata and Cargo target roots in its tree. The library root declares concepts and re-exports the public interface. |
| `src/<concept>.rs` and `src/<concept>/` | The named concept shell, its selected roles from §6.2 and their adjacent proofs. The service implements domain operations; transparent representation conversions stay with the data. |
| Declared collections | The named collection shell and any declared interface, the named entry shells, their `item.rs`, its proof and any listed entry constants. Operators has 48 implementations; relations has 78. The package placement must model the full catalog path. |
| Private unit-test groups | The specific test-only module files and case helpers in the tree. Operators and RyoQL have nested groups. Tree, operators, relations and RyoQL declare a crate-local `cases.rs`. The owning test module must reach each helper. |
| `tests/` and `benches/` | The suite roots, subjects, support roles, fixture case manifests and listed payloads in this package. Native UI and BDD files are admitted only through their named harnesses. The three replay checks still apply to each production service. |

The closure check compares both directory and file paths. A broad `src/**` or
`tests/**` exception cannot identify who owns a new file. Build discovery supplies
actual paths; the approved package tree supplies expected paths. Verify the applicable
Rust test targets and recorded case identities independently under the suite rules below.

| Domain | Record modules consolidated | Prior adjacent proofs reassigned | Selected or historical placement | Target and build acceptance |
|---|---:|---:|---|---|
| [table](domain/table/spec.md) | 0 | 0 | domain@0.2.6 | Verify current domain roles and complete package inventory. |
| [symbols](domain/symbols/spec.md) | 5 | 5 | Ryo legacy-domain | Migrate to current domain roles and complete package inventory. |
| [tree](domain/tree/spec.md) | 3 | 3 | Ryo legacy-domain | Migrate to current domain roles and complete package inventory. |
| [relations](domain/relations/spec.md) | 20 | 0 | Ryo legacy-domain | Migrate to current domain roles and complete package inventory. |
| [operators](domain/operators/spec.md) | 11 | 9 | Ryo legacy-domain | Migrate to current domain roles and complete package inventory. |
| [ryoql](domain/ryoql/spec.md) | 11 | 7 | Ryo legacy-domain | Migrate to current domain roles and complete package inventory. |
| [plan](domain/plan/spec.md) | 4 | 4 | Ryo legacy-domain | Migrate to current domain roles and complete package inventory. |
| [programs](domain/programs/spec.md) | 2 | 2 | Ryo legacy-domain | Migrate to current domain roles and complete package inventory. |

Table shows the selected domain role spec. The legacy-domain entries record the initial placement
at revision `0578c8d`; each build order selects its current domain role spec. Target trees and destination columns are build orders. Historical revision,
path and line columns in the move inventories still locate the original implementation.
A passing check on an unbuilt package or on the old placement provides no target proof.
Verify the selected current placement against the built package at its own stack step.

### Domain test suites

A domain package keeps its `src/<concept>/<role>_test.rs` unit tests. Cross-module behavior through the
package's public interface belongs in a contract suite. An allocation guarantee belongs in an allocation
suite. The crate's requirements and test inventory determine which subjects need each kind. Write ordinary
Rust `#[test]` functions. When an optional test needs an external prerequisite, name it in
`#[ignore = "…"]`. Ryo enables Clippy’s `ignore_without_reason` lint. A prescribed case must execute
and pass in its assigned suite. `ReplayCase` applies to benchmarks. Domain tests need no common trait.

| Package path | Responsibility |
|---|---|
| `tests/contracts.rs` | Cargo integration target that wires all required contract suites. |
| `tests/allocations.rs` | Cargo integration target that wires all required allocation suites and installs their allocator. |
| `tests/suites/<subject>/contract.rs` | Check observable results, ordering, failures or port behavior for one subject. |
| `tests/suites/<subject>/allocations.rs` | Check the specified block or byte budget for one subject. |
| `tests/support/<port>/fake.rs` | Provide the package's deterministic implementation of a collaborator. |
| `tests/support/<port>/recorder.rs` | Record calls and arguments that a test observes. |
| `tests/support/<concept>/builder.rs` | Construct inputs or starting state for that concept. |
| `tests/fixtures/<subject>/<case>/case.toml` | Identify the case and its crate-owned input and expected-output files. |
| `benches/suites/<subject>.rs` | Implement `ReplayCase` for the covered domain service. `benches/performance.rs` drives it. |

Cargo loads the target, suite registry, subject and test role through external Rust modules. Every
registry file appears in the owning package tree and contains only module declarations. A single
contract target uses `tests/suites.rs` and `tests/suites/<subject>.rs`. When a package has both
targets, `tests/contracts.rs` selects `tests/suites/contracts.rs` and `tests/allocations.rs` selects
`tests/suites/allocations.rs`. Each registry loads its subject's `contracts_suite.rs` or
`allocations_suite.rs`, which declares the neighboring `contract.rs` or `allocations.rs`.
Tastemaker checks each explicit module path against the owning file recorded for it. Cargo lists
and runs the cases using their full native names, such as
`suites::instruments::contract::programs_enters_every_point` in the `contracts` target.
Native UI, BDD and doctest proofs keep their native case IDs.
For a table of named cases, CI runs its exact owning test in a separate process. The harness writes
a row receipt after its assertion succeeds. CI requires one passing test and every prescribed row
in that process's output.
Use only the support roles in the table, and add a role file when a suite needs it. The port may be
owned by another crate. Operators can provide a fake for table's `Tables` port under `tests/support/tables/`.
A row key can have
an allocation proof for the inline-to-heap transition. A symbol lookup can have a contract proof for a
repeated spelling. A relation seal can use its native trybuild driver, Rust input and expected `.stderr`.
Existing BDD features and steps likewise use their native harness. A schema or a new concept creates no
automatic obligation for a test binary, a fake, a recorder, or fixture data.

For a file-backed case, `case.toml` names each actual input and expected-output file by relative path and
pins its digest. Record provenance, including the corpus revision, producer revision and workload settings
for a captured case. A project, several input files and several expected outputs can belong to one case.
The owning package's tests and replays may read the same immutable capture. Its directory names the
owning subject. When several subjects use it, the manifest names the consumers, for example
`subjects = ["load", "bind"]`, and the runner selects the recorded boundary for the requested case.
Restore independent starting
state for every run and check results against the recorded expectation. For example, a case with separate
files can describe its payloads as follows. Replace each placeholder with the SHA-256 of the named file.

```toml
[[files]]
path = "keys.bin"
roles = ["input"]
sha256 = "<digest of keys.bin>"

[[files]]
path = "matches.bin"
roles = ["expected"]
sha256 = "<digest of matches.bin>"
```

A binary capture that holds both the keys and their expected matches has one file entry with
`roles = ["input", "expected"]` and one digest. Keep expected matches fixed when running a candidate.

For a process-global allocation counter, prepare inputs before the measured interval. Execute each profiled
test in a fresh process, or serialize the entire allocator target on one thread with fresh profiler state
for each case. Exclude concurrent background allocations from the measured process. CI verifies the results
of the applicable suites, including their case identities. The [domain suite placement](tm-entries.md#domain-test-placement)
specifies the wiring and negative controls.

#### Legacy primitives for domain@0.1.4

The following definitions and examples describe the prior domain release
that still governs unmigrated packages.

| File role | Domain example under the package's src/ |
|---|---|
| interface.rs | symbols: intern/interface.rs |
| service.rs | ryoql: syntax/service.rs |
| types.rs | table: table/types.rs |
| value.rs | symbols: intern/dictionary/value.rs |
| constants.rs | tree: tree_read/constants.rs |
| errors.rs | table: table/errors.rs |
| item.rs | relations: catalog/collections/relations/syntax_child/item.rs |
| `<dir>.rs` | symbols: intern.rs |

The interface declares one concept trait named for its directory in UpperCamelCase, using a plain noun or verb.
Omit UseCase, Port, Item and Interface suffixes. It may declare traits named by its bounds, associated types or
supertraits. It has no default bodies or free functions.

The service implements the interface for the directory's service or value. It may hold private functions, collection
macros and the single form-B environment trait. It contains no I/O, public free functions, other traits or enums.
Plain data types have derives and trait implementations such as From and Display. They have no inherent methods,
Option or bare primitives. A value file owns one struct with private fields, behaviour and checked construction.

Constants have named types. Keep literals in constants. An errors file defines one failure enum with its Display
and From implementations. A value may have its own construction error. Each item implements its collection's item
interface or the trait it names from another crate. A directory's module file holds only mod declarations and their cfg.

```rust
// interface.rs: one trait, named after its directory, no default bodies
/// Gives a text its run-wide number, adding it when new, so every crate compares texts by number.
pub trait Intern: Lookup {
    /// Returns the text's number, adding the text when it is new.
    fn intern(&mut self, text: TextBytes<'_>) -> TextId;
    /// Interns computed words in order, emitting each ID until the first error.
    fn intern_all<B, E>(&mut self, words: impl IntoIterator<Item = Result<B, E>>, emit: impl FnMut(TextId))
        -> Result<(), E> where B: AsRef<[u8]>;
    /// Adds a text before the run starts, so the frozen base holds the words every worker needs.
    fn reserve(&mut self, text: TextBytes<'_>) -> TextId;
}

// service.rs
/// The grammar holds its injected measuring kit so callers can observe parsing.
pub struct SyntaxService<E: SyntaxEnv> { /* private fields */ }
/// Constructs the grammar with the kit supplied by the caller.
impl<E: SyntaxEnv> SyntaxService<E> {
    /// Takes the kit once for all syntax reads.
    pub fn new(instruments: E::Instruments) -> Self;
}

// types.rs: public fields, no Option, no bare primitive
/// One column of a shape: its name and what it holds, as plain public data.
pub struct ShapeColumn {
    /// The column's written name, used to find it.
    pub name: ColumnName,
    /// What the column's cells hold, so readers decode them.
    pub kind: CellKind,
}

// value.rs: private fields, checked construction
/// A worker's dictionary: the frozen base plus that worker's additions, private fields behind checked calls.
pub struct Dictionary { /* .. */ }   // with base, clear, freeze

// constants.rs
/// Bounds the number of tree kinds for indexed lookup.
pub const KIND_LIMIT: Count = ryo_table::table::service::count_from_le_bytes(1024usize.to_le_bytes());

// errors.rs
/// Variant excerpt from domain/table/api.txt, which lists every table failure.
pub enum TableError {
    /// A shape was asked for a column name it does not have.
    NoSuchColumn {
        /// The name that was asked for.
        name: ColumnName,
        /// The searched shape identifies the available columns.
        shape: Shape,
    },
}

// item.rs
/// Implements the catalog item so the syntax-child relation can be selected.
impl RelationsItem for SyntaxChild { /* .. */ }

// intern.rs (module file)
/// Declares the interface callers depend on.
pub mod interface;
/// Declares the implementation that interns words.
pub mod service;
/// Declares the dictionary value that owns the words.
pub mod dictionary;
/// Runs the adjacent tests in test builds.
#[cfg(test)] mod service_test;

```

Companions, not primitives:

| Companion | Holds |
|---|---|
| `<primitive>_test.rs` | The tests of the file beside it (`service_test.rs`, `value_test.rs`, `item_test.rs`) |
| `src/lib.rs` | The concept `mod` lines and the flat `pub use` of what the listing names |

Each crate's tests and compile probes cover only that crate. Use local mocks for other crates' traits and create
test inputs locally. An implementer tests its own implementation. Its tests/fit.rs checks that its own listing composes
and makes no assertions about another crate's behaviour. No crate exports test code or has a Cargo feature for tests,
including `fixtures`. No crate uses another crate's test code or test inputs.

DDD's other two building blocks: a **factory** is a value's checked construction or a service's `new`; a **repository**
is an outbound port, so it never appears in a domain crate.

### 6.3 Directories

The following table and symbols tree describe the legacy domain release. Current
concept directories follow 6.2 and use role files directly.

| Directory | Required files | Optional companions |
|---|---|---|
| Concept | interface.rs, service.rs | types.rs, constants.rs, errors.rs, values and collections |
| Concept implemented locally and externally | interface.rs, service.rs | As for a concept |
| Contract concept | interface.rs | As for a concept, with no service.rs |
| Value | value.rs, value_test.rs | errors.rs |
| Collection | Item directories and the interface below | types.rs, errors.rs |
| Item | item.rs, item_test.rs | constants.rs |

Name each concept under src/ for its interface in snake_case. The store implements the table contract. A value lives
under its concept with a module file beside its directory. Collections have a collections.rs and collections/ under
the concept. Each collection has its own directory and interface.rs with its item trait, unless the items implement
another crate's trait.

Never in a domain crate: `inbound/`, `outbound/`, `application/`, `adapters/`, `use_cases/`, `domain/`, `factory.rs`,
`use_case.rs`, `adapter.rs`, `schemas.rs`, or a catch-all name (`common`, `utils`, `shared`, `helpers`).

```text
crates/domain/idiomatic-sh-ryo-symbols/src/  # the dictionary contracts and their implementations
├── lib.rs  # the concept mod lines and the flat re-exports the listing names
├── lookup.rs  # module file: `mod` lines only
├── lookup/  # a concept, value or collection directory
│   ├── interface.rs        # pub trait Lookup { count, find, text }
│   ├── service.rs          # impl Lookup for FrozenDictionary; impl Lookup for Dictionary
│   ├── service_test.rs  # the service's tests, beside it
│   ├── types.rs            # TextId, TextBytes, TextCount, TextLookup, BodyMatch
│   ├── frozen_dictionary.rs  # module file: `mod` lines only
│   └── frozen_dictionary/{value.rs, value_test.rs}  # files of this value or concept
├── intern.rs  # module file: `mod` lines only
└── intern/  # a concept, value or collection directory
    ├── interface.rs        # pub trait Intern: Lookup { intern, intern_all, reserve }
    ├── service.rs          # impl Intern for Dictionary
    ├── service_test.rs  # the service's tests, beside it
    ├── dictionary.rs  # module file: `mod` lines only
    └── dictionary/{value.rs, value_test.rs}  # files of this value or concept
```

#### Table role files

The table package uses `idiomatic.arch/domain@0.2.6`. Each concept directory groups
its related types, including scalar constructors and conversions, in role files.
Each role with tests has a sibling `<role>_test.rs`. The store factory has an interface
and worker-share data. Row lookup owns index construction and buffer retention.
Row key owns inline storage, heap fallback, borrowing and hashing.
Table groups the reader/writer interfaces, schemas, word mappings, logical types,
error and constants in the corresponding files. This package declares no collections.
The shared [instrumentation utility](tooling-ownership.md) has its own package contract. The seven domain packages awaiting
migration have legacy placements at the baseline. Each of their build orders selects the current role spec and the closed inventory above.

### 6.4 Which namespace uses which crate spec

| Namespace | Crate spec | Inside |
|---|---|---|
| `crates/kernel/{table/interface,symbols,tree,relations,operators,ryoql,plan,programs}` | `idiomatic.arch/domain@0.2.8` + `domain-benchmarks@0.3.2` | Concepts, single-level `concepts/`, role files; kernel imports only |
| `crates/kernel/table/adapters/store`, `crates/engine`, `crates/languages/interface` | `idiomatic.arch/domain-adapter@0.1.0` + `domain-benchmarks@0.3.2` | Pure in-memory concepts with opaque private-field handles; zero hex layers, zero I/O |
| `crates/languages/adapters/{css..typescript}` | `idiomatic.ryo/language` + `provider-package` | Walk, project, collections and syntax adapter |
| `crates/workflows/{query,validate}` | `idiomatic.arch/nu-hex@0.5.0` | One use case per crate (`inbound/use_cases/`, `domain/`, localized `outbound/` ports & adapters); zero `workflows -> workflows` |
| `crates/edges/sdk` | `idiomatic.arch/sdk` | Pure query SDK (`Engine::query`, `validate`) re-exporting workflow & kernel surface |
| `crates/edges/cli` | `idiomatic.arch/cli` | `ryo` binary (`query run` + `--limit`/rendering, `query validate`) and compositions |
| `tools/perf/*` | Root `tastemaker.toml` (`global-instrumentation`, `replay-runner`, `profiler-tool`, `global-tool-dependencies`) | Zero product-crate dependencies; `instrumentation/interface` is standalone and `runners/*` share `crates/ryo/tmp` workspace metadata until `.26` cutover |

Domain uses idiomatic.arch/concept@0.2.1 for collections and items. Nu-hex places concepts under src/domain/,
use cases under src/inbound/use_cases/, adapters under each outbound port and operations under src/application/.
Manifests, crate roots, tests and registered benches use their listed paths (REVIEW-CHECKLIST.md D2).
For example execute implements its scan in use_case.rs. Source review checks module contents. From the contracts folder,
`python3 checks/check-files.py` checks domain move destinations against each package’s first tree and checks other sheet paths and moves, `python3 checks/check-di.py` checks listing signatures,
and `python3 checks/profiling.py static` checks profiling declarations across five contract files per crate.
Each prints nothing and exits 0 on clean inputs.

Every crate also carries `idiomatic.arch/crate` and its `internal-package-allowlist`.

### 6.5 The five interface tests

Each interface's "why this shape" line answers all five.

| # | Test | Passes when |
|---|---|---|
| 1 | Callers | It offers what its callers ask for, listed by name, and nothing more. |
| 2 | Crossing | Count calls per request, worker, file or step. Keep hot reads static; see 6.6 for listed seams. |
| 3 | Fixture | A few calls construct a local mock or the crate's own cheap, pure value. |
| 4 | Second backend | Name a plausible second backend and show why callers can use it unchanged. |
| 5 | Words | No `Option`, no bare primitive, no layout word (`cols`, `cells`, `Vec<Vec<u64>>`) in any signature. |

Ryo-owned interfaces and contracts require every parameter, record field, dependency and return value.
A lookup returns its postings, including an empty slice for a missing key. A measured builder requires
an instruments implementation at construction. Composition can supply `Off`. When absence changes a
caller’s decision, model it as a named domain outcome carrying its own data. Avoid sentinel values
and mode flags that stand in for absence. Implementations
of standard Rust traits keep their required signatures, including `Iterator::next` at exhaustion.

### 6.6 Generic, never `dyn` on a hot path

| Id | Requirement | Verified by |
|---|---|---|
| REQ-PAT-4 | Hot readers and operators MUST use static dispatch. | Fit probe and source review |
| REQ-PAT-5 | Use dyn only at the listed cadences (6.7). | Review and static-domain-interfaces |
| REQ-PAT-6 | Domain interface methods MUST have no default body. | domain@0.1.1, rule no-default-trait-methods |

```rust
/// Excerpt from Run<S>, which evaluates nodes over the store in the worker's buffers.
pub trait Run<S: Tables>: Sync {
    /// Evaluates this node against the file's inputs and reports the first operator fault.
    fn run(&self, plan: &PreparedProgram, node: PlanNodeId, buffers: &mut FileBuffers<S>, inputs:
        &mut impl PlanInputs<S>, resources: &mut impl Resources) -> Result<(), OperatorFault>;
}
/// Parses rule and query text; holds its syntax and instruments as type parameters (form A), so both are swappable.
pub struct ParseService<S, I> { /* .. */ }   // impl<S: Syntax, I: Instruments> Parse for ParseService<S, I>
```

The table spike projected +0.28% instructions on fastapi and +0.67% on dagster (about +0.7%) for dynamic reads.
Variant C measured −0.068% and −0.294% respectively, with the fastapi noise bound invalidating that run
(domain/table/sheet.md decision 3). The paired listing comparison is gate-outcome.md section 8.9, S1.

### 6.7 Injection

The DI prototype type-checked generic parameters, an environment and boxed dynamic collaborators in a scan with a
worker-local store. Its timing lane is a separate experiment. Section 6.6 gives the table-spike evidence.

| Form | When | Example |
|---|---|---|
| A, generic parameters | Up to three collaborators, none another crate's service | ParseService |
| B, environment | Another crate's service or more than three collaborators | ScanUseCaseImpl |
| C, dynamic port | Individually listed coarse seam | Scheduler per spread, language per lookup or file |

In form A, pass each collaborator through new and put its interface bounds on the impl. In form B the service takes
one environment parameter. Declare the Send + Sync environment trait beside the struct in use_case.rs or service.rs.
Each associated type names a collaborator. The composing edge supplies a marker type and tests supply their own.
Examples include ScanEnv (5.3), LintEnv, LowerEnv and CrossFileEnv. See tm-entries.md, env-beside-struct.

The listed form-C ports include `Arc<dyn SchedulerPort>` and `Arc<dyn LanguagePort>`.
A language receives one `&mut dyn TableFill` per filled relation and calls take and column per column.
ProjectEngine::project receives a dynamic RowWriter per project read and emits rows through that sink.
ProjectEngine::file_rows uses the concrete ProjectFileRows sink. Hot table readers and operator calls remain generic.

The constructor for the environment in 5.3 takes ScreeningPass, Run, Stores, Bind, PrepareScreens, Locate, Catalog,
Terms, Openers and Instruments, in order. The edge supplies Openers (application/execute/api.txt).

| Id | Requirement | Verified by |
|---|---|---|
| REQ-PAT-7 | Construct the worker's store on its worker through the injected Sync factory. | Fit probe and C1 review |
| REQ-PAT-8 | Methods take their entity, worker scratch and listed loans only. | C2 listing check |
| REQ-PAT-9 | A callee MUST NOT retain a loan or transfer it to another thread. | C3 source review |
| REQ-PAT-10 | The store MUST stay inside the worker's FileBuffers. | C2 listing check |
| REQ-PAT-11 | ScanScratch lends its owner only the shared dictionary through symbols. | C2 listing check |
| REQ-PAT-12 | Libraries MUST NOT depend on concrete collaborators, even in tests. | Review and dataflow.py |
| REQ-PAT-13 | Hot collaborators MUST use form A or B. | use-case-ports placement, tm-entries.md 5.7 and 5.11 |

The factory's associated Store or the trait parameter of Run or ReceiveUseCase fixes the store type. A method
cannot introduce its own store parameter. It may pass a dictionary or writer down the same call chain. Review
callee fields, borrowing returns and clones. FileBuffers::open uses the injected factory. Only operators can access
FileBuffers::store. Outside callers use the listed buffer operations to prepare, write, read, pack and release tables.

SDK and CLI compose product services. SDK clients, profiler, metered image mains and fixtures compose their own
adapters (profiling.md section 5.3).

Before dispatch, execute.share(inputs) binds admitted rules and prepares the graph and screens once per compatible
load and target, including unclaimed targets. Seed each group dictionary from that load's Programs::symbols() before
binding and freeze it for workers. Loads with distinct symbol IDs keep separate graphs even for the same target.
Workers call open(&shared, worker_share, job_rules), seed their dictionaries from each frozen base and borrow
the group’s shared programs and screens. StoreFactory::worker makes only the store. Its type requires Tables,
generic code cannot assume Send. HostTables::fill and ProjectTables::file_tables borrow for one call. Upgrade 4 shares
node shapes, matcher-free selects and kernel recipes, static file tests and compiled literal patterns. Regex selects
and remaining D1 records bind on first ask per worker in FileBuffers; a failed record faults on the file reaching it.

### 6.8 Hot data stays in the store

The store is injected and swappable, so hot data must never be copied out of it. **The rule:** outside `table` and
`store`, a cell is read in place and never copied into anything else.

| Id | Requirement |
|---|---|
| REQ-PAT-14 | A reader MUST borrow the table and be `Copy`; a cursor MUST be `Copy`. |
| REQ-PAT-15 | A table handle MUST share its cells: `Clone` is a handle, not a deep copy. |
| REQ-PAT-16 | A method outside `table` and `store` MUST NOT return, take or keep an owned list of cells. |
| REQ-PAT-17 | Only the store's spare fill column may be owned. Return it through TableFill::column. |
| REQ-PAT-18 | The screen's copy MUST be written into a store table and lent (`ScreenFile::facts` lends a reader). |

```rust
/// Reader excerpt from the store contract. Its logical operations allow the layout to change.
pub trait Tables {
    /// The shared handle keeps cells inside the store.
    type Table: Clone;
    /// A borrowed, `Copy` reader of one table, read per cell through static dispatch.
    type Reader<'t>: TableRead + Copy where Self: 't;
    /// Lends a reader of a table without copying it.
    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t> where Self: 't;
    // ..
}
// PlanInputs<S> returns S::Table handles. Run borrows their readers through FileBuffers<S>.
```

TableFill::take lends the spare. For keyed antijoin, the store traverses sorted distinct left keys via Tables::each_key.
After the table borrow ends, the operator passes the owned iterator to one recursive batched probe (M6).

The five layers that hold the rule, cheapest first:

1. **Shapes the compiler holds.** The `Copy` reader bounds above; static hot interfaces (6.6). The stub check
   type-checks them (`checks/stub-workspace.py`), and clippy's `clone_on_copy` refuses a cloned reader.
2. **The api.txt gate.** B2 compares normalized items. Fit probes compile bounds and lifetimes.
3. **Tastemaker.** `no-cell-copies`, outside table and store: no owned cell list sits in a type; a local cell list holds
   only cells it makes and ends in the store; nothing lent is cloned, turned into a vector or collected; no reader is
   collected by iteration. The two rule placements are in tm-entries.md 5.9, “Two workspace rules”.
4. **Contract tests.** The counting allocator tests constant allocation counts as cell count grows in execute, project,
   screen and store. Store tests record points locally. Execute tests count cell reads locally. Execute's
   scan_crossings_equal_the_cells_read checks the exact totals in section 7.

5. **The gate**, against build 139 (`gate-nocopy.md`): the limits in section 8.

### 6.9 Every service is measurable, and every part worth swapping is injected

Profiling is first class: every crate is measurable by every tool, and the tools are injected, not compiled in or out
("we noop them when we dont want to measure"). The full design is in `profiling.md`.

The trait and the adapters are shown in section 5.

| Tool adapter (`ryo_profile`) | Factory |
|---|---|
| `InstrumentsClockAdapter` | `clock()` |
| `InstrumentsAllocationsAdapter` | `allocations()` |
| `InstrumentsCountsAdapter` | `counts()` |
| `InstrumentsTraceAdapter` | `trace(file: TraceFile)` |
| `InstrumentsInstructionsAdapter` | `instructions()` |
| `InstrumentsSamplesAdapter` | `samples(control: PerfControl)` |
| `InstrumentsHeapSnapshotAdapter` | `heap_snapshot()` |
| `InstrumentsHardwareAdapter` | `hardware()` |
| `InstrumentsRunCountersAdapter` (build 139's printed run clocks) | `run_counters()` |
| `InstrumentsOnAdapter` (clock, counts, trace, hardware, run counters) | `on(trace_file)` |

The collector supplies the sampling control FIFO before startup. Linter::instrumented takes languages, pool, cache,
instruments and report (profiling.md section 5.3).

| Id | Requirement | Verified by |
|---|---|---|
| REQ-PAT-19 | Composition MUST choose the kit and inject it when constructing the measured service. Its ordinary operations take only their domain inputs. | service-takes-instruments; the selected domain service placement and signed API |
| REQ-PAT-20 | Map each approved point enum variant to a stable PointName. | Source review and local test recorder |
| REQ-PAT-21 | Place points only outside cell, row, element and token loops. | Review, profiling declarations and gate |
| REQ-PAT-22 | Product and gate mains, including Linter::new, MUST compose Off, run clocks off. | G4–G6 |
| REQ-PAT-23 | Real tools MUST be composed at the roots in profiling.md section 5.3. | instruments-composed-at-edge |
| REQ-PAT-24 | All engine measurement MUST use the kit. | no-local-timing draft, tm-entries.md 5.13 |
| REQ-PAT-25 | Inject every independently replaceable part through new. | Review checklist N |
| REQ-PAT-26 | Product and gate images MUST meet the applicable G1–G6 lines in section 8. | gate-nocopy.md |

Services and use cases crossed per file, step, worker or request keep I: Instruments or the environment's associated
kit. Compose the measured service once at its owner’s lifetime. Its methods record the declared spans; the private algorithm uses its domain inputs. A default run, profiler, or package replay selects its implementation at composition.
A unit service crossed per element takes none. For crates
with approved points, define one `<Crate>Point` enum in types.rs. Use the typed conversion at each site, with no
string literal. Pair enter and leave, including early returns. Record each inner-loop exclusion on the sheet.
For each per-step point the brief gives its name and this landing line:
“+0.2% instructions or less against build 139 on fastapi and dagster, with Off”.

Each metered main passes factory::on(TraceFile(..)) and reads RunClocksPort::clocks. CHECK_SESSION clocks reports
prep, read_parse, first, second, project, assembly, admission, bound_proofs and worker_cpu. Compare the first seven.
CHECK_SESSION live phase placeholders stay zero. This composition supersedes the environment selection described by
REVIEW-CHECKLIST.md N3 and N48. In tools/perf/runners/profiler, ryo-profile passes factory::on(trace_file)
or the tool named by --tool. Its ryo-profile-alloc passes allocations() or heap_snapshot().

Engine crates never import ryo_profile or read clocks, allocator counters, tracing spans or profilers directly.
Run clocks come from the adapter at the owning points. List each injected kernel collection, check set, phase, stage,
pool, parse or fill strategy in spec section 9. Only per-cell, row, element or token parts stay private. The sheet
names each such place.

For a whole-program profile the metered root injects its instrument when constructing each measured collaborator.
For a package replay the runner supplies the instrument during preparation, then the composed service runs on captured inputs. The
runner verifies the recorded result after measurement. Apply the three file and type checks to the Ryo
domain and nu-hex placements. The [replay contract](profiling.md#replaycase-and-the-shared-runner)
defines the trait, case selection, collector passes and acceptance evidence.

Pass row counts already held at leave. For symbols and measure, record POINTS: none. Use out-of-process crate
profiling for their inner operations (their briefs, PROFILE). Source review verifies actual placement outside loops.

### 6.10 Semantic analysis is not boxed out

Ryo does no semantic analysis yet, but no contract may prevent it. Owner: "the point is to not box us out of it".
Every crate is held to REVIEW-CHECKLIST.md section M (M1 to M5).

| ID | Requirement | Verified by |
|---|---|---|
| REQ-PAT-27 | Semantic relations MUST fit existing catalog or language declaration contracts. | Checklist M |

A relation may come from outside the parser, carry project facts or precede the file phase. Preserve semantic facts.
Lint first looks up its retained layout and population using the full authority, inventory, wanted relations and
validated evidence. On a miss gather every inventory slot, including failures. Keep the accepted population and proof
across calls (application/project decisions 21 and 24, inbound/lint section 2). The logical phases are project
population (0), per-file scan (1), and cross-file rules over the collected notes (2). Phase 1 lends no file when
neither a runnable binding nor a project contribution remains. A needed file has one visit across loads. On a notes
request the claiming language sends notes to CrossFileSink::notes. Phase 2 supplies ProjectToRead.notes to project
readers and runs ProjectOnly and Split rules.

A proposed extra pass on a population miss would scan with empty rules, project notes Wanted and a claiming language.
Keep each file's written or unwritten outcome. Pass the notes through the proposed ProjectInputs field before phase 0,
then run the rule-bearing scan. The changes for that extension are:

| Crate | Change |
|---|---|
| inbound/lint | Orders the extra pass: an internal step over `LintEnv::Scan` (its promise 4 reads "once per pass"). |
| application/project | Hand notes from a new ProjectInputs field to ProjectToRead.notes. |
| domain/plan, domain/operators | Add RuleCut and RunPhase variants only if rules produce whole-program facts. |
| every other crate | Nothing. |

A relation backed by another library (a type checker) takes one of three routes, and in each the walk, fill, screen,
operators, store, symbols and table contracts, the catalog's shape, the cache and the edges stay unchanged:

| Route | How |
|---|---|
| Per file, in the language | Fillers::expression_type keeps its answer in Fillers::File (Answers, Filled). |
| Project scope | ProjectEngine::project passes dyn RowWriter to the resolve/manifest-reader path. |
| From the host | Tastemaker supplies rows as a HostRelation. |

The providing language declares support, the others report absence. A disk checker returns consulted names in
Resolved.consulted. Language-owned relations enter through named declarations, including indent-region and mention.

Known limits, each a later additive change: a host cell is only File, Number or Text (`HostKind`), so a host-run
checker cannot point at a node or span; a project relation with a node or span column is not lent per file, so such
rules run in `cross_file`; no `WalkRequest` field lends the project reader's `Resolved<Derived>` to the walk. A pass
before the per-file phase can require a second file read and needs its own gate figures and owner decision.

## 7. Behaviour

```gherkin
Feature: file names are primitives
  Scenario: a move to a catch-all domain source file
    Given a moves.tsv destination under a domain crate is src/utils.rs with no matching module directory
    When python3 checks/check-files.py runs from the contracts folder
    Then the destination fails the role-file check

  Scenario: a catch-all directory
    Given a domain crate has src/utils/
    When Tastemaker checks the crate
    Then it reports a violation

Feature: injection
  Scenario: testing a service with local mocks
    Given TestEnv supplies screening_pass, run, stores, bind, prepare_screens, locate and catalog
    And TestEnv supplies terms, openers and instruments
    When ScanUseCaseImpl::<TestEnv>::new takes them in order and the test shares, opens and scans
    Then the test reads what its local mocks recorded

  Scenario: a store passed as an argument
    Given a library listing exposes a store argument "&mut S" where S: Tables
    When python3 checks/check-di.py runs
    Then it reports the method

  Scenario: a lent dictionary kept
    Given a callee stores the "&mut Dictionary" it was lent in a field
    When the reviewer inspects the callee fields and borrowing returns
    Then checklist C3 fails

Feature: hot data stays in the store
  Scenario: allocations do not grow with the cells
    Given a warm-up scan at N = 100000 under the counting allocator
    When execute scans the fixtures at N = 1000 and N = 100000
    Then the allocation count is unchanged

  Scenario: no owned cells
    Given execute counts crossings with a local table mock at 1000 and 100000 cells per input column
    Then owned_cell and owned_at are zero, fact_cell + fact_at equals 3*N and cell_reads equals fact_cell
    And set_calls is equal at both sizes

Feature: measurement is chosen at the edge
  Scenario: the product binary
    Given the ryo binary is built in release
    Then it passes Off to every service
    And it contains 0 ryo_profile symbols

  Scenario: measuring one tool
    Given the tools/perf/runners/profiler package is installed and the profiler test owns an empty scratch repository
    When the test creates its own input and runs the clock query there
    Then the profiler exits 0 and writes clock METER rows for entered points to stderr

  Scenario: a timer inside an engine crate
    Given an engine crate calls std::time::Instant::now()
    When Tastemaker checks the crate
    Then no-local-timing reports a violation
```

From the profiler test's own empty scratch repository, create a source file with a comment that enters a measured point:

```bash
printf '%s\n' '// profiler-clock' 'fn main() {}' > profile_input.rs
query='let found = select c."file" as "file" from "comment" as c where c."text" = " profiler-clock";'
ryo-profile --tool clock query run --format json --text "$query emit found subject \"file\" key(\"file\");"
```

Expect exit 0 and clock METER rows with calls, cpu_ns, self_cpu_ns, wall_ns, off_cpu_ns,
p50_ns, p90_ns, p99_ns and max_ns on stderr.

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| Static hot reads | TableRead, ColumnRead, TreeRead callers | Generic parameters permit inlining (6.6). |
| No cell copies | Everywhere outside `table` and `store` | `Copy` readers and shared handles (6.8) |

| Mechanism it must not change | Why |
|---|---|
| Unaffected build 139 mechanisms | Keep their agreed fates in mechanisms.md. |

Apply all seven upgrades before first implementation and listing comparison. Use upgrades.md sections 1–7 for source,
moves and replacement listings, and gate-outcome.md 8.7 for each target effect. Preserve the Root join's 7.3% Ir gain
and answer parity. Compare each cell's three-pass medians in the same window against its own floor (additive for bytes).

| Gate | Required result against paired build 139 (gate-nocopy.md sections 6 and 8) |
|---|---|
| G1 | At most +0.2% Ir for TOTAL and each non-std crate with at least 1% of baseline TOTAL on that workload. |
| G2 | Peak memory within the workload's noise floor over the nine benches and the Root heap check. |
| G3 | Allocator calls at most +0.5% per G1 workload. |
| G4 | Zero Crossings, CountingStore or dhat symbols in the four gate images. |
| G5 | Zero real-tool or recording symbols matching the G5 list in ryo and the four gate images. |
| G6 | Installing idiomatic-sh-ryo builds and installs ryo alone and compiles no profiling tool crate. |

G1 and G3 use three pinned passes per arm on fastapi, dagster, hono, ripgrep and root. Smaller crates and std still
count in TOTAL. The four gate binaries are tm, vec, vec_ts and vec_rust. G6 checks the normal dependency tree for
idiomatic-sh-ryo-profile, crabgrind, perf-event2, tracing-chrome and dhat (all absent), the manifest for exactly one
binary and no profiling feature, sources for zero ryo_profile references and the binary for zero adapter symbols.
The separate tools package owns ryo-profile. The two-workload per-step landing line in 6.9 also applies.

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| Measured services and use cases | Generic collaborators and kit (REQ-PAT-19) | Composition roots in 6.7 |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| Store, dictionary, clock, scheduler, another service or measuring tool | Through `new` (6.7, 6.9) |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| A cargo feature or runtime tool list that picks what to measure | The `Instruments` adapter passed through `new` |

| Measuring point | Where | Rows in / out |
|---|---|---|
| Approved typed point | At the listed method or phase outside inner loops | Existing counts |

Places with deliberately no point: every per-cell, per-row, per-element and per-token loop (6.9, REQ-PAT-21).

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Call-local loans | Lend dictionary and writers only (6.7) | Accepted | Build 139 writes into the worker's run. |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| None. | | |

## QA checklist

- [ ] Which caller needs each public operation? [Interface ownership](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Tastemaker placements](tm-entries.md#55-package-placements)
- [ ] Can I replay a real fixture with just this package? [Replay contract](profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](QA-DOCS.md#current-review-evidence)

[How to record this review](REVIEW-CHECKLIST.md#accepted-feedback-review).
