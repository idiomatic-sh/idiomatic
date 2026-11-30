# outbound/profile

A new crate: every line of api.txt is new. Package `idiomatic-sh-ryo-profile`, library `ryo_profile`, folder
`crates/ryo/crates/outbound/idiomatic-sh-ryo-profile`, published.

Owner, on the run-counters clock (profiling.md O8, O9): "we noop them when we dont want to measure ... we're just not
paying the price to run the tooling"; "they can turn it on if they want sure but the default must not be that". On the
layout: "the "feature flags" should be different adapters passed in"; "yes you've amde it too comoplex simplify it".

## 1. Owns

Every real measuring tool: one adapter of the one trait `ryo_measure::Instruments` per tool (clock, allocations, counts,
trace, instructions, samples, heap snapshot, hardware, run counters), and the tenth adapter `InstrumentsOnAdapter`
(`factory::on()`), which runs all nine through the same tool modules. Nothing else: no use case, no point of its own, no
observer runner (build 139's out-of-process runner stays the collector's library in `tools/profile_tools`, profiling.md
O10).

It does not own when the tools run: the product and every gate image compose `ryo_measure::InstrumentsOff` and never
link this crate (profiling.md O9). A caller opts in: an SDK user depends on this crate and passes `factory::on()` (or
one tool's factory) to `ryo::linter::Linter::instrumented`; the command line package's second binary `ryo-profile`
depends on it (its `main` passes `factory::on()`, or the one factory `--tool <name>` names); the `*_metered` images'
mains use it.

The design:

- The crate is one outbound port, placed as nu-hex 0.4.0 places every outbound crate (the scheduler is the model;
  tm-entries.md 10d). The port `instruments` (`src/outbound/instruments/`): `interface.rs` `InstrumentsPort:
  ryo_measure::Instruments` with one method, `lines() -> MeterLines`; `types.rs` `MeterLines`, `MeterLine` (moved from
  ryo_measure); `factory.rs`, one function per adapter, named for its directory; `adapters/<dir>/adapter.rs` +
  `adapter_test.rs` for each of the nine real tools: `clock/InstrumentsClockAdapter`,
  `allocations/InstrumentsAllocationsAdapter`, `counts/InstrumentsCountsAdapter`, `trace/InstrumentsTraceAdapter`,
  `instructions/InstrumentsInstructionsAdapter`, `samples/InstrumentsSamplesAdapter`,
  `heap_snapshot/InstrumentsHeapSnapshotAdapter`, `hardware/InstrumentsHardwareAdapter`,
  `run_counters/InstrumentsRunCountersAdapter`, and the tenth, `on/InstrumentsOnAdapter` (every tool at once), each
  `pub(crate)`, built by `factory::<dir>()` and held by the edge as `impl InstrumentsPort`; `fixtures/` under `fixtures`
  (`contract.rs`, `fake.rs` `InstrumentsFake`, `fake_test.rs`).
- Each tool's measuring code is written once, in the port's crate-private module `tools`
  (`src/outbound/instruments/tools/<tool>/service.rs`: a `pub(crate) struct <Tool>Readings`, the tool's per-thread
  state, and `pub(crate) fn enter`, `leave`, `lines` over it, `outcome` for counts). Each of the nine single-tool
  adapters is a thin wrapper holding its one tool state and calling its tool module; `InstrumentsOnAdapter` holds the
  nine tool states and calls all nine modules. No adapter holds another (`adapter-owns-no-adapter`); the outside crates
  are named only in the tool modules. No application layer and no type with nine type parameters (PATTERN.md rule 3).
- Every adapter implements `Instruments` with `Start = Unmeasured` (per-thread state in a cell the instance owns, never
  a `static` or `thread_local!`: `stateless-adapters`) and `InstrumentsPort::lines` (the edge prints it).
- What is measured is decided by the adapter an edge passes to `new`: no cargo feature, no runtime tool list (no
  `metered()`, `MeteredKit`, `RYO_INSTRUMENTS`, per-tool factory functions or tool traits).
- The `ryo` binary, the SDK, every engine crate and every gate image never name this crate (G5 per binary; G6: the `ryo`
  binary links no ryo_profile code). idiomatic-sh-ryo-profile is a normal dependency of the command line package, used
  only by `ryo-profile`.
- `InstrumentsRunCountersAdapter` owns the printing of build 139's clock keys (`prep read_parse first second project
  assembly admission bound_proofs worker_cpu`), read as thread CPU between enter and leave at the owners' points, one
  `CHECK_SESSION clocks` line.

## 2. On main (f4ae3bd802)

None of it. Main's `profile_tools` library is the out-of-process runner (heaptrack, perf, Callgrind) only.

## 3. On the perf branch (2a207464c)

None of it as a crate. Build 139 reads `cpu_time::ThreadTime` itself in the executor (`thread_cpu`, executor
bench_support.rs:3) for `ScanClocks` (M18) and `jobs::run`'s off-thread CPU (M33); `InstrumentsRunCountersAdapter` is
that read behind the one trait.

## 4. What changed between them

Nothing: new crate. Its tool code was drafted in `tools/profile_tools` (benchmarks, unpublished) and the run-counters
clock in outbound/scheduler; both move here (moves.tsv). Placed by the tree rules (profiling.md O10): `tools/` is
unpublished (PLAN.md Appendix A section 1); an edge never imports an edge (check-graph.py), so the command line could
not depend on it under `edges/`; an outbound crate imports only domain, every edge may import it, and an outside clock
or profiler client is named only beneath a port (`client-at-adapter`).

## 5. The drafted public interface        (explains every line of api.txt; all new)

- PORTS: `InstrumentsPort` (supertrait `ryo_measure::Instruments`, one method `lines`), `MeterLines` and `MeterLine`
  (the port's types.rs; derive `Clone`, `Debug`, `PartialEq`, `Eq`: plain-port-types).
- FACTORIES: ten `factory::<dir>() -> impl InstrumentsPort` (factory-name; the adapters stay `pub(crate)`, as the
  scheduler's, so no adapter impl is a public line), `factory::on()` among them; the port's fake `InstrumentsFake` under
  `fixtures` (derives `Clone`, `Debug`, `Default`; its two impls).
- The private contract `fixtures::contract::{CASES, check}` (`#[cfg(test)]`, as the scheduler's) runs measure's
  `tool_contract` and parses `lines()` as METER rows; each `adapter_test.rs` and `fake_test.rs` calls `check`.
- Every `Start` is `Unmeasured`: an adapter keeps its per-point state per thread inside itself (a per-thread stack
  pushed at `enter`, popped at `leave`), so the start value carries nothing and no adapter type leaks into the engine
  crates' signatures.
- `factory::on()` reads nothing; it runs every tool (api.txt).
- `InstrumentsRunCountersAdapter` reads the calling thread's CPU (`cpu_time::ThreadTime`, as build 139's `thread_cpu`)
  between enter and leave at the owners' points (execute's `ScanClocks`, project's `workers_cpu`, scheduler's
  `child_cpu`, lint's phases) and prints them under build 139's key names.

