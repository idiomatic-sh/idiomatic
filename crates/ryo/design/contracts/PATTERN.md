# One pattern for every crate: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.107 | One pattern of design primitives for every crate | closed |
| ryo-fmx3.1.13.23.4.114 | The injection rule applied to execute, project, screen, lint and the operators' run inputs | closed |
| ryo-fmx3.1.13.23.4.116 | Hot data never copied outside the store, enforced | closed |
| ryo-fmx3.1.13.23.4.166 | Every crate measurable by every tool (review checklist section N) | open |
| ryo-fmx3.1.13.23.4.171.3 | This page in the spec template | open |

## 1. Purpose

Every Ryo crate is built to one pattern, so any crate reads like any other and any part can be rewritten or swapped
quickly. This page states that pattern: how logic is cut into concepts, how files and directories are named, how
dependencies are injected, how hot data stays in the store, how every service is measured, and how semantic analysis
stays possible. Each crate's `spec.md` applies it; Tastemaker enforces it (`tm-entries.md` section 5).

## 2. Scope

| In | Out |
|---|---|
| File and directory layout, interface shape, dependency injection, the no-copy rule, measurement seams | What each crate does (its `spec.md`); which mechanisms each crate moves (`mechanisms.md`) |

## 3. Definitions

| Term | Meaning |
|---|---|
| Concept | A directory holding one interface (`interface.rs`) and its implementation (`service.rs`). |
| Primitive | A file role from 6.2; every file is named by its primitive. |
| Contract concept | A concept whose interface another crate implements; it has no `service.rs`. |
| Edge | The SDK or the command line: the only code that names concrete types and composes services. |
| Crossing | One call across an interface; counted per set, file, step, request or cell. |
| Static dispatch | A call through a generic type parameter, resolved and inlined at compile time (as opposed to `dyn`). |
| Worker scratch | The per-thread state a worker opens: its store and its dictionary layer. |
| Lend | Pass a `&mut` borrow to a callee for one call; the callee never keeps it. |
| `Instruments` | The one measuring trait in `ryo_measure`; `InstrumentsOff` is its no-op implementation. |
| Build 139 | The reference build of today's engine, commit `2a207464c`. |
| nu-hex | The hexagonal layout (inbound, application, outbound) used by every non-domain crate. |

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
// ryo_measure (domain/measure)
/// The measuring seam every measurable service takes through `new`, so tools are injected, never compiled in.
pub trait Instruments: core::clone::Clone + core::marker::Send + core::marker::Sync + 'static {
    /// What `enter` hands to `leave`; `Unmeasured` (zero-sized) for `InstrumentsOff`, so an off point costs nothing.
    type Start;                                            // Unmeasured for InstrumentsOff
    /// Starts a measured point and returns its start, so every tool sees the same span.
    fn enter(&self, point: PointName) -> Self::Start;
    /// Close each span once on its originating thread, innermost first, including refusals and early returns.
    /// Ends the point begun by `enter`, with the rows it consumed and made, so rates per row can be reported.
    fn leave(&self, start: Self::Start, rows_in: RowsIn, rows_out: RowsOut);
    /// Counts one named answer at a point (found, missing, refused), so answers that matter show in the counts.
    fn outcome(&self, point: PointName, outcome: OutcomeName);
}
/// A stable dotted point name, with two or more components; the enum lives in types.rs and point constants in constants.rs.
pub struct PointName(&'static str);
/// Rows a point consumed; a named count, never a bare integer.
pub struct RowsIn(u64);
/// Rows a point made; a named count, never a bare integer.
pub struct RowsOut(u64);
/// A counted answer's name, a constant of the concept's `constants.rs`, never a literal at a call site.
pub struct OutcomeName(&'static str);
// InstrumentsOff: every tool off; compiles away.

// ryo_profile (outbound/profile): one adapter per tool, built by a factory
/// A real measuring tool: an `Instruments` adapter supplying METER rows to the edge.
pub trait InstrumentsPort: ryo_measure::Instruments {
    /// The tool's METER rows in point order, for the edge to print.
    fn lines(&self) -> MeterLines;
}
/// Builds the clock adapter (thread CPU and wall per point); the other single-tool factories follow the same shape.
pub fn clock() -> impl InstrumentsPort;          // also allocations, counts, trace, instructions,
/// Combines clock, counts, trace, hardware and run counters for the profiler.
pub fn on(file: TraceFile) -> impl RunClocksPort;
```

### 5.3 Factories (how an edge builds it)

```rust
// Form A: up to three collaborators, each a type parameter bounded by its interface
impl<S: Syntax, I: Instruments> ParseService<S, I> {
    /// Takes the syntax and the instruments once, at construction, as every service does.
    pub fn new(syntax: S, instruments: I) -> Self;
}

// Form B: one environment trait names the collaborators; the edge names one marker type
/// Names the scan's collaborators in one trait (form B), so the service has one type parameter and the edge one marker type.
pub trait ScanEnv: Send + Sync {
    /// The injected store factory that makes each worker's store on its own thread.
    type Stores: ryo_table::StoreFactory;
    /// The screen that decides which rules can match a file before they run.
    type Screen;
    /// The operators' run that executes a prepared plan's steps on one file.
    type Run;
}
/// The per-file scan use case, generic over its environment so a test injects fakes.
pub struct ScanUseCaseImpl<E: ScanEnv> { /* .. */ }

// Form C: dyn at a boundary crossed once per call or per file
// Arc<dyn SchedulerPort>, Arc<dyn LanguagePort>, &mut dyn TableFill
```

### 5.4 Key types

```rust
/// A stable dotted point name, with two or more components; the enum lives in types.rs and point constants in constants.rs.
pub struct PointName(&'static str);
/// Rows a point consumed; a named count, never a bare integer.
pub struct RowsIn(u64);
/// Rows a point made; a named count, never a bare integer.
pub struct RowsOut(u64);
/// A counted answer's name, a constant of the concept's `constants.rs`, never a literal at a call site.
pub struct OutcomeName(&'static str);
```

## 6. Requirements

Other pages cite "PATTERN.md section N" and "PATTERN.md rule N": section N is subsection 6.N below, and rule N is rule N
of 6.1.

### 6.1 The rule in four lines

1. Logic is a **concept**: a directory holding one interface (`interface.rs`) and its implementation (`service.rs`).
2. Every file is named by its **primitive** (6.2). Concepts, values and items are **directories**; no file carries a
   concept's name except Rust's module file `<dir>.rs` beside its directory, which holds only `mod` lines.
3. **Dependencies are injected at construction** (6.7). A service takes its long-lived collaborators in `new`;
   per-worker state is made from an injected factory; a method takes only the entity it acts on plus what its caller
   lends it for that one call; only edges name concrete types; tests inject a fixture of the same interface.
4. A domain crate is only concepts. Application, outbound and inbound crates are the same concepts plus use cases, ports
   and adapters (nu-hex), because they touch the outside.

| Id | Requirement | Verified by |
|---|---|---|
| REQ-PAT-1 | Every file MUST be a primitive or a companion of 6.2. | `python3 checks/check-files.py` (review check D2) |
| REQ-PAT-2 | A library crate MUST NOT name a concrete collaborator, expose a store getter or take a store argument; dependencies MUST go in at `new`. | `python3 checks/check-di.py` (review check C2) |
| REQ-PAT-3 | A domain crate MUST NOT contain inbound, outbound, application or adapter directories. | Tastemaker `idiomatic.arch/domain@0.1.0` |

### 6.2 The primitives (files)

| File | DDD name | May hold | Example (path under `crates/domain/`) |
|---|---|---|---|
| `interface.rs` | The concept's contract (in hex terms, an in-process port) | Exactly one `pub trait`, named the UpperCamelCase of its directory, a plain noun or verb (no `UseCase`, `Port`, `Item`, `Interface` suffix); the traits its associated types, supertraits or bounds name; no default bodies, no free function | `idiomatic-sh-ryo-symbols/src/intern/interface.rs` |
| `service.rs` | Domain service (the implementation) | The `impl <Interface> for X` blocks, X being the concept's `<Dir>Service` struct (stateless, or holding collaborators as type parameters) or a value of the concept; private free functions; the `macro_rules!` that expand the concept's collection; the one `<Dir>Env` trait of form B (6.7). No I/O, no `pub fn` outside an impl, no other trait, no enum | `idiomatic-sh-ryo-ryoql/src/syntax/service.rs` (the winnow grammar) |
| `types.rs` | Plain data | Structs with public fields, enums, newtypes; derives and trait impls (`From`, `Display`); no inherent `impl`, no `Option`, no bare `bool` / integer / `str` / tuple | `idiomatic-sh-ryo-table/src/tables/types.rs` |
| `value.rs` | Value object, or aggregate root when it guards invariants over parts it owns | One struct with private fields and its inherent methods (its behaviour and checked construction: `TryFrom`, `try_new`), in `<concept>/<value>/value.rs` | `idiomatic-sh-ryo-symbols/src/intern/dictionary/value.rs` |
| `constants.rs` | Named constants | `pub const` items with typed values; no literal sits in code | `idiomatic-sh-ryo-tree/src/tree_read/constants.rs` |
| `errors.rs` | The concept's failure | Exactly one enum `<Name>Error` and its `Display` / `From` impls; a value directory may have one for its checked construction | `idiomatic-sh-ryo-table/src/tables/errors.rs` |
| `item.rs` | One member of a collection (one of N implementations of one shape) | The item's struct and its `impl <Collection>Item for` it (or the trait of another crate the collection names) | `idiomatic-sh-ryo-relations/src/catalog/collections/relations/syntax_child/item.rs` |
| `<dir>.rs` | Rust's module declaration | Only `mod` / `pub mod` lines and the `cfg` on them | `idiomatic-sh-ryo-symbols/src/intern.rs` |

```rust
// interface.rs: one trait, named after its directory, no default bodies
/// Gives a text its run-wide number, adding it when new, so every crate compares texts by number.
pub trait Intern: Lookup {
    /// Returns the text's number, adding the text when it is new.
    fn intern(&mut self, text: TextBytes<'_>) -> TextId;
    /// Adds a text before the run starts, so the frozen base holds the words every worker needs.
    fn reserve(&mut self, text: TextBytes<'_>) -> TextId;
}

// service.rs
/// The winnow grammar behind `Syntax`; a unit struct because it holds no state.
pub struct SyntaxService;
impl Syntax for SyntaxService { /* the winnow grammar */ }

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
pub const KIND_LIMIT: Count = Count(1024);

// errors.rs
/// The table concept's one failure enum.
pub enum TableError {
    /// A shape was asked for a column name it does not have.
    NoSuchColumn {
        /// The name that was asked for.
        name: ColumnName,
    },
}

// item.rs
impl RelationsItem for SyntaxChild { /* .. */ }

// intern.rs (module file)
pub mod interface; pub mod service; pub mod dictionary;
#[cfg(test)] mod service_test;
```

Companions, not primitives:

| Companion | Holds |
|---|---|
| `<primitive>_test.rs` | The tests of the file beside it (`service_test.rs`, `value_test.rs`, `item_test.rs`) |
| `fixtures.rs`, `fixtures/` | Under the `fixtures` feature: a fixture implementing the concept's interface |
| `fixtures/contract.rs` | For a contract concept: the cases every implementer runs |
| `src/lib.rs` | The concept `mod` lines and the flat `pub use` of what the listing names |

DDD's other two building blocks: a **factory** is a value's checked construction or a service's `new`; a **repository**
is an outbound port, so it never appears in a domain crate.

### 6.3 Directories

| Directory | Path | Required files | Optional |
|---|---|---|---|
| Concept | `src/<concept>/` (snake_case noun or verb; the interface's name in snake_case) | `interface.rs`, `service.rs` | `types.rs`, `constants.rs`, `errors.rs`, values, `collections.rs` + `collections/` |
| Contract concept | as a concept (the store implements `ryo_table::Tables`; a language implements `ryo_relations::RowWriter`) | `interface.rs`, `fixtures/contract.rs`; no `service.rs` | as a concept |
| Value | `src/<concept>/<value>/`, with module file `<value>.rs` beside it | `value.rs`, `value_test.rs` | `errors.rs` |
| Collection | `src/<concept>/collections/<collection>/` | `interface.rs` with `<Collection>Item` (absent when the items implement another crate's trait); one item directory each | `types.rs`, `errors.rs`, `fixtures/contract.rs` |
| Item | `.../collections/<collection>/<item>/` | `item.rs`, `item_test.rs` | `constants.rs` |

Never in a domain crate: `inbound/`, `outbound/`, `application/`, `adapters/`, `use_cases/`, `domain/`, `factory.rs`,
`use_case.rs`, `adapter.rs`, `schemas.rs`, or a catch-all name (`common`, `utils`, `shared`, `helpers`).

```text
crates/domain/idiomatic-sh-ryo-symbols/src/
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
    ├── interface.rs        # pub trait Intern: Lookup { intern, reserve }
    ├── service.rs          # impl Intern for Dictionary
    ├── service_test.rs  # the service's tests, beside it
    ├── dictionary.rs  # module file: `mod` lines only
    └── dictionary/{value.rs, value_test.rs}  # files of this value or concept
```

### 6.4 Which namespace uses which crate spec

| Namespace | Crate spec | Inside |
|---|---|---|
| `crates/domain/*` (table, tree, symbols, relations, operators, ryoql, plan, programs, measure) | `idiomatic.arch/domain@0.1.0` | Concepts only (`idiomatic.arch/concept@0.2.0`, which places collection and item); imports only other domain crates |
| `crates/application/*`, `crates/outbound/*`, `crates/inbound/*` | `idiomatic.arch/nu-hex` | The same concepts under `src/domain/`, plus `src/inbound/use_cases/`, `src/outbound/<port>/` with adapters, and `src/application/<operation>/` |
| `crates/languages/*` | `idiomatic.ryo/language@0.5.0` | Its walk and project contracts of `ryo_language`, its collections, its syntax adapter |
| `crates/edges/idiomatic-sh-ryo-sdk` | `idiomatic.arch/sdk` | Resources re-exporting the inbound crates' surface |
| `crates/edges/idiomatic-sh-ryo` | `idiomatic.arch/cli` | The command tree and the compositions |

Every crate also carries `idiomatic.arch/crate` and its `internal-package-allowlist`.

### 6.5 The five interface tests

Each interface's "why this shape" line answers all five.

| # | Test | Passes when |
|---|---|---|
| 1 | Callers | It offers what its callers ask for, listed by name, and nothing more. |
| 2 | Crossing | It is crossed once per set, file, step or request, never per cell, except a per-cell read that static dispatch inlines (`TableRead::cell`, `ColumnRead::at`, `TreeRead::kind_of`), measured by the table spike. |
| 3 | Fixture | A caller's test gets one in a few lines: a fixture implementing the trait, or the real value built by a few calls when it is pure and cheap. |
| 4 | Second backend | A named, plausible second implementation could replace the first without changing a caller (a columnar or packed table; a frozen or layered dictionary; a winnow or hand-written parser). |
| 5 | Words | No `Option`, no bare primitive, no layout word (`cols`, `cells`, `Vec<Vec<u64>>`) in any signature. |

### 6.6 Generic, never `dyn` on a hot path

| Id | Requirement | Verified by |
|---|---|---|
| REQ-PAT-4 | A caller MUST hold an interface as a type parameter, and a service MUST hold its collaborators the same way. | Stub compile; review |
| REQ-PAT-5 | `dyn` MUST appear only where a sheet records the crossing as per column or per request and names it (`&mut dyn TableFill`, one call per filled column, at the language boundary). | Tastemaker `static-domain-interfaces` |
| REQ-PAT-6 | An interface method MUST NOT have a default body, so adding a method breaks every implementer until it answers. | Tastemaker `no-default-trait-methods` |

```rust
/// Runs one plan node over the file's buffers and inputs; generic over the store, so per-cell reads inline.
fn run(&self, /* .. */ buffers: &mut FileBuffers<S>, inputs: &mut impl PlanInputs /* .. */);  // on Run<S: Tables>
/// Parses rule and query text; holds its syntax and instruments as type parameters (form A), so both are swappable.
pub struct ParseService<S, I> { /* .. */ }   // impl<S: Syntax, I: Instruments> Parse for ParseService<S, I>
```

A `dyn` reader cost +0.7% instructions on dagster in the table spike; everything else is static.

### 6.7 Injection

Dependency injection makes testing easy and lets the store be swapped without contract changes. The three forms were
measured by a compile-only prototype (`di-prototype/`); this rule applies to execute,
project, screen, lint and the operators' run inputs.

| Form | When | How | Example |
|---|---|---|---|
| **A** generic parameters (default) | A service with up to three long-lived collaborators, none another crate's service | Each goes in at `new` and is held as a type parameter bounded by its interface; no bound on the struct, the impls state it | `ParseService::new(syntax: S, instruments: I)` (`ryo_ryoql`) |
| **B** one environment trait | A service holding another crate's service, or more than three collaborators | `<Name>Env: Send + Sync` names the collaborators as associated types; the service has one parameter `E: <Name>Env`; the trait sits beside the struct it parameterises (`use_case.rs`, or a concept's `service.rs`: `LoadEnv`, `LowerEnv`, `SyntaxEnv`, `CheckEnv`; Tastemaker `env-beside-struct`); the edge names one marker type that implements it, a test its own | `ScanUseCaseImpl<E: ScanEnv>` (`Stores`, `Screen`, `Run`), `LintUseCaseImpl<E: LintEnv>` (`Scan`, `Receive`, `CrossFile`), `LowerService<E: LowerEnv>`, `CrossFileUseCaseImpl<E: CrossFileEnv>` |
| **C** `dyn` | A boundary crossed once per call or per file, or a type unknown at build time | `Arc<dyn <Name>Port>` or `&mut dyn` | `Arc<dyn SchedulerPort>`, `Arc<dyn LanguagePort>`, `&mut dyn TableFill` |

```rust
// Form B: the environment names the collaborators; the edge names one marker type.
/// Names the scan's collaborators in one trait (form B), so the service has one type parameter and the edge one marker type.
pub trait ScanEnv: Send + Sync {
    /// The injected store factory that makes each worker's store on its own thread.
    type Stores: ryo_table::StoreFactory;
    /// The screen that decides which rules can match a file before they run.
    type Screen;   // the screen use case
    /// The operators' run that executes a prepared plan's steps on one file.
    type Run;      // the operators' run
}
/// The per-file scan use case, generic over its environment so a test injects fakes.
pub struct ScanUseCaseImpl<E: ScanEnv> { /* .. */ }

// Per-worker state comes from the injected factory, on the worker's thread.
// ScanWorkers::open(inputs, share) -> ScanScratch
// FileBuffers::open(&stores, share)
```

| Id | Requirement | Verified by |
|---|---|---|
| REQ-PAT-7 | A worker's store and dictionary layer MUST NOT be held by a service or passed as an argument; the service MUST hold a `Sync` factory (`ryo_table::StoreFactory`, injected at `new`) and make them on the worker's thread into the worker's scratch. The store asks no `Send`, so the compiler keeps it on that worker. | `checks/check-di.py`; stub compile |
| REQ-PAT-8 | A method MUST take only what it acts on (the file, the hand-over, the run) and, on a per-worker path, the worker's scratch; never a store, a factory or a dictionary layer as an argument of its own, except a lend within one call (REQ-PAT-9). A method MUST NOT be generic over the store: the store type is fixed by the injected factory (`Self::Store`) or by a trait's own parameter (`Run<S>`, `ReceiveUseCase<S>`). | `checks/check-di.py` |
| REQ-PAT-9 | Within one call, the worker's dictionary (`&mut Dictionary`, or `&mut impl Intern` in a domain call that interns) and its store writers (`&mut dyn TableFill`, one per filled relation) MAY be lent to a callee, and the callee MAY pass them down that call's own chain (to the callee it calls); no callee MUST keep them (no field, no borrowing return value, no clone), and none MUST hand them to another thread. | Tastemaker; review checklist C2 |
| REQ-PAT-10 | The worker's store MUST NOT be lent: it enters operators only through the injected `StoreFactory` (`FileBuffers::open`); `FileBuffers::store` is `pub(crate)`, reached by `run` inside operators; everyone else uses the buffers' calls `prepare`, `write`, `read`, `answers`, `pack`, `population`, `release`. Review checklist C2 and `checks/check-di.py` hold this for every crate. | `checks/check-di.py` |
| REQ-PAT-11 | A scratch MUST lend its owner only its dictionary, shared (`ScanScratch::symbols`); it has no `store` or `parts` call. | `checks/check-di.py` |
| REQ-PAT-12 | Only the SDK's and the command line's compositions MUST name `ryo_store::Stores`, the `Env` marker types and the services' concrete parameters; a library crate MUST NOT depend on an implementation of its own collaborators, not even as a dev-dependency. | Tastemaker; `checks/dataflow.py` |
| REQ-PAT-13 | A collaborator called per file or per cell MUST be form A or B, never `dyn`: a `dyn TableRead` cost +0.28% on fastapi and +0.67% on dagster, over the gate's +0.2%. Tastemaker's `use-case-ports` in its generic form admits it; execute's and lint's decision 7 follow from this rule. | Tastemaker `use-case-ports` (tm-entries.md section 4) |

The callers that are lent the dictionary or the writers, as build 139 writes into the worker's run: `HostTables::fill`,
`ProjectTables::file_tables`, programs' `Bind::bind` (which lends the dictionary on to operators' `Prepare::prepare`
within its call, as build 139's `bind` and `ReaderPlan::add` write into one `Run`, check_session.rs:979-981), the
screen's `prepare_screens`, operators' `prepare`. The lender is the owner of the worker's scratch (execute's `open` and
`scan`).

### 6.8 Hot data stays in the store

The store is injected and swappable, so hot data must never be copied out of it. **The rule:** outside `table` and
`store`, a cell is read in place and never copied into anything else.

| Id | Requirement |
|---|---|
| REQ-PAT-14 | A reader MUST borrow the table and be `Copy`; a cursor MUST be `Copy`. |
| REQ-PAT-15 | A table handle MUST share its cells: `Clone` is a handle, not a deep copy. |
| REQ-PAT-16 | A method outside `table` and `store` MUST NOT return, take or keep an owned list of cells. |
| REQ-PAT-17 | The one owned cell list MUST be the fill's: the store's own spare, lent by `TableFill::take` and handed back by `TableFill::column`. The keyed antijoin reads its probe keys by cursor; there is no `column_into`. |
| REQ-PAT-18 | The screen's copy MUST be written into a store table and lent (`ScreenFile::facts` lends a reader). |

```rust
/// The store's contract: how tables are prepared, written, read, packed and released, in logical words only, so the store can be swapped.
pub trait Tables {
    /// A borrowed, `Copy` reader of one table, read per cell statically.
    type Reader<'t>: TableRead + Copy;
    /// Lends a reader of a table without copying it.
    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t>;
    // ..
}
// ColumnRead: Copy;  PlanInputs::Input<'a>: TableRead + Copy;  ScreenFile::Reader<'r>: TableRead + Copy
```

The five layers that hold the rule, cheapest first:

1. **Shapes the compiler holds.** The `Copy` reader bounds above; no `dyn` on a domain interface (6.6). The stub check
   type-checks them (`checks/stub-workspace.py`), and clippy's `clone_on_copy` refuses a cloned reader.
2. **The api.txt gate.** Each built crate's generated listing equals its `api.txt` (BUILD.md), so these are the
   shapes that ship.
3. **Tastemaker.** `no-cell-copies`, outside table and store: no owned cell list sits in a type; a local cell list holds
   only cells it makes and ends in the store; nothing lent is cloned, turned into a vector or collected; no reader is
   collected by iteration. `test-only-features` keeps the counters and fixtures out of release (tm-entries.md section
   6).
4. **Contract tests.** A counting global allocator proves allocations are independent of the cell count N, in execute's
   `scan`, project's cross-file run, the screen and every store's contract cases. Crossing counters (under the test-only
   `fixtures` and `crossings` features) prove per file that `owned_cell` is 0 and `fact_cell + fact_at` equals the cells
   read. See table 6e, store 6, execute 6n, project 6n and screen 6.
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
| `InstrumentsTraceAdapter` | `trace()` |
| `InstrumentsInstructionsAdapter` | `instructions()` |
| `InstrumentsSamplesAdapter` | `samples()` |
| `InstrumentsHeapSnapshotAdapter` | `heap_snapshot()` |
| `InstrumentsHardwareAdapter` | `hardware()` |
| `InstrumentsRunCountersAdapter` (build 139's printed run clocks) | `run_counters()` |
| `InstrumentsOnAdapter` (clock, counts, trace, hardware, run counters) | `on(trace_file)` |

| Id | Requirement | Verified by |
|---|---|---|
| REQ-PAT-19 | Every service that does measurable work (every `<Concept>Service` and every use case's `<Name>Impl` in an engine crate) whose interface is crossed per file, step, worker or request MUST take `I: ryo_measure::Instruments` through `new`, generic (form A, or an associated type of its environment in form B; never `dyn`), and keep it. Children get theirs from the edge that composes them. A unit service crossed per element takes none. | Tastemaker `service-takes-instruments`; `checks/profiling.py static` |
| REQ-PAT-20 | A crate MUST name its points in one `<Crate>Point` enum in its `types.rs`, each mapped to a stable `PointName`, and call `self.instruments.enter(point)` and `leave(start, rows_in, rows_out)` at each public method and each phase, stage, kernel or function worth seeing. No string literal at a call site. A point passes the counts the code already holds; it never calls to compute a count only for `leave` (domain/measure spec.md section 8). | `checks/profiling.py static` |
| REQ-PAT-21 | A point MUST NOT sit inside a per-cell, per-row, per-element or per-token loop; the sheet says so in one line per such place, and that work is measured out of process by crate (profiling.md rule 5). A per-step point (about 1 µs per kernel run) is allowed; its brief carries the gate line "+0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff". | `checks/profiling.py static`; the gate |
| REQ-PAT-22 | The product and every gate image MUST compose `InstrumentsOff` (`InstrumentsOff::new()`; run counters off too; no real tool linked): the `ryo` binary, `Linter::new`, every gate image. | G6: the `ryo` binary links no `ryo_profile` code |
| REQ-PAT-23 | Real tools MUST live only in the published crate `idiomatic-sh-ryo-profile` (`ryo_profile`), opted into by a caller: an SDK user passes an adapter to `Linter::instrumented`; the tools package's binary `ryo-profile` (`tools/profiler`) passes `on(..)` or the one adapter `--tool <name>` names, and its `ryo-profile-alloc` a dhat adapter; the `*_metered` images pass an adapter in their `main`. There is no cargo feature and no runtime tool list. | Tastemaker `instruments-composed-at-edge` |
| REQ-PAT-24 | An engine crate MUST NOT import `ryo_profile` or call a clock, an allocator counter, a tracing span or a profiler itself. Build 139's printed clock keys are `InstrumentsRunCountersAdapter` readings at the owning crates' points, so execute's `ScanClocks`, the scheduler's `ChildCpu` and project's `workers_cpu` do not exist. | Tastemaker `no-local-timing` (tm-entries.md section 10) |
| REQ-PAT-25 | A part worth swapping on its own (a kernel collection, a set of checks, a phase, a stage, a pool, a parse or a fill strategy) MUST be injected through `new` as a generic collaborator, never built privately. A part stays private only when it is per cell, row, element or token, and the sheet says so in one line. Each crate's list is in its `spec.md` section 9. This changes seams, not mechanisms. | Review checklist section N |
| REQ-PAT-26 | G1: instructions per crate MUST be +0.2% or less against build 139 with `InstrumentsOff`. G5: 0 real-tool symbols in `ryo`, `tm`, `vec`, `vec_ts` and `vec_rust`. | The gate (`gate-nocopy.md`); review checklist section N holds each crate to every measure |

### 6.10 Semantic analysis is not boxed out

Ryo does no semantic analysis yet, but no contract may prevent it. Owner: "the point is to not box us out of it".
Every crate is held to REVIEW-CHECKLIST.md section M (M1 to M5).

| ID | Requirement | Verified by |
|---|---|---|
| REQ-PAT-27 | A new family of semantic relations (types, resolved references, call targets) MUST enter through the catalog or a language's declarations, with no change to any crate's contract shape; nothing MUST assume the parser fills a relation, that facts are per file only, or that no phase runs before the per-file one; nothing semantic MUST be folded or dropped. | Review checklist section M |

A lint call runs three phases, each moved from build 139: `project_population` (0) reads the manifests and the layout
into project-scope relations once, before the first file; `scan` (1) walks each file once, fills relations on demand
and sends the file's notes to `CrossFileSink::notes`; `cross_file` (2) gives the project readers every file's notes
(`ProjectToRead.notes`) and runs the `ProjectOnly` and `Split` rules. Whole-program facts reach rules from the
manifests before the files and from every file's notes after them.

A pass before the per-file phase is a `scan` with no enabled rules (notes are sent even when no rule runs), then phase
0 with those notes, then phase 1:

| Crate | Change |
|---|---|
| inbound/lint | Orders the extra pass: an internal step over `LintEnv::Scan` (its promise 4 reads "once per pass"). |
| application/project | Takes the notes in `project_population`: one field on `ProjectInputs`, handed into `ProjectToRead.notes`. |
| domain/plan, domain/operators | Only if rules make the whole-program facts: `RuleCut` and `RunPhase` each gain a variant. Both are named enums. |
| every other crate | Nothing. |

A relation backed by another library (a type checker) takes one of three routes, and in each the walk, fill, screen,
operators, store, symbols and table contracts, the catalog's shape, the cache and the edges stay unchanged:

| Route | How |
|---|---|
| Per file, in the language | A checker goes behind `Fillers::expression_type` and keeps its answer in the language's own `Fillers::File`; coverage stays `Answers`, supply `Filled`. |
| Project scope, in the project reader | A new relation (scope Project, notes Needed) is one item in relations and one `NotYetRead` line per language, filled by `ProjectUseCase::project` through `dyn RowWriter`; a `Repository::Disk` checker lists what it read in `Resolved.consulted`. |
| From the host | Tastemaker runs any checker and passes rows as a `HostRelation`. |

Known limits, each a later additive change: a host cell is only File, Number or Text (`HostKind`), so a host-run
checker cannot point at a node or span; a project relation with a node or span column is not lent per file, so such
rules run in `cross_file`; no `WalkRequest` field lends the project reader's `Resolved<Derived>` to the walk. A pass
before the per-file phase reads each file twice, so adding one needs its own gate figures and is an owner decision.

## 7. Behaviour

```gherkin
Feature: file names are primitives
  Scenario: a file carries a concept's name
    Given a domain crate has src/intern/dictionary.rs holding a struct
    When python3 checks/check-files.py runs
    Then it reports the file, since only mod lines may sit in a module file

  Scenario: a catch-all directory
    Given a domain crate has src/utils/
    When Tastemaker checks the crate
    Then it reports a violation

Feature: injection
  Scenario: testing a service with fixtures
    Given ScanUseCaseImpl::<TestEnv>::new(fake_screen, fake_run, RecordingStores)
    When the test opens a worker and runs one scan
    Then it reads what the fixtures recorded
    And the test is about seven lines, in form A or B alike

  Scenario: a store passed as an argument
    Given a library method takes "&mut S" where S: Tables
    When python3 checks/check-di.py runs
    Then it reports the method

  Scenario: a lent dictionary kept
    Given a callee stores the "&mut Dictionary" it was lent in a field
    When the crate compiles under review
    Then review checklist C2 fails the crate

Feature: hot data stays in the store
  Scenario: allocations do not grow with the cells
    Given execute's scan runs on a file of N cells under the counting allocator
    When N doubles
    Then the allocation count is unchanged

  Scenario: no owned cells
    Given a file is scanned with the crossings feature on
    Then owned_cell is 0
    And fact_cell + fact_at equals the number of cells read

Feature: measurement is chosen at the edge
  Scenario: the product binary
    Given the ryo binary is built in release
    Then it passes InstrumentsOff to every service
    And it contains 0 ryo_profile symbols

  Scenario: measuring one tool
    Given the ryo-profile binary is run with "--tool clock"
    When it lints a project
    Then it passes the clock adapter to every service's new
    And prints one METER row per point

  Scenario: a timer inside an engine crate
    Given an engine crate calls std::time::Instant::now()
    When Tastemaker checks the crate
    Then no-local-timing reports a violation
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| Per-cell reads inlined | Every caller of `TableRead`, `ColumnRead`, `TreeRead` | Generic parameters, no `dyn` (6.6); a `dyn` reader cost +0.7% on dagster, a `dyn TableRead` +0.28% on fastapi and +0.67% on dagster |
| No cell copies | Everywhere outside `table` and `store` | `Copy` readers and shared handles (6.8) |

| Mechanism it must not change | Why |
|---|---|
| Build 139's mechanisms, moved behind the contracts | The pattern changes seams, not mechanisms (`mechanisms.md`) |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| Instructions per crate | measured beside the new tree | +0.2% or less |
| Peak memory | measured beside the new tree | Build 139 or better, beyond its measured noise floor (`gate-outcome.md`) |
| Callgrind allocator calls per bench | measured beside the new tree | +0.5% or less |
| Counter or fixture symbols in a release image | measured beside the new tree | 0 |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| Every `<Concept>Service::new` and use case `<Name>Impl::new` | Its collaborators as type parameters (form A) or one `E: <Name>Env` (form B), and `I: Instruments` | sdk, cli |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| A store, a dictionary layer, a clock, a scheduler, another crate's service, a measuring tool | Through `new` (6.7, 6.9) |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| A cargo feature or runtime tool list that picks what to measure | The `Instruments` adapter passed through `new` |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `<crate>.<point>` (two or more components) | Each public method, phase, stage, kernel or function worth seeing | yes |

Places with deliberately no point: every per-cell, per-row, per-element and per-token loop (6.9, REQ-PAT-21).

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Within one call, may the dictionary and the writers be lent to a callee? | Yes, lent within the call, never kept; the store is never lent (REQ-PAT-9, REQ-PAT-10) | Accepted | Build 139 writes into the worker's run this way; the store stays injected |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| None. | | |
