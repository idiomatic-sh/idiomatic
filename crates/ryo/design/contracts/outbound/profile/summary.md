# profile: one page

**What it does.** Holds every real measuring tool, each as one adapter of the one trait `ryo_measure::Instruments`: a clock,
allocation counts, row counts, trace spans, Callgrind instructions, perf samples, heap snapshots, hardware counters and build
139's run clocks, plus a tenth adapter, `InstrumentsOnAdapter`, which runs them all at once. The tools are the adapters of one
outbound port, `instruments` (`InstrumentsPort`: an `Instruments` that answers its METER rows), each built by the port's factory
[changed: LAYOUT 29 Nov: nu-hex 0.4.0, tm-entries.md 10d]. Each tool's measuring code is written once, in a crate-private module
of the port (`tools/<tool>/service.rs`); each adapter is a thin wrapper over it, and the all-at-once adapter calls all nine. No
application layer, no service with nine type parameters [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception"]. What is measured is decided by the adapter an edge passes
to `new`; nothing else switches a tool on. [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"] [new: HANDOFF 29 Nov: this page]

**Where that code is today.** Nowhere as a crate. Build 139 reads `cpu_time::ThreadTime` itself in the executor for its phase
clocks and `jobs::run`'s off-thread CPU; the out-of-process runner (heaptrack, perf, Callgrind) is `tools/profile_tools`, which
stays where it is. The adapters were drafted on 29 Nov in `tools/profile_tools` and the scheduler, and move here.

**How it is measured.** It is the measuring, so it has no points of its own (a point inside a tool would measure the
measuring). No default build passes any of its adapters: the product, every gate image, `Linter::new` and the `ryo` binary
pass `InstrumentsOff`, so the crate costs them nothing.

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

### USE CASES

None: the crate offers no use case of its own.

### PORTS

```rust
// The port it declares: an `Instruments` (ryo_measure's trait) that answers its METER rows.
pub trait InstrumentsPort: Instruments { fn lines(&self) -> MeterLines; }
pub struct MeterLines(pub Vec<MeterLine>);  pub struct MeterLine(pub Box<str>);   // moved from ryo_measure
```

### FACTORIES (not a contract)

```rust
// One per real tool, and `on()` for all of them; each builds its `pub(crate)` adapter beneath the port. Every `Start` is `Unmeasured`.
factory::clock() -> impl InstrumentsPort;          // thread CPU and wall, a latency histogram per point
factory::allocations() -> impl InstrumentsPort;    // allocator calls and bytes (ryo_measure's CountingAllocator)
factory::counts() -> impl InstrumentsPort;         // calls, rows in, rows out, outcomes per point
factory::trace() -> impl InstrumentsPort;          // one `tracing` span per point
factory::instructions() -> impl InstrumentsPort;   // Callgrind collection on at enter, off at leave
factory::samples() -> impl InstrumentsPort;        // perf enable and disable at enter and leave
factory::heap_snapshot() -> impl InstrumentsPort;  // jemalloc allocated and resident at leave
factory::hardware() -> impl InstrumentsPort;       // cycles, instructions, misses; `unsupported` where refused
factory::run_counters() -> impl InstrumentsPort;   // build 139's clock keys, one `CHECK_SESSION clocks` line
factory::on() -> impl InstrumentsPort;             // every tool at once, the nine tools' rows in tool order
InstrumentsFake;   // the port's fake, under `fixtures` (test support only)
```

Who passes one: an SDK user (`Linter::instrumented(.., cache, adapter, report)`), the command line package's second binary
`ryo-profile` (`factory::on()`, or the one factory named with `--tool <name>`), and the `*_metered` images' mains.

## The contract: what it promises

1. **Every adapter is a whole `Instruments`.** Any of the nine, or the all-at-once `factory::on()`, can be passed wherever `InstrumentsOff` is.
2. **No default build links it.** The `ryo` binary, the SDK, every engine crate and every gate image never name this crate
   (G5 per binary, G6).
3. **No tool feature and no runtime switch.** Its one feature, `fixtures`, is test support (the fake); it reads no tool list; the adapter passed is the choice.
4. **State per thread, inside the adapter.** Every `Start` is `Unmeasured`; the state is a cell the adapter instance owns, never a `static`; no adapter type leaks into an engine signature.
5. **Build 139's clock keys survive.** `InstrumentsRunCountersAdapter` reads thread CPU between enter and leave at the owners' points
   and prints `prep read_parse first second project assembly admission bound_proofs worker_cpu` under build 139's names.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | One Ryo dependency, `measure`; each outside client in its tool module only; no feature but the test-only `fixtures`. | every build |
| The listing check | The built crate's public API equals `api.txt` line for line (18 public lines). | every gate |
| Tastemaker rules | `crate-profile`, `nu-hex-profile`, `internal-package-allowlist`, `instruments-composed-at-edge`, `no-local-timing` holds the engine crates and leaves this crate out of its scope: it is the one crate whose purpose is to read clocks. | pre-commit and CI |
| Contract tests in the crate | 12 rows: each adapter and the fake pass the port's contract (`tool_contract`, then the rows parse as METER rows); hardware `unsupported` where refused; the run clocks; the all-at-once adapter writes every tool's rows. | `cargo test` |
| The gate against build 139 | G5: 0 tool symbols in `ryo`, `tm`, `vec`, `vec_ts`, `vec_rust`; G6: the `ryo` binary links no ryo_profile code. | once, at the end of the build |

## Your decisions (my pick in bold)

1. The crate's place: **`crates/ryo/crates/outbound/idiomatic-sh-ryo-profile`**, by the tree rules.
   Accepted 29 Nov (owner: "they can turn it on if they want sure but the default must not be that").
2. Tools chosen by the adapter passed in, or by a cargo feature and a runtime list? **The adapter passed in**.
   Accepted 29 Nov (owner: "the \"feature flags\" should be different adapters passed in"; "yes you've amde it too comoplex simplify it").

**Full detail for a builder:** `sheet.md` and `api.txt`. You don't need them to decide.
