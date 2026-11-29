# measure: one page

**What it does.** Measures Ryo from the inside. It holds the instruments: one kit, handed to every service that does
measurable work through its `new` like any other collaborator, with one slot per measuring tool (clock, allocations,
counts, trace, instructions, samples, heap, hardware, and build 139's run counters). A service calls the kit at its own named points (each public
method, and inside it each phase, stage, kernel or function worth seeing, with the rows it read and made). Every slot is
either a real tool or that tool's "off", which does nothing and compiles away. The product and every gate image are handed
the kit with every slot off, the run counters included (so they pay for no tool; build 139's clock keys are read in the metered images) [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]; the metered images, the command line's `profile` build and any SDK user who asks are handed the real tools of `ryo_profile`, which print METER lines [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"].
[new: PROFILING 29 Nov]

**Where that code is today.** Nowhere as a crate. Build 139 has a step ledger (`ryo_values::profile`) that nothing has
switched on since 26 Nov (its `configure` is called nowhere), and phase clocks inside the executor. The ledger is dropped;
its 48 call sites are where the crates' first points go. The phase clocks keep build 139's names and meaning, read in the metered images. The real tools
(clocks, the profiler clients, the run counters' clock) all live in `ryo_profile` (outbound/profile) [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8] [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"].

**How it is measured.** By its own bench (the all-off kit must cost what an empty bench costs) and out of process by
crate like every other crate. It holds the contracts of measuring, so it has no points of its own.

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

### USE CASES

```rust
// Handed to every measuring service's `new` (generic, never `dyn`); called at the crate's own points.
pub trait Instruments: Clone + Send + Sync {
    type Clock: Clock; type Allocations: Allocations; type Counts: Counts; type Trace: Trace;
    type Instructions: Instructions; type Samples: Samples; type Heap: Heap; type Hardware: Hardware;
    type RunCounters: RunCounters;                    // build 139's printed clocks (O8)
    type Start;
    fn clock(&self) -> &Self::Clock;                  // .. one getter per tool
    fn enter(&self, point: PointName) -> Self::Start;
    fn leave(&self, start: Self::Start, rows_in: RowsIn, rows_out: RowsOut);
    fn outcome(&self, point: PointName, outcome: OutcomeName);
    fn lines(&self) -> MeterLines;
}
pub struct PointName(pub &'static str);   // "operators.kernel.select": made only by a crate's own point type
pub struct RowsIn(pub u64);  pub struct RowsOut(pub u64);
pub struct OutcomeName(pub &'static str);
pub struct MeterLines(pub Vec<MeterLine>);  pub struct MeterLine(pub Box<str>);
```

### PORTS

```rust
// One per tool, each the same shape; a `ryo_profile` adapter implements it [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"], and so does its Off here.
pub trait Clock: Clone + Send + Sync {
    type Start;
    fn enter(&self, point: PointName) -> Self::Start;
    fn leave(&self, start: Self::Start, rows_in: RowsIn, rows_out: RowsOut);
    fn lines(&self) -> MeterLines;
}
// .. Allocations, Counts (+ outcome), Trace, Instructions, Samples, Heap, Hardware, RunCounters (+ thread_cpu)
```

### FACTORIES (not a contract)

```rust
ClockOff::new() -> Self;                  // .. one zero-sized Off per tool
pub struct Kit<C, A, N, T, I, S, H, W, R>;   // one tool per slot; implements Instruments
Kit::all_off() -> AllOff;                 // every slot off: what tests and benches compose; the product and gate images compose
                                          // `AllOff` in the product and every gate image [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8] [was: `ryo_scheduler::GateKit` (all off but RunCounters)]
Kit::with_clock(self, clock) -> Kit<..>;  // .. one per slot: a metered image picks its tools one by one
CountingAllocator::new(System);           // the one counting allocator (std only): every crate's allocation test and the metered images install it
// behind `fixtures`: RecordingCounts (records every point; `enters` counts them), RecordingKit, the contract checks
// [changed: RECHECK-SHARED 29 Nov: O3: the allocator in the crate proper]
```

## The contract: what it promises

1. **Every tool is in every kit.** A kit has a slot for each tool; a new tool is a new slot, and every service has it.
2. **Off costs nothing.** With every slot off, the product and gate images are build 139's code: no real-tool symbol,
   and instructions within +0.2% of build 139 per crate.
3. **Every point is typed.** A crate names its points in its own type; no call site writes a string.
4. **No point inside a per-cell, per-row, per-element or per-token loop.** Each crate's sheet says where such a loop
   stays unmeasured, in one line.
5. **The old ledger's columns come back.** Runs, CPU, rows in and rows out per point, so old reports compare.
6. **The crate is pure.** It imports nothing, not even an outside crate; the real tools are elsewhere.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | No Ryo crate and no outside crate imported. The kit is generic everywhere (its slots are associated types, so `dyn Instruments` cannot be named). | every build |
| The listing check | The built crate's public API equals `api.txt` line for line. | every gate |
| Tastemaker rules | `crate-measure`, `domain-measure`; the workspace rules `measure-is-pure`, `every-tool-has-off`, `instruments-composed-at-edge`, `no-local-timing` (`service-takes-instruments` excludes this crate, tm-entries.md 10b) [changed: RECHECK 29 Nov: J3]; `test-only-features` for `fixtures`. | pre-commit and CI |
| Contract tests | 13 rows [changed: RECHECK 29 Nov: J3: was 9]: every Off zero-sized and silent; `AllOff` passes the tool contract; the kit's order; each `with_` replaces one slot; the recorder; every tool has an Off and a slot. | every test run |
| The gate against build 139 | G1 +0.2% instructions or less per crate with every slot off; G5: 0 real-tool symbols in the four gate images and the release `ryo`. | once, at the end of the build |
| `checks/profiling.py` | Every service's `new` takes the kit, every crate's work order has its PROFILE item, every line of checklist N holds. | every review |

## Your decisions (my pick in bold)

1. How the tools reach a crate: a wrapper at the edge (A) or ports in every service's `new` (B)? **B.**
   Accepted 29 Nov (owner: "B"): the tools are injected through every measuring service's `new`, no-ops in the product.
2. One kit holding every tool, or one port per tool? **One kit.**
   Accepted 29 Nov (owner: "we should have a data structure which holds all of our tools and we inject that").
3. Its own crate at the bottom of the domain layer, imported by every crate, holding only contracts and offs? **Yes.**
   Applied 29 Nov (my pick, after the owner's silence on profiling.md O1).
4. Where the one counting allocator lives? **Here, in the crate proper (std only), for every crate's allocation tests and the metered images.** [changed: RECHECK-SHARED 29 Nov: O3: was "Here, test-only (under `fixtures`)"]
   Applied 29 Nov (the coordinator's settlement of profiling.md O3).
5. A separate set of metered images, the bar images untouched? **Yes.**
   Applied 29 Nov (my pick, after the owner's silence on profiling.md O6).
6. Drop the dormant step ledger instead of moving it? **Yes**: its columns come back as METER rows.
   Applied 29 Nov (my pick, revised after the owner asked "what is ledger why would you need that" and "who calls it").
7. How build 139's printed run counters (the phase clocks of `CHECK_SESSION`) survive? **As a ninth tool, the one tool the product turns on.**
   Applied 29 Nov (the coordinator's call on profiling.md O8: move, don't redesign).
   [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]: superseded. The owner: "wrong"; "we noop them when we dont want to measure ... we're just not paying the price to
   run the tooling". The ninth tool stays, Off in the product like every other; its clock is read in the metered images (profiling.md O9).

**Full detail for a builder:** `sheet.md` and `api.txt`. You don't need them to decide.
