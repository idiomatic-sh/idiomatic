# One pattern for every crate

STATUS: drafted 28 Nov 2026, bead ryo-fmx3.1.13.23.4.107 phase A; not reviewed. Owner, 28 Nov: "i want us to have a pattern
everywhere"; "file names are design primitives"; "sitting the logic behind an interface (trait) IS a good idea".
Applied per crate in `domain-interfaces.md`; the spec that enforces it is drafted in `tm-entries.md` section 5.
DI 28 Nov (bead ryo-fmx3.1.13.23.4.114): rule 3 is the injection rule (section 7), taken from di-prototype.md section 6.
NOCOPY 28 Nov (bead ryo-fmx3.1.13.23.4.116): section 8, hot data stays in the store, and the five layers that enforce it.
PROFILING 29 Nov (bead ryo-fmx3.1.13.23.4.166): section 9, every service takes the injected instruments kit, and every part worth swapping is injected. [changed: PROFILING 29 Nov: section 9 added]

## 1. The rule in four lines
1. Logic is a **concept**: a directory holding one interface (`interface.rs`) and its implementation (`service.rs`).
2. Every file is named by its **primitive** (the table below). Concepts, values and items are **directories**; no file carries a concept's name except Rust's module file `<dir>.rs` beside its directory, which holds only `mod` lines.
3. **Dependencies are injected at construction** (section 7; DI 28 Nov). A service takes its long-lived collaborators in `new` and holds each as a generic parameter bounded by its interface (A); once it holds another crate's service or more than three collaborators, one environment trait `E: <Name>Env` names them (B); `dyn` only at a boundary crossed once per call or per file (C). Per-worker state (the worker's store, its dictionary layer) is made from an injected factory into the worker's scratch. A method takes only the entity it acts on, plus what its caller lends it within that one call (section 7, "lent within one call, never kept"; PICKS 29 Nov, pick 1); only edges name concrete types; tests inject a fixture of the same interface.
4. A domain crate is only concepts. Application, outbound and inbound crates are the same concepts plus use cases, ports and adapters (nu-hex), because they touch the outside.

## 2. The primitives (files)
| file | DDD name | may hold | real example (path under `crates/domain/`) |
|---|---|---|---|
| `interface.rs` | the concept's contract (a domain service's interface; in hex terms an in-process port) | exactly one `pub trait`, named the UpperCamelCase of its directory, a plain noun or verb (no `UseCase`, `Port`, `Item`, `Interface` suffix); its handles (traits its associated types, supertraits or method bounds name); no default bodies, no free function | `idiomatic-sh-ryo-symbols/src/intern/interface.rs`: `pub trait Intern: Lookup { fn intern(&mut self, text: TextBytes<'_>) -> TextId; fn reserve(&mut self, text: TextBytes<'_>) -> TextId; }` |
| `service.rs` | domain service (the implementation) | the `impl <Interface> for X` blocks, X being the concept's `<Dir>Service` struct (declared here; stateless, or holding its collaborators as generic type parameters) or a value of the concept; private free functions; the `macro_rules!` that expand the concept's collection; the one `<Dir>Env` trait of form B (section 7; SURFACE 28 Nov, tm-entries.md 5d). No I/O, no `pub fn` outside an impl, no other trait, no enum | `idiomatic-sh-ryo-ryoql/src/syntax/service.rs`: `pub struct SyntaxService;` and `impl Syntax for SyntaxService` (the winnow grammar) |
| `types.rs` | plain data (the published language of the concept) | structs with public fields, enums, newtypes; derives and trait impls (`From`, `Display`); no inherent `impl`, no `Option`, no bare `bool`/integer/`str`/tuple | `idiomatic-sh-ryo-table/src/tables/types.rs`: `pub struct ShapeColumn { pub name: ColumnName, pub kind: CellKind }` |
| `value.rs` | value object, or aggregate root when it guards invariants over parts it owns | one struct with private fields and its inherent methods: its own behaviour and its checked construction (`TryFrom`, `try_new`); it lives in a value directory `<concept>/<value>/value.rs` | `idiomatic-sh-ryo-symbols/src/intern/dictionary/value.rs`: `pub struct Dictionary { .. }` with `base`, `clear`, `freeze` |
| `constants.rs` | named constants | `pub const` items with typed values; no literal sits in code | `idiomatic-sh-ryo-tree/src/tree_read/constants.rs`: `pub const KIND_LIMIT: Count = Count(1024);` |
| `errors.rs` | the concept's failure | exactly one enum `<Name>Error` and its `Display`/`From` impls; a value directory may have one for its checked construction | `idiomatic-sh-ryo-table/src/tables/errors.rs`: `pub enum TableError { NoSuchColumn { name: ColumnName } }` |
| `item.rs` | one member of a collection (a strategy: one of N implementations of one shape) | the item's struct and its `impl <Collection>Item for` it (or the trait of another crate the collection names) | `idiomatic-sh-ryo-relations/src/catalog/collections/relations/syntax_child/item.rs`: `impl RelationsItem for SyntaxChild` |
| `<dir>.rs` | Rust's module declaration | only `mod`/`pub mod` lines and the `cfg` on them | `idiomatic-sh-ryo-symbols/src/intern.rs`: `pub mod interface; pub mod service; pub mod dictionary; #[cfg(test)] mod service_test;` |

