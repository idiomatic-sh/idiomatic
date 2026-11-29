# ryo-fmx3.1.13.23.4.166.15: outbound/corpus

SIMPLER and ADAPTERS 29 Nov (owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in"): this locked spec reads with the one-trait design (profiling.md, top): "the kit" is the injected `I: Instruments` adapter, `Kit::all_off()`/`AllOff` is `InstrumentsOff`, a real tool is a `ryo_profile` adapter passed by an edge (no `profile` feature, no `with_<tool>`, no `RunCounters` slot, no `thread_cpu` read in an engine crate). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]


[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]

OWNS: "Owns the files a request covers, as the disk or the caller has them: lists them, reads one, says whether a path is
there." (corpus/summary.md:5-6)

INJECTED TODAY:
- `pub fn ryo_corpus::outbound::corpus::factory::ignore(ryo_language::RootPath, Vec<ryo_corpus::CorpusFile>, ryo_corpus::SkippedDirectories) -> impl ryo_corpus::outbound::corpus::interface::CorpusPort` (api.txt:91): the root, the files given beside it, the skipped directories (build 139: `CorpusIgnoreAdapter::new`, crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:40-55).
- `pub fn ryo_corpus::outbound::corpus::factory::memory(Vec<ryo_corpus::CorpusFile>, ryo_language::GivenProjectInventory) -> impl ryo_corpus::outbound::corpus::interface::CorpusPort` (api.txt:92): the given files and inventory.
- The directory walker (`ignore::WalkBuilder`, its own parallel walk) is built privately inside `inventory`.

## Parts (one row each; every candidate considered, including the ones that stay private)

| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| `CorpusPort::inventory` | crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:242 | request | point | `corpus.inventory` (`CorpusPoint::Inventory`) | out: entries listed | L38, L40 |
| inventory: the directory walk (ignore's parallel walker) | crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:69-106 (`build_parallel` at :106) | request (walked only) | point | `corpus.inventory.walk` (`CorpusPoint::InventoryWalk`) | out: entries walked | L38 |
| inventory: one walked entry's metadata | crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:112 | element | none: per-element | - | - | - |
| inventory: a listed path observed (`observed`) | crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:145-157 | element (per listed path) | none: per-element | - | - | - |
| `CorpusPort::read` (open, read, one `fstat`, stability) | crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:269-310; the read build 139 runs: crates/ryo/crates/executor/src/check_session.rs:744 | file version | point | `corpus.read` (`CorpusPoint::Read`); outcome read / missing / unreadable / unstable / too large | - (bytes are the `Allocations` slot's) | L41 |
| read: the stability check (`agree`) | crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:233-240 | file version (inside `corpus.read`) | none: per-element | - | - | - |
| `CorpusPort::stat` | crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:312; build 139's own: crates/ryo/crates/executor/src/check_session.rs:782 | path (warm-run checks, a path under two roots) | point | `corpus.stat` (`CorpusPoint::Stat`); outcome found / missing | - | L38 |
| `CorpusPort::observe_entry` (ledger stage `collect-observe`) | crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:332-345; build 139's own: crates/ryo/crates/executor/src/check_session/project.rs:313, :615; ledger crates/ryo/crates/executor/src/check_session/project.rs:465-479 | project lookup by a language | point | `corpus.observe_entry` (`CorpusPoint::ObserveEntry`); outcome file / directory / nothing | - | L41 |
| `CorpusPort::observed` (every path asked, for the kept store) | crates/ryo/crates/executor/src/check_session/replay/stored/request_answers.rs:202 (build 139's equivalent) | run | point | `corpus.observed` (`CorpusPoint::Observed`) | out: observations | - |
| the memory adapter (files given as text) | f4ae3bd802 crates/ryo/crates/core/src/outbound/corpus/adapters/memory/adapter.rs (main); TIP crates/ryo/crates/core/src/outbound/corpus/adapters/memory.rs:1 | request, file | point | the same five points (one point type; the adapter is the implementer) | as above | - |
| `FileBytes::bytes` (the bytes lent) | (drafted value, api.txt:83) | element | none: per-element | - | - | - |
| the corpus itself (disk or given) | crates/ryo/crates/core/src/outbound/corpus/factory.rs:9 | run | inject (swappable) | already: the edge picks `ignore` or `memory`; lint holds `Box<dyn CorpusPort>` | - | L38, L40 |
| the directory walker | crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:80 | request | point | `corpus.inventory.walk` only: kept private (one implementation; no lever needs to swap it; L38 drops calls to it, in lint) | - | L38 |

## Constructors after

```
pub fn ryo_corpus::outbound::corpus::factory::ignore<I: ryo_measure::Instruments>(ryo_language::RootPath, Vec<ryo_corpus::CorpusFile>, ryo_corpus::SkippedDirectories, I) -> impl ryo_corpus::outbound::corpus::interface::CorpusPort  [changed: PROFILING-DI 29 Nov: the kit through the factory into the disk adapter's `new` (service-takes-instruments); was `ignore(RootPath, Vec<CorpusFile>, SkippedDirectories)`]
pub fn ryo_corpus::outbound::corpus::factory::memory<I: ryo_measure::Instruments>(Vec<ryo_corpus::CorpusFile>, ryo_language::GivenProjectInventory, I) -> impl ryo_corpus::outbound::corpus::interface::CorpusPort  [changed: PROFILING-DI 29 Nov: as ignore; was `memory(Vec<CorpusFile>, GivenProjectInventory)`]
```

`CorpusFake` (fixtures) gains no kit: a fake for other crates' tests does no measurable work.

## Traits added

None.

## Composition (the edge)

```rust
// product and every gate image
let instruments: ryo_measure::AllOff = ryo_measure::Kit::all_off();
let corpus: Box<dyn ryo_corpus::outbound::corpus::interface::CorpusPort> =
    Box::new(ryo_corpus::outbound::corpus::factory::ignore(root, beside, skipped, instruments.clone()));
// a request given as text
let corpus: Box<dyn ryo_corpus::outbound::corpus::interface::CorpusPort> =
    Box::new(ryo_corpus::outbound::corpus::factory::memory(files, inventory, instruments.clone()));

// the *_metered images: the same lines over
let instruments = profile_tools::all_on(); // Kit::all_on()
```

## Points (the crate's point type, api.txt form)

```
pub enum ryo_corpus::CorpusPoint  [new: PROFILING-DI 29 Nov: src/outbound/corpus/types.rs]
pub ryo_corpus::CorpusPoint::Inventory  [new: corpus.inventory]
pub ryo_corpus::CorpusPoint::InventoryWalk  [new: corpus.inventory.walk]
pub ryo_corpus::CorpusPoint::Read  [new: corpus.read]
pub ryo_corpus::CorpusPoint::Stat  [new: corpus.stat]
pub ryo_corpus::CorpusPoint::ObserveEntry  [new: corpus.observe_entry]
pub ryo_corpus::CorpusPoint::Observed  [new: corpus.observed]
impl core::clone::Clone for ryo_corpus::CorpusPoint  [new]
impl core::marker::Copy for ryo_corpus::CorpusPoint  [new]
impl core::fmt::Debug for ryo_corpus::CorpusPoint  [new]
impl core::cmp::PartialEq for ryo_corpus::CorpusPoint  [new]
impl core::cmp::Eq for ryo_corpus::CorpusPoint  [new]
impl ryo_measure::Point for ryo_corpus::CorpusPoint  [new: the stable name above; the trait name is domain/measure's]
```

IMPORTS: `language`, `measure` (was `language` alone).

## Landing-gate lines

- `corpus.read` (per file version): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff; the stat-family syscall count (`strace -f -c`, row 51) unchanged.
- `corpus.observe_entry` (per project lookup): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
- `corpus.stat` (per path checked on a warm run): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff; the warm cells (P5) hold.

## Removed profiling code

- profiling.md section 6.2, outbound/corpus row: METERED `CorpusUseCase` (the use case is gone since FIXES 29 Nov; it was the port) and OUTCOME "the read answer (read, unreadable)" as a `ryo_measure::Outcome` derive: no attribute and no derive under B; the outcome is the kit's `Counts` slot at `corpus.read`.
- No `Profile` slot, ledger call, `Timed` wrapper or measure import is on this crate's pages today; at TIP the corpus adapter calls no clock.

## Done when

- api.txt carries the two factory lines of "Constructors after", the `CorpusPoint` lines and IMPORTS `language`, `measure`.
- The contract cases (`fixtures::contract::check`) run both adapters over a counting kit and find `corpus.inventory` once per inventory with the entries counted, `corpus.read` once per read with its outcome, and no `corpus.inventory.walk` for a listed request (promise 2: a listed request makes no disk call).
- `grep -rn -E 'Instant|cpu_time|tracing::span' crates/ryo/crates/outbound/idiomatic-sh-ryo-corpus/src` prints nothing.
- Gate G4: 0 real-tool symbols in `tm`, `vec`, `vec_ts`, `vec_rust`, release `ryo`.
- Tastemaker rules that hold this crate: `service-takes-instruments` (both adapters' `new` take `I`, generic, through the factories), `instruments-composed-at-edge` (no `profile_tools` dependency), `no-local-timing`. `measure-is-pure` and `every-tool-has-off` hold domain/measure.

## Not checked

- `CorpusPort::observed` is drafted (no such method at TIP); its TIP row is the whole-session store's observation list, the equivalent.
- The `ignore` walker spawns its own threads (`build_parallel`), outside the scheduler; the kit sees them only as the walk point's wall and CPU on the calling thread unless the clock tool is per process. Not tried.
- `ryo_measure::Point`, `Kit::all_off`, `profile_tools::all_on` are domain/measure's and tools/profile_tools' names.
- Nothing compiled or measured.
