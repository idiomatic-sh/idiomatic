# profile: one page

**What it does.** Holds every real measuring tool, each as one adapter of the one trait `ryo_measure::Instruments`: a clock,
allocation counts, row counts, trace spans, Callgrind instructions, perf samples, heap snapshots, hardware counters and build
139's run clocks, plus `InstrumentsOn`, which runs them all at once. What is measured is decided by the adapter an edge passes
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
// The one contract it implements, ten times (ryo_measure's trait); every `Start` is `Unmeasured`:
impl Instruments for ClockInstruments { .. }        // thread CPU and wall, a latency histogram per point
impl Instruments for AllocationInstruments { .. }   // allocator calls and bytes (ryo_measure's CountingAllocator)
impl Instruments for CountInstruments { .. }        // calls, rows in, rows out, outcomes per point
impl Instruments for TraceInstruments { .. }        // one `tracing` span per point
impl Instruments for InstructionInstruments { .. }  // Callgrind collection on at enter, off at leave
impl Instruments for SampleInstruments { .. }       // perf enable and disable at enter and leave
impl Instruments for HeapInstruments { .. }         // jemalloc allocated and resident at leave
impl Instruments for HardwareInstruments { .. }     // cycles, instructions, misses; `unsupported` where refused
impl Instruments for RunCounterInstruments { .. }   // build 139's clock keys, one `CHECK_SESSION clocks` line
impl Instruments for InstrumentsOn { .. }           // every tool above at once
```

### FACTORIES (not a contract)

```rust
ClockInstruments::new() -> Self;                 // .. one `new()` per adapter, InstrumentsOn::new() included
ClockInstruments::lines(&self) -> MeterLines;    // .. one per adapter: its METER rows, which the edge prints after the run
pub struct MeterLines(pub Vec<MeterLine>);  pub struct MeterLine(pub Box<str>);   // moved from ryo_measure (the trait has no `lines`)
```

Who passes one: an SDK user (`Linter::instrumented(.., cache, adapter, report)`), the command line package's second binary
`ryo-profile` (`InstrumentsOn::new()`, or one tool's adapter chosen with `--tool <name>`), and the `*_metered` images' mains.

## The contract: what it promises

1. **Every adapter is a whole `Instruments`.** Any one of the ten can be passed wherever `InstrumentsOff` is.
2. **No default build links it.** The `ryo` binary, the SDK, every engine crate and every gate image never name this crate
   (G5 per binary, G6).
3. **No feature and no runtime switch.** The crate has no cargo feature and reads no tool list; the adapter passed is the choice.
4. **State per thread, inside the adapter.** Every `Start` is `Unmeasured`; no adapter type leaks into an engine signature.
5. **Build 139's clock keys survive.** `RunCounterInstruments` reads thread CPU between enter and leave at the owners' points
   and prints `prep read_parse first second project assembly admission bound_proofs worker_cpu` under build 139's names.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | One Ryo dependency, `measure`; each outside client in its adapter only; no feature. | every build |
| The listing check | The built crate's public API equals `api.txt` line for line (52 public lines). | every gate |
| Tastemaker rules | `crate-profile`, `outbound-profile`, `internal-package-allowlist`, `instruments-composed-at-edge`, `no-local-timing`. | pre-commit and CI |
| Contract tests in the crate | 11 rows: each adapter passes `tool_contract` and its rows parse as METER rows; hardware `unsupported` where refused; the run clocks; `InstrumentsOn` writes every tool's rows. | `cargo test` |
| The gate against build 139 | G5: 0 tool symbols in `ryo`, `tm`, `vec`, `vec_ts`, `vec_rust`; G6: the `ryo` binary links no ryo_profile code. | once, at the end of the build |

## Your decisions (my pick in bold)

1. The crate's place: **`crates/ryo/crates/outbound/idiomatic-sh-ryo-profile`**, by the tree rules.
   Accepted 29 Nov (owner: "they can turn it on if they want sure but the default must not be that").
2. Tools chosen by the adapter passed in, or by a cargo feature and a runtime list? **The adapter passed in**.
   Accepted 29 Nov (owner: "the \"feature flags\" should be different adapters passed in"; "yes you've amde it too comoplex simplify it").

**Full detail for a builder:** `sheet.md` and `api.txt`. You don't need them to decide.