### 5t. Tastemaker (tm-entries.md section 10)

**Files (nu-hex 0.4.0, tm-entries.md 10d; PATTERN.md section 2, nu-hex 0.4.0's port and adapter parts).**

```text
crates/ryo/crates/outbound/idiomatic-sh-ryo-profile/src/
├── lib.rs                      # `pub mod outbound;` only, no re-export
├── outbound.rs                 # `pub mod instruments;` only
└── outbound/                   # the outbound layer (nu-hex 0.4.0)
    ├── instruments.rs          # module file: interface, types, factory public; tools, adapters crate-private; fixtures gated
    └── instruments/            # the one port: real measuring tools behind the one trait
        ├── interface.rs        # InstrumentsPort: an Instruments that answers its METER rows
        ├── types.rs            # MeterLines, MeterLine: the rows an edge prints
        ├── factory.rs          # clock() .. run_counters(), on(): one builder per adapter, called only by edges
        ├── tools.rs            # pub(crate) mod lines only, one per tool, clock to run_counters
        ├── tools/              # each tool's measuring code once; the only files that name an outside crate
        │   ├── clock.rs        # `pub(crate) mod service;` (and so for each of the nine tools)
        │   └── clock/          # one folder per tool: clock, allocations, counts, trace, instructions, samples, heap_snapshot, hardware, run_counters
        │       └── service.rs  # <Tool>Readings (per-thread state) and enter, leave, lines (counts adds outcome)
        ├── adapters.rs         # pub(crate) mod lines only, one per tool and on
        ├── adapters/           # one thin adapter per tool and `on`, each built by its factory
        │   ├── clock.rs        # `pub(crate) mod adapter; #[cfg(test)] mod adapter_test;` (and so for each folder)
        │   ├── clock/          # InstrumentsClockAdapter: thread CPU and wall, latency histogram
        │   │   ├── adapter.rs  # the adapter: one field, its tool's readings; each method one call into tools
        │   │   └── adapter_test.rs # runs the port's contract over the adapter
        │   ├── allocations/    # InstrumentsAllocationsAdapter: allocator calls and bytes (adapter.rs, adapter_test.rs)
        │   ├── counts/         # InstrumentsCountsAdapter: calls, rows in and out, outcomes (adapter.rs, adapter_test.rs)
        │   ├── trace/          # InstrumentsTraceAdapter: one tracing span per point (adapter.rs, adapter_test.rs)
        │   ├── instructions/   # InstrumentsInstructionsAdapter: Callgrind toggle-collect (adapter.rs, adapter_test.rs)
        │   ├── samples/        # InstrumentsSamplesAdapter: perf enable and disable (adapter.rs, adapter_test.rs)
        │   ├── heap_snapshot/  # InstrumentsHeapSnapshotAdapter: jemalloc allocated and resident (adapter.rs, adapter_test.rs)
        │   ├── hardware/       # InstrumentsHardwareAdapter: PMU counters or `unsupported` (adapter.rs, adapter_test.rs)
        │   ├── run_counters/   # InstrumentsRunCountersAdapter: build 139's clock keys (adapter.rs, adapter_test.rs)
        │   └── on/             # InstrumentsOnAdapter: every tool at once, holding the nine tools' states (adapter.rs, adapter_test.rs)
        ├── fixtures.rs         # module file: `pub mod fake; #[cfg(test)] mod contract; #[cfg(test)] mod fake_test;`
        └── fixtures/           # test support behind `fixtures`
            ├── contract.rs     # CASES, check: measure's tool_contract, then lines() parsed as METER rows
            ├── fake.rs         # InstrumentsFake: one METER row per leave, for other crates' tests
            └── fake_test.rs    # runs the contract over the fake
```

Cargo.toml: idiomatic-sh-ryo-measure and the outside crates; one feature, `fixtures = []` (test support only).

**Entries.** `crate-profile`, `nu-hex-profile` (tm-entries.md 10d), `internal-package-allowlist` (allowed-packages =
["idiomatic-sh-ryo-measure"]).

`instruments-composed-at-edge`: this crate is the one place a real tool type is defined; no engine crate, the SDK and no
default build of the command line or of an image names it (G5). `no-local-timing`: this crate is outside the rule's
scope, stated in the rule's description: it is the one crate whose purpose is to read clocks, as `no-cell-copies` scopes
out the table and the store; the entry's `include` globs name the engine crates and so leave this crate out
(tm-entries.md 10b). `every-tool-has-off` holds in `ryo_measure` (one Off, `InstrumentsOff`, for the one trait).

## 6. Proof it brings

Each adapter and the fake pass the port's contract `fixtures::contract::check` (measure's `tool_contract`: enter and
leave balanced over nested and threaded points; and `lines()` parse as METER rows); `InstrumentsRunCountersAdapter`'s
reading grows on a spinning thread; `InstrumentsOnAdapter` passes the contract over the real tools and writes each
tool's rows in tool order (tests.tsv, 12 rows).

## 7. Perf gains it carries

None. It is never linked into a default build, so it costs the product nothing (G5).

## 8. Benchmarks that cover it

`benches/performance.rs` (divan): each adapter's enter and leave over N and 4N points through the public factories, so
the
cost of each real tool at a point (what a `ryo-profile` run adds) is measured where the crate is measured alone; the
crate's
run profile comes from `benchmark-collector profile crate:ryo_profile` over that bench. The `*_metered` images also
exercise the adapters. The cost is not a gate cell: it changes only the measuring images (profiling.md section 9).

Profiling: composes nothing and takes no kit; it is the kit's real tools. No point (a point inside a tool would measure
the measuring).

## 9. Checks

IMPORTS: measure (the one trait `Instruments` its ten adapters implement, and `Unmeasured`)
CROSSED: per point (each adapter's `enter`/`leave`, in a measuring composition only)

- **Directions.** outbound imports domain: measure only. Inside the crate: one layer, outbound; the adapters import the
  port's `tools` modules, no adapter imports another adapter. Outside crates: `cpu-time`, `tracing`,
  `tikv-jemalloc-ctl`, the Callgrind client requests and perf_event_open, each named only in its tool module
  (`tools/<tool>/service.rs`). Imported by: the command line package (its `ryo-profile` binary only), the `*_metered`
  lint images, and any SDK user who opts in. Never by an engine crate or the SDK.

## 10. Decisions for the owner              (each: why; what we get; my pick)

1. The crate's place: **`crates/ryo/crates/outbound/idiomatic-sh-ryo-profile`**, by the tree rules (section 4). Recorded
   as the owner's direction (profiling.md O10: "they can turn it on if they want sure but the default must not be
   that"); the folder is my reading of the tree rules.
2. Tools chosen by the adapter passed in (ten adapters, `InstrumentsOnAdapter` among them), no feature and no runtime
   list. **Adapters**. Decided by the owner: "the "feature flags" should be different adapters passed in"; "yes you've
   amde it too comoplex simplify it".
3. Every tool at once without an application service: the tenth adapter `InstrumentsOnAdapter` (`factory::on()`) calls
   the same crate-private `tools::<tool>::service` functions the nine single-tool adapters call. No type with nine type
   parameters, so PATTERN.md rule 3 ("more than three collaborators") holds with no exception. Settled by the owner:
   "simplify it"; "No, no exception".

## 11. Not checked

- `tm check` against the TM gaps tm-entries.md 10d lists for this layout (the port spec places no `tools/`; nu-hex's
  `library-only` condition does not read a root of `pub mod outbound;` alone; `io-at-boundary` excludes `**/adapters/**`
  only, and `tools/samples/service.rs` opens perf's control FIFO); open for the tm-steward.
- Each tool's cost at a point: measured by the bench at the build, no timed run yet.
- Whether `tikv-jemalloc-ctl` and the Callgrind client requests publish cleanly for every target the command line ships
  to; the `ryo-profile` binary is off by default, so a default install never builds them.
