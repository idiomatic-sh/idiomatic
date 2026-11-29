# Dependency injection across crates: a prototype

STATUS: 28 Nov 2026, bead ryo-fmx3.1.13.23.4.113; not reviewed. Workspace `/workspaces/idiomatic-target/ryo-di-prototype/`, source kept in
`di-prototype/`. Owner: DI "makes testing so much easier"; storage swappable (rows -> columns) without changing a contract.
**Evidence level: TESTS RUN, TIMING NOT RUN** (29 Nov 2026, bead ryo-fmx3.1.13.23.4.123). `cargo check -D warnings` passes on all
four crates with every test target, and all 5 tests pass (section 6, "Test results"). The A vs C timing was **NOT RUN**: the shell
guard refuses `cargo run` outside an integration tree (section 6).

## 1. The answer, in five lines
1. Yes, DI suits Rust crates. It is the same idea as Python's `__init__(self, client)`: the clients go in at `new`, and methods take only the file.
2. The Rust form is **generic**: a dependency is a trait, the service holds it as a type parameter, and the edge picks the concrete type. Calls cost nothing, and a fake from the test injects the same way.
3. Storage swaps with zero changes to `execute`: the edge passes `ColumnStores` where it passed `RowStores`. `execute` never even depends on `store`.
4. Per-thread state (our stores) is injected as a **factory** that is `Sync`. Each worker opens its own store on its own thread, so a store never needs `Send`.
5. Python-style `Box<dyn ..>` also works and gives the shortest signatures, but it needs a second, object-safe twin of `Tables` and a runtime downcast, and it costs about 5 instructions per cell. Keep it for cold boundaries.

## 2. The prototype: four crates mirroring ours
| crate | holds | depends on |
|---|---|---|
| `table` | `Tables` (`write`, `read`, `release`; `Copy` reader, writer with `finish`), `TableRead`, `TableWrite`, `StoreFactory: Sync`; the object-safe twin `DynTables`/`DynStoreFactory`, given to every static store by a blanket impl | nothing |
| `store` | `RowStores`/`RowStore` (row-major) and `ColumnStores`/`ColumnStore`, each with a per-worker vector pool and `!Send` (`PhantomData<Rc<()>>`) | `table` |
| `execute` | the scan service in shapes A, B and C; `Screen`, `Matcher`; one recording fixture under `#[cfg(test)]` | `table` only (no dev-dependency on `store`) |
| `edge` | wiring, `run_a`/`run_b`/`run_c` on 4 `std::thread::scope` workers, the swap test, the bench | all three |

## 3. The three shapes (real code, trimmed)
**A. One type parameter per dependency.**
```rust
pub struct ScanService<St, Sc, M> { stores: St, screen: Sc, matcher: M }
impl<St: StoreFactory, Sc: Screen, M: Matcher> ScanService<St, Sc, M> {
    pub fn new(stores: St, screen: Sc, matcher: M) -> Self { Self { stores, screen, matcher } }
    pub fn open(&self) -> Worker<'_, St, Sc, M> { Worker { service: self, store: self.stores.worker() } }
}
pub struct Worker<'s, St: StoreFactory, Sc, M> { service: &'s ScanService<St, Sc, M>, store: St::Store }
impl<St: StoreFactory, Sc: Screen, M: Matcher> Worker<'_, St, Sc, M> {
    pub fn scan(&mut self, file: &str) -> Findings { /* write rows, read them back, release */ }
    pub fn close(self) -> St::Store { self.store }          // today's ScanScratch::close
}
```
**B. One environment trait; the service has one parameter.**
```rust
pub trait Env { type Stores: StoreFactory; type Screen: Screen; type Matcher: Matcher; }
pub type StoreOf<E> = <<E as Env>::Stores as StoreFactory>::Store;
pub struct ScanService<E: Env> { stores: E::Stores, screen: E::Screen, matcher: E::Matcher }
pub struct Worker<'s, E: Env> { service: &'s ScanService<E>, store: StoreOf<E> }
// edge:  impl Env for ColumnEnv { type Stores = ColumnStores; /* <- the whole swap */ type Screen = NonBlank; type Matcher = Needle; }
```
**C. Boxed at construction (Python-like).**
```rust
pub struct ScanService { stores: Box<dyn DynStoreFactory>, screen: Box<dyn Screen>, matcher: Box<dyn Matcher> }
pub struct Worker<'s> { service: &'s ScanService, store: Box<dyn DynTables> }
// in scan: let reader = self.store.read(&table)?;  // Box<dyn TableRead + 't>, one vtable call per cell
// table:   pub struct DynTable(Box<dyn Any>);  read() downcasts it back: Option, because the compiler
//          can no longer prove the table came from this store
```