Companions, not primitives: `<primitive>_test.rs` beside the file it proves (`service_test.rs`, `value_test.rs`, `item_test.rs`);
`fixtures.rs` and `fixtures/` (under the `fixtures` feature): a fixture implementing the concept's interface, and for a
contract `fixtures/contract.rs`, the cases every implementer runs. `src/lib.rs` holds the concept `mod` lines and the flat
`pub use` of what the listing names. DDD's other two blocks: a **factory** is a value's checked construction or a service's
`new`; a **repository** is an outbound port, so it never appears in a domain crate.

## 3. Directories
- **Concept** `src/<concept>/` (snake_case noun or verb; the interface's name in snake_case): `interface.rs` + `service.rs`
  required; `types.rs`, `constants.rs`, `errors.rs`, values, `collections.rs` + `collections/` optional.
- **Contract concept**: a concept whose interface another crate implements (the store implements `ryo_table::Tables`; a
  language implements `ryo_relations::RowWriter`). `interface.rs` + `fixtures/contract.rs`; no `service.rs`.
- **Value** `src/<concept>/<value>/`: `value.rs` + `value_test.rs`, optional `errors.rs`; its module file `<value>.rs` beside it.
- **Collection** `src/<concept>/collections/<collection>/`: `interface.rs` with `<Collection>Item` (absent when the items
  implement another crate's trait), optional `types.rs`, `errors.rs`, `fixtures/contract.rs`; one item directory each.
- **Item** `.../collections/<collection>/<item>/`: `item.rs` + `item_test.rs`, optional `constants.rs`.
- **Never** in a domain crate: `inbound/`, `outbound/`, `application/`, `adapters/`, `use_cases/`, `domain/`, `factory.rs`,
  `use_case.rs`, `adapter.rs`, `schemas.rs`, and no catch-all name (`common`, `utils`, `shared`, `helpers`).

```
crates/domain/idiomatic-sh-ryo-symbols/src/
├── lib.rs
├── lookup.rs
├── lookup/
│   ├── interface.rs        # pub trait Lookup { count, find, text }
│   ├── service.rs          # impl Lookup for FrozenDictionary; impl Lookup for Dictionary
│   ├── service_test.rs
│   ├── types.rs            # TextId, TextBytes, TextCount, TextLookup, BodyMatch
│   ├── frozen_dictionary.rs
│   └── frozen_dictionary/{value.rs, value_test.rs}
├── intern.rs
└── intern/
    ├── interface.rs        # pub trait Intern: Lookup { intern, reserve }
    ├── service.rs          # impl Intern for Dictionary
    ├── service_test.rs
    ├── dictionary.rs
    └── dictionary/{value.rs, value_test.rs}
```

## 4. Which namespace uses which crate spec
| namespace | crate spec | inside |
|---|---|---|
| `crates/domain/*` (table, tree, symbols, relations, operators, ryoql, plan, programs) | `idiomatic.arch/domain@0.1.0` (new) | concepts only (`idiomatic.arch/concept@0.2.0`, which places collection and item); imports only other domain crates |
| `crates/application/*`, `crates/outbound/*`, `crates/inbound/*` | `idiomatic.arch/nu-hex` | the same concepts under `src/domain/`, plus `src/inbound/use_cases/`, `src/outbound/<port>/` with adapters, and `src/application/<operation>/` (application-service is a part there, not a crate spec) |
| `crates/languages/*` | `idiomatic.ryo/language@0.5.0` | its walk and project contracts of `ryo_language`, its collections, its syntax adapter |
| `crates/edges/idiomatic-sh-ryo-sdk` | `idiomatic.arch/sdk` | resources re-exporting the inbound crates' surface |
| `crates/edges/idiomatic-sh-ryo` | `idiomatic.arch/cli` | the command tree and the compositions |
Every crate also carries `idiomatic.arch/crate` and its `internal-package-allowlist`.

## 5. The five interface tests (each interface's "why this shape" line answers all five)
1. **Callers.** It offers what its drafted callers ask for, listed by name, and nothing more.
2. **Crossing.** It is crossed once per set, file, step or request, never per cell, except a per-cell read that static
   dispatch inlines (`TableRead::cell`, `ColumnRead::at`, `TreeRead::kind_of`), measured by the table spike.
3. **Fixture.** A caller's test gets one in a few lines: a fixture implementing the trait, or the real value built by a
   few calls when it is pure and cheap.
4. **Second backend.** A named, plausible second implementation could replace the first without changing a caller
   (a columnar or a packed table; a frozen or a layered dictionary; a winnow or a hand-written parser).
5. **Words.** No `Option`, no bare primitive, no layout word (`cols`, `cells`, `Vec<Vec<u64>>`) in any signature.

## 6. Generic, never `dyn` on a hot path
- A caller holds an interface as a type parameter: `fn run(.., buffers: &mut FileBuffers<S>, inputs: &mut impl PlanInputs, ..)` on
  `Run<S: Tables>`; a service holds its collaborators the same way: `pub struct LowerService<C: Compare, R: Catalog, O: OperatorCatalog>`.
- `dyn` only where a sheet records the crossing as per column or per request and names it: `&mut dyn TableFill`, one call per
  filled column, at the language boundary. Everything else is static; a `dyn` reader cost +0.7% on dagster (table spike).
- No interface method has a default body, so adding a method breaks every implementer until it answers (`no-default-trait-methods`).

## 7. Injection (DI 28 Nov, bead ryo-fmx3.1.13.23.4.114; from di-prototype.md section 6)
Owner, 28 Nov: dependency injection "makes testing so much easier"; the store must be swappable without contract changes.
The prototype (`di-prototype/`, compile only) measured the three shapes; this is the rule it recommends, now applied to
execute, project, screen, lint and the operators' run inputs.

| form | when | how | example |
|---|---|---|---|
| **A** generic parameters (default) | a service with up to three long-lived collaborators, none another crate's service | each goes in at `new` and is held as a type parameter bounded by its interface; no bound on the struct, the impls state it | `CrossFileUseCaseImpl<F>::new(language, scheduler, stores: F)`, `LowerService<C, R, O>` |
| **B** one environment trait | a service holding another crate's service, or more than three collaborators | `<Name>Env: Send + Sync` names the collaborators as associated types; the service has one parameter `E: <Name>Env`; the trait sits beside the struct it parameterises (`use_case.rs`, or a concept's `service.rs`: `LoadEnv`, `LowerEnv`, `SyntaxEnv`, `CheckEnv`, SURFACE 28 Nov; rule `env-beside-struct`, tm-entries.md 5d); the edge names one marker type that implements it, a test its own | `ScanUseCaseImpl<E: ScanEnv>` (`Stores`, `Screen`, `Run`), `LintUseCaseImpl<E: LintEnv>` (`Scan`, `Receive`, `CrossFile`) |
| **C** `dyn` | a boundary crossed once per call or per file, or a type unknown at build time | `Arc<dyn <Name>Port>` (or `&mut dyn`) | `Arc<dyn SchedulerPort>`, `Arc<dyn LanguagePort>`, `&mut dyn TableFill` |

- **Per-worker state comes from a factory.** A worker's store and its dictionary layer are never held by a service and
  never passed as an argument: the service holds a `Sync` factory (`ryo_table::StoreFactory`, injected at `new`) and makes
  them on the worker's thread into the worker's scratch (`ScanWorkers::open(inputs, share) -> ScanScratch`,
  `FileBuffers::open(&stores, share)`). The store asks no `Send`, so the compiler keeps it on that worker.
- **Methods take only the entity.** A method takes what it acts on (the file, the hand-over, the run) and, on a per-worker
  path, the worker's scratch; never a store, a factory or a dictionary layer as an argument of their own (except the lend within one call below; PICKS 29 Nov, pick 1), and no method is
  generic over the store (`scan` has no `<S: Tables>`: the store type is fixed by the factory the edge injects, `Self::Store`,
  or by a trait's own parameter, `Run<S>`, `ReceiveUseCase<S>`). Constructors (`new`, `open`) are where dependencies go in.
  A scratch lends its owner only its dictionary, shared (`ScanScratch::symbols`); `ScanScratch::store`, `parts` are gone (RECONCILE 29 Nov, execute's REVIEW 29 Nov item 8). [changed: PICKS 29 Nov (owner: "sure whatever those look fine"; PENDING.md pick 1; screen 9.7, programs 8.10, execute 10.14, operators 5.10): was "The one rule for lending .. is WAITING on the owner"]
- **Lent within one call, never kept** (PICKS 29 Nov, pick 1; owner: "sure whatever those look fine"). Within one call, the
  worker's dictionary (`&mut Dictionary`, or `&mut impl Intern` in a domain call that interns) and the worker's store writers
  (`&mut dyn TableFill`, one per filled relation) may be lent to a callee: `HostTables::fill`, `ProjectTables::file_tables`,
  programs' `Bind::bind`, the screen's `prepare_screens` and operators' `prepare`, as build 139 writes into the worker's run. The
  callee writes through what it is lent and returns; it never keeps it (no field, no value it returns borrows it, no clone).
  The lender is the owner of the worker's scratch (execute's `open` and `scan`); a lent item is never lent on to a third call.
  The worker's store is never lent: it enters operators only through the injected `StoreFactory` (`FileBuffers::open`), the
  buffers own it privately (`FileBuffers::store` is pub(crate), reached by `run` inside operators), and the buffers' owner
  (execute's scratch, every `PlanInputs::fill`, the cross-file run) goes through the buffers' calls that do the store's work:
  `prepare`, `write`, `read`, `answers`, `pack`, `population`, `release` (operators 5.10; owner, 29 Nov: "that should be DI'd in").
  No exemption in REVIEW-CHECKLIST.md C2 or `checks/check-di.py`.
- **Only edges name concrete types.** `ryo_store::Stores`, the `Env` marker types and the services' concrete parameters
  appear in the SDK's and the command line's compositions alone; a library crate never depends on an implementation of
  its own collaborators, not even as a dev-dependency.
- **Generic ports on hot paths.** A collaborator called per file or per cell is form A or B, never `dyn`: a `dyn TableRead`
  cost +0.28% on fastapi and +0.67% on dagster (table spike), over the gate's +0.2%. Tastemaker's `use-case-ports` in its
  generic form (tm-entries.md section 4: a type parameter bounded by a use-case trait or a domain interface) admits it;
  execute's and lint's decision 7 are settled by this rule.
- **Testing.** A test builds the service with fixtures of the same interfaces (`ScanUseCaseImpl::<TestEnv>::new(fake_screen,
  fake_run, RecordingStores)`), opens a worker, runs the call, and reads what the fixture recorded: seven lines in the
  prototype, the same for A and B.

## 8. Hot data stays in the store (NOCOPY 28 Nov, bead ryo-fmx3.1.13.23.4.116)
Owner, 28 Nov: hot data is never copied outside the store "bc we're DIing the store around"; "how can we promise this will
actually be implemented like that". **The rule:** outside `table` and `store`, a cell is read in place and never copied into
anything else.
- A reader borrows the table and is `Copy`, and a cursor is `Copy`.
- A table handle shares its cells: `Clone` is a handle, not a deep copy.
- No method outside `table` and `store` returns, takes or keeps an owned list of cells.
- The one owned cell list is the fill's: the store's own spare, lent by `TableFill::take` and handed back by `TableFill::column`. [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M6): and the keyed antijoin's probe keys, `column_into` into the same spare for one step] [changed: REMOVED 29 Nov (owner, 29 Nov: "unless we can capture this as a tm violation we need to stub it out right now"; mechanisms.md M6 REMOVED): no exception: the fill's spare is the one owned cell list; the keyed antijoin reads its keys by cursor]
- `column_into` and the screen's copy-out are gone (`ScreenFile::facts` lends a reader). [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M6, M16): both stay as build 139 has them, inside the store: `column_into` writes the keyed antijoin's probe keys into the store's spare (REMOVED 29 Nov, owner, 29 Nov: "unless we can capture this as a tm violation we need to stub it out right now": `column_into` is gone, the keys are read by cursor), and the screen's copy is written into a store table (cells the copy makes) and lent]

The five layers that hold it, cheapest first:
1. **Shapes the compiler holds.** `Tables::Reader<'t>: TableRead + Copy` comes from `read<'t>(&self, &'t Table)`.
   `ColumnRead: Copy`, `PlanInputs::Input<'a>: TableRead + Copy` and `ScreenFile::Reader<'r>: TableRead + Copy`. No `dyn`
   on a domain interface (section 6; `static-domain-interfaces`). The stub check type-checks these (stub-compile.md), and
   clippy's `clone_on_copy` refuses a cloned reader.
2. **The api.txt gate.** Each built crate's generated listing equals its `api.txt` (PLAN.md section 9), so the shapes of 1
   are the shapes that ship.
3. **Tastemaker.** `no-cell-copies` covers four things outside table and store. No owned cell list may sit in a type. A
   local cell list holds only cells it makes, and it ends in the store. Nothing lent may be cloned, turned into a vector or
   collected. No reader may be collected by iteration. `test-only-features` keeps the counters and the fixtures out of
   release (tm-entries.md section 6).
4. **Contract tests.** A counting global allocator proves that allocations are independent of the cell count N. It runs
   in execute's `scan`, project's cross-file run, the screen and every store's contract cases. Crossing counters (the table
   spike C's, under the test-only `fixtures` and `crossings` features) prove two things per file: `owned_cell` is 0, and
   `fact_cell + fact_at` equals the cells read. See table 6e, store 6, execute 6n, project 6n and screen 6.
5. **The gate.** Against build 139 (`gate-nocopy.md`):
   - instructions per crate no more than +0.2%;
   - peak memory at build 139 or better beyond its measured noise floor (gate-outcome.md);
   - Callgrind allocator calls per bench no more than +0.5%;
   - no counter or fixture symbol in a release image.

## 9. Every service is measurable, and every part worth swapping is injected (PROFILING 29 Nov, bead ryo-fmx3.1.13.23.4.166; profiling.md)
**SIMPLER and ADAPTERS 29 Nov (owner, 29 Nov:** "yes you've amde it too comoplex simplify it"; then: "the "feature flags" should be different adapters passed in"): the kit of nine slots is gone. `ryo_measure` holds one trait, `Instruments` (`enter`, `leave`, `outcome`), its newtypes and one Off, `InstrumentsOff`, which every default composition passes (the product, every gate image, `Linter::new`, the `ryo` binary). Every real tool is one adapter of the same trait in `ryo_profile` (`InstrumentsClockAdapter`, `InstrumentsAllocationsAdapter`, `InstrumentsCountsAdapter`, `InstrumentsTraceAdapter`, `InstrumentsInstructionsAdapter`, `InstrumentsSamplesAdapter`, `InstrumentsHeapSnapshotAdapter`, `InstrumentsHardwareAdapter`, `InstrumentsRunCountersAdapter`, and `InstrumentsOnAdapter` for every tool): what is measured is decided by the adapter an edge passes to `new`. No cargo feature and no runtime tool list anywhere; the command line package ships two binaries, `ryo` (passes `InstrumentsOff`, links no ryo_profile code) and `ryo-profile` (passes `InstrumentsOnAdapter` or the one adapter `--tool <name>` names); the `*_metered` images pass an adapter in their `main`. Build 139's printed clock keys are `InstrumentsRunCountersAdapter`' readings at the owners' points (no engine crate reads a clock; execute's `ScanClocks`, scheduler's `ChildCpu`, project's `workers_cpu` are removed). G5 is checked per binary (0 tool symbols in `ryo`, `tm`, `vec`, `vec_ts`, `vec_rust`); G6 is "the `ryo` binary links no ryo_profile code"; `every-tool-has-off` is retired (one Off for the one trait). Text below that speaks of slots, a kit or a `profile` feature is the record. [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"] [changed: ON-ADAPTER 29 Nov: owner "simplify it": was `InstrumentsOnService`, an application service over nine adapters]
Owner, 29 Nov: "every single crate needs to have profiling for every type of profiling set on it"; "it must be a first class
thing"; "why isnt all of the profiling stuff DI'd in? why would you ever have an interface for it?"; "B" ("the tools we're
injecting in are just part of the logic. we noop them when we dont want to measure"); "the way that we inject tools, we
should have a data structure which holds all of our tools and we inject that"; on parts the edge cannot see: "huh. well
that's not good?", then "yes this is right".
1. **One injected kit.** Every service that does measurable work (every `<Concept>Service` and every use case's `<Name>Impl`
   in an engine crate) takes `I: ryo_measure::Instruments` through its `new`, generic (form A or one more associated type of
   its environment, form B; never `dyn`), keeps it, and hands a clone to nothing it builds: children get the kit from the
   edge that composes them, as any collaborator (rule 3). The kit has one slot per tool (clock, allocations, counts, trace,
   instructions, samples, heap, hardware, run counters); each slot is a real tool or the tool's zero-sized Off. The rule's
   scope: every public constructor of a service, adapter or use-case implementation whose interface is CROSSED per file,
   step, worker or request (settlement 3, 29 Nov); a unit service crossed per element takes none.
2. **Typed points, in the crate's own code.** The crate names its points in one `<Crate>Point` enum in its `types.rs`, each
   mapping to a stable `PointName` name (`operators.kernel.select`), and calls `self.instruments.enter(point)` and
   `leave(start, rows_in, rows_out)` at each public method and at each phase, stage, kernel or function worth seeing inside
   it. No string literal at a call site.
3. **Never inside a per-cell, per-row, per-element or per-token loop.** The sheet says so in one line per such place;
   what runs there is measured out of process by crate (profiling.md rule 5). A per-step point (each kernel run, about
   1 us) is allowed and its brief carries the landing-gate line "+0.2% instructions or less against build 139 on fastapi and
   dagster, with InstrumentsOff". [changed: SIMPLER 29 Nov: owner "simplify it"]
4. **Only edges choose tools, and the default is every tool Off.** The product and every gate image compose `InstrumentsOff` [changed: SIMPLER 29 Nov: owner "simplify it"]
   (`InstrumentsOff::new()`: every slot Off, RunCounters included; it compiles away and no real tool is linked) [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8] [was: [changed: SIMPLER 29 Nov: owner "simplify it"]
   `ryo_scheduler::GateKit`, every slot Off but RunCounters, O8, the one real tool allowed in the product kit; withdrawn]. Every
   real tool is an adapter in the published crate `idiomatic-sh-ryo-profile` (`ryo_profile`, outbound/profile), which a caller
   opts into, never a default: an SDK user passes its kit to `Linter::instrumented`, the command line package's second binary `ryo-profile` (off by [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
   default) adds the `ryo-profile` binary, the `*_metered` images pass `ryo_profile::outbound::instruments::factory::on()` [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"]; no engine crate imports `ryo_profile`, [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"] [changed: ON-ADAPTER 29 Nov: owner "simplify it": was `InstrumentsOnService`, an application service over nine adapters]
   calls a clock, an allocator counter, a tracing span or a profiler itself (Tastemaker `service-takes-instruments`,
   `instruments-composed-at-edge`, `no-local-timing`, tm-entries.md section 10). Build 139's printed clocks (the kit's
   RunCounters reads) carry a reading only in a measuring composition (profiling.md 1.7).
5. **A part worth swapping on its own is injected through `new`, never built privately** (owner: "yes this is right"):
   a kernel collection, a set of checks, a phase, a stage, a pool, a parse or a fill strategy is a collaborator of its
   service, generic, so an edge or a test can swap it. A part stays private only when it is per cell, per row, per element
   or per token, and the sheet says so on one line. Each crate's list is locked in `profiling-beads/<bead>-<crate>.md`.
   Move, don't redesign: this changes seams, not mechanisms.
6. **The gate.** G1 (+0.2% instructions or less per crate against build 139 with `InstrumentsOff`) and G5 (gate-nocopy.md, its own row: [changed: SIMPLER 29 Nov: owner "simplify it"]
   0 real-tool symbols in `tm`, `vec`, `vec_ts`, `vec_rust` and the release `ryo`). Checklist section N holds each crate to
   every measure, one line each; `checks/profiling.py` checks the pages.