**The test, the same fixture in all three** (`execute/src/fixtures.rs`, 71 lines: a `RecordingStore` that implements only the static
`Tables` and records each released table, plus `All` and `Todo`). Shape C gets the fixture through the blanket impl.
```rust
// A (7 lines; A and B share one body, scan_file<T: Tables>, compiled once per store type)
let service = ScanService::new(Recording, All, Todo);
let mut worker = service.open();
assert_eq!(worker.scan(TWO_TODOS).rows, RowCount(2));
assert_eq!(worker.close().released, two_todo_rows());
// B (7 lines, plus a 6-line `struct TestEnv; impl Env for TestEnv { type Stores = Recording; .. }` per module)
let service = ScanService::<TestEnv>::new(Recording, All, Todo);
// C (8 lines): the fake comes back only by downcast, as in Ruff's TestSystem::in_memory
let store = worker.close().into_any().downcast::<RecordingStore>().expect("the injected fake");
```
**The swap and the threads** (`edge/src/lib.rs`): one test asserts that all six combinations (A, B and C, each with rows and with columns) give the
same findings over 40 files on 4 workers (667 rows). Each worker calls `service.open()` inside its thread; the service is
shared by `&` (so it must be `Sync`, which `StoreFactory: Sync`, `Screen: Sync` and `Matcher: Sync` give). Probe (check only):
moving a `RowStore` into a spawned thread fails with E0277, "`Rc<()>` cannot be sent between threads safely", so the
per-worker rule is checked by the compiler, not by convention.

## 4. Numbers
| | A generic | B env | C dyn |
|---|---|---|---|
| service impl header | 69 chars `impl<St: StoreFactory, Sc: Screen, M: Matcher> ScanService<St, Sc, M>` | 27 `impl<E: Env> ScanService<E>` | 16 `impl ScanService` |
| worker type | 46 `Worker<'s, St: StoreFactory, Sc, M>` | 29 `Worker<'s, E: Env>` | 21 `Worker<'s>` |
| a caller holding it (`LintA/B/C` in edge) | 58 `struct LintA<St: StoreFactory, Sc: Screen, M: Matcher>` | 31 `struct LintB<E: b_env::Env>` | 16 `struct LintC` |
| growth per new dependency | +1 parameter in the service, the worker and every holder | +1 associated type; holders unchanged | +1 field; nothing else |
| lines per fixture test | 7 | 7 + 6 (TestEnv) | 8 |
| the swap | the type at the `new` call | 1 line in the edge's `Env` impl | the `Box::new(..)` at the edge |
| contract work | none | none | a second, object-safe trait set plus a blanket bridge (`DynTable` erased, `finish(self: Box<Self>)`, `into_any`) |
| per-cell read | inlined, no call | as A (monomorphised) | 1 indirect call; per table, 1 `Box` and 1 downcast |
| runtime, 10M cell reads A vs C | **NOT RUN**: guard refuses `cargo run` for a builder (section 6) (`edge/src/bin/bench.rs`) | | |

C's per-cell cost is already measured here: the table spike priced `dyn TableRead` at about 5 instructions per `cell`/`at`, **+0.28% on
fastapi, +0.67% on dagster** (`domain/table/spike.md`, "Planted bug"), over the gate's +0.2% bar: C fails the gate for `Tables`.

## 5. Pitfalls, and how each was handled
- **Generic creep.** In A, every holder repeats every parameter, and the cost multiplies: `lint` holding `execute` and
  `project` would carry the union of both. Handled by B: one `E: Env` flows down the stack, and a caller's env extends a callee's env
  by supertrait (`trait LintEnv: execute::Env + project::Env`). ty does exactly this with its per-crate `Db` traits. Also: no bounds on
  the struct definitions themselves (`ScanService<St, Sc, M>` is unbounded); a bound appears only where a field needs it (`St::Store`).
- **Lifetimes of borrowed dependencies.** A borrowed dependency (`&'p Programs`) adds a lifetime to the service and
  to every holder, as today's `ScanScratch<'p, S>` shows. Handled: inject **owned** or `Arc` dependencies at `new`,
  and borrow only per call or per worker (`Worker<'s>` borrows the service, which is fine because the worker lives inside the thread scope).
- **Send/Sync.** Shared dependencies are `Sync` supertraits (`StoreFactory: Sync`), so `dyn Screen` is `Sync` too and
  the service can be shared across scoped threads. Per-worker values (`Store`) carry no `Send`, so they cannot cross threads by accident (the probe above).
- **Per-worker state.** Never in the service; a factory makes it in `open()`, on the worker's thread, and
  `close()` gives it back. This keeps the store summary's rule that pools are released on the thread that made them.
- **dyn-specific.** The GAT reader and `finish(self)` are not object safe, so C needs a twin contract. That breaks
  "one contract, never two", unless the twin is derived by a blanket impl, as here. The erased table needs a runtime downcast (a
  table handed to the wrong store returns `None`, where A cannot compile). With both traits in scope a concrete store's
  `read` is ambiguous (E0034, met in the bench; fixed with `Tables::read(..)`).

**Prior art.** Ruff/ty inject the host through `trait System: Debug + Sync + Send` ([system.rs#L52](https://github.com/astral-sh/ruff/blob/3b60cb5f7c6317603bbbca74801fb5e3cee07be9/crates/ruff_db/src/system.rs#L52)).
The database exposes it as `fn system(&self) -> &dyn System` ([lib.rs#L77](https://github.com/astral-sh/ruff/blob/3b60cb5f7c6317603bbbca74801fb5e3cee07be9/crates/ruff_db/src/lib.rs#L77)),
and tests swap in `InMemorySystem` ([test.rs#L372](https://github.com/astral-sh/ruff/blob/3b60cb5f7c6317603bbbca74801fb5e3cee07be9/crates/ruff_db/src/system/test.rs#L372)),
which they get back by `as_any().downcast_ref` ([#L87](https://github.com/astral-sh/ruff/blob/3b60cb5f7c6317603bbbca74801fb5e3cee07be9/crates/ruff_db/src/system/test.rs#L87)).
That is C, and it is right there because `System` is crossed per I/O call, not per cell. The per-crate `Db` traits chain by supertrait
([ty_python_semantic db.rs#L10](https://github.com/astral-sh/ruff/blob/3b60cb5f7c6317603bbbca74801fb5e3cee07be9/crates/ty_python_semantic/src/db.rs#L10),
[ty_project db.rs#L31](https://github.com/astral-sh/ruff/blob/3b60cb5f7c6317603bbbca74801fb5e3cee07be9/crates/ty_project/src/db.rs#L31)):
that is B's composition. rust-analyzer does the same: query code takes `db: &dyn SourceDatabase`, and each crate has its own `TestDB`
([hir-def test_db.rs#L24](https://github.com/rust-lang/rust-analyzer/blob/efc6ca74690b36e0b13961537ce043db912363f9/crates/hir-def/src/test_db.rs#L24)),
filled from text fixtures by `WithFixture`
([test-fixture lib.rs#L141](https://github.com/rust-lang/rust-analyzer/blob/efc6ca74690b36e0b13961537ce043db912363f9/crates/test-fixture/src/lib.rs#L141)).
Neither tool puts dyn on a per-cell or per-node path; their hot data is concrete salsa-interned values.

## 6. Recommendation, rule text, and the commands not run
**Recommended:** A by default, and B as soon as a service holds another crate's service, or has more than three dependencies.
Per-worker dependencies are always injected as a `Sync` factory and opened on the worker's thread. C only at a cold boundary
(crossed per file or less), or where a type cannot be known at build time (a language's `TableFill`, already the one dyn sink).
For `execute` this means `ScanUseCaseImpl::new(screen, run, stores)` holds the store factory, `open(inputs)` makes the
worker's store, and `scan(file, ..)` loses `<S: Tables>` from its signature. Measured shape: the tests stay 7 lines.

Proposed text for PATTERN.md section 1, line 3 (replacing it; not applied):
> 3. **Dependencies are injected at construction.** A service takes its collaborators in `new` and holds each as a generic
> type parameter bounded by its interface, never `dyn` on a hot path. A service holding another crate's service, or more than
> three collaborators, takes one `E: Env` parameter instead, where `Env` names the collaborators as associated types and
> extends the `Env` of every service it holds. The edge alone names the concrete types. State owned by one worker (a store) is
> injected as a `Sync` factory and made in `open()` on that worker's thread, never held by the service. `dyn` only where the
> boundary is crossed at most once per file, or where the type is unknown at build time. Tests inject a fixture of the same
> interface; a crate never depends on an implementation of its own collaborators, not even as a dev-dependency.

**Test results (29 Nov 2026, bead ryo-fmx3.1.13.23.4.123).** Run the builder's way: a worktree of `/workspaces/idiomatic-public-benchmark`
on the local branch `claude/di-prototype` from `origin/claude/ryo-consolidation`, with the prototype as its own Cargo workspace in
`scratch/di-prototype/` (no product crate touched), committed locally (089136e324, never pushed). Each package ran as
`RUSTFLAGS="-D warnings" flock /workspaces/.cargo-build.lock cargo test -p <pkg> --target-dir /workspaces/idiomatic-target/idiomatic-di-prototype`.
Afterwards the worktree, the branch and the target dir were removed.

| package | test | result |
|---|---|---|
| execute | `a_generic::tests::scan_writes_one_row_per_match_through_the_injected_store` | pass |
| execute | `b_env::tests::scan_writes_one_row_per_match_through_the_injected_store` | pass |
| execute | `c_dyn::tests::scan_writes_one_row_per_match_through_the_injected_store` | pass |
| edge | `tests::every_shape_and_every_store_finds_the_same_rows_on_four_workers` | pass |
| store | doctest `RowStore (line 27)`, compile_fail (a `RowStore` moved into a spawned thread does not compile) | pass |
| table | no tests | n/a |

**Timing: NOT RUN, refused by the guard.** `flock /workspaces/.cargo-build.lock flock /workspaces/.cargo-build-2.lock cargo run --release -p edge --bin bench --target-dir /workspaces/idiomatic-target/idiomatic-di-prototype`
was blocked by `builder_check` in `/workspaces/ryo-hooks/.claude/hooks/guard_shell.py`. Outside an integration tree (a branch matching
`claude/(checkpoint-N|fused-integration|int-batch|ryo-consolidation)` or a `/workspaces/ryo-perf-*` path), a builder may run only three cargo commands:
`cargo check` into the check target, `cargo test`/`nextest run` of one changed package, and `cargo bench ... -- verify-cases|verify-reference-cases`.
Every other verb, `run` included, returns BUILDERS_AUTHOR ("Builders author; the integrator compiles"). A timing bench (`-- measure` etc.) is the
integrator's too. Nothing was renamed or rerouted to get around it. To get the A vs C figure (median of 5; `bench.rs` currently prints best of 7),
the command above has to run in an integration tree, or the owner has to allow it.

Commands as first written (superseded by the results above): from `/workspaces/idiomatic-target/ryo-di-prototype`,
`RUSTFLAGS="-D warnings" flock /workspaces/.cargo-build.lock cargo test -p execute --target-dir /workspaces/idiomatic-check-target/ryo-di-prototype`
(then the same for `-p edge`, and `-p store` for the `compile_fail` doctest), and
`flock /workspaces/.cargo-build.lock flock /workspaces/.cargo-build-2.lock cargo run --release -p edge --bin bench --target-dir /workspaces/idiomatic-check-target/ryo-di-prototype`.
What ran: `RUSTFLAGS="-D warnings" cargo check -p table -p store -p execute -p edge --all-targets --target-dir /workspaces/idiomatic-check-target/ryo-di-prototype`: clean.
