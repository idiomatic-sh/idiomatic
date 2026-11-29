# ryo-fmx3.1.13.23.4.166.23: benchmarks (tools/benchmark, tools/profile_tools, crates/ryo/benchmarks/lint_images)
OWNS: measuring Ryo: rule-by-rule parity with Ruff, Oxlint and Clippy, and the speed, memory, start-up and warm figures of every cell in the plan's bar table. It is not a crate of the product and owns no product concept. After this bead it is also the one home of the real profiling tools: the `ryo_measure` adapters in `tools/profile_tools`, the `*_metered` images, and the by-crate attribution.
INJECTED TODAY: nothing measuring.
- The images call `sdk::Linter::new(languages, workers, cache)` (TIP crates/ryo/crates/executor/benches/lint_image/main.rs:144) and `sdk::print_measurement()` (:157), with `ryo = { .., features = ["bench-hooks"] }` (crates/ryo/crates/executor/benches/lint_image/Cargo.toml:28).
- `profile_tools` is free functions over one `Observer` enum (`Native`, `Samples`, `Heap`, `Instructions`; crates/ryo/crates/benchmark/profile_tools/src/lib.rs:39). It has no dependency and `unsafe_code = "forbid"` (crates/ryo/crates/benchmark/profile_tools/Cargo.toml:15).
- Main's `ProfileToolsPort` and `ProfileUseCase` are restored as decided (DECISIONS 23.4, pick 12). The harness's services are tools, not engine crates, so `service-takes-instruments` does not bind them.

## Parts (one row each; every candidate considered, including the ones that stay private)
TIP paths are under `crates/ryo/crates/`. `L` = `executor/benches/lint_image`; `P` = `benchmark/profile_tools`.

| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| which kit an image links (AllOff or the real kit) | crates/ryo/crates/executor/benches/lint_image/Cargo.toml:28 (`features = ["bench-hooks"]`) | image build | inject (swappable) | the SDK's feature `metered` (bead .20): `vec`, `vec_ts`, `vec_rust` without it, `*_metered` with it | - | L44 |
| the image's global allocator | crates/ryo/crates/executor/benches/lint_image/allocator.rs:22 (`tikv_jemallocator::Jemalloc`) | process | inject (swappable) | plain images: `Jemalloc` as today; `*_metered`: `profile_tools::allocations::adapters::counting::CountingAllocator<Jemalloc>` | - | L34, L35 |
| the image's linter (composed by the SDK) | crates/ryo/crates/executor/benches/lint_image/main.rs:144 (`sdk::Linter::new`) | image run | inject (swappable) | unchanged call; the kit comes from the SDK's build | - | - |
| the image's measurement print | crates/ryo/crates/executor/benches/lint_image/main.rs:157 (`sdk::print_measurement()`) | image run | inject (swappable) | unchanged call; the SDK's `print_measurement` adds METER rows only in `*_metered` (bead .20) | - | - |
| the image build | crates/tastemaker/benchmarks/project/live/images.sh:37 (one `cargo build` for the vec bins) | image build | inject (swappable) | a second `cargo build --features metered --target-dir "$target/vec_metered"` for `vec_metered vec_ts_metered vec_rust_metered`, so feature unification never meters a gate image | - | - |
| the observer set | crates/ryo/crates/benchmark/profile_tools/src/lib.rs:39 (`enum Observer`) | profile run | inject (swappable) | `Observer` gains `CacheSim`, `Counters`, `Io`, `OffCpu` (profiling.md M3), each one observer per run | - | L44, L45 |
| simulated cache and branch misses | crates/ryo/crates/benchmark/profile_tools/src/lib.rs:135 (`--cache-sim=no`), :136 (`--branch-sim=no`) | profile run | inject (swappable) | `Observer::CacheSim`: Cachegrind with both `=yes` (P15, P16) | - | - |
| the collector's image profile | crates/ryo/crates/benchmark/src/application/image_profile.rs:191 (`profile`) | profile run | inject (swappable) | `benchmark-collector profile image:<name> <workload> --by-crate --observers <list>` | - | L44 |
| the workload profile (native, samples, heap, instructions) | crates/ryo/crates/benchmark/src/application/profile_workload.rs:38 (`profile`) | profile run | inject (swappable) | the same `--by-crate` roll-up over each observer's output | - | L44 |
| one instruction, sample, heap site or allocator call attributed to a crate | crates/ryo/crates/benchmark/profile_tools/src/lib.rs:548 (`instruction_total`, whole run only today) | per element | none: per-element | out of process: source file of the debug line table, then the package whose manifest directory holds it | - | - |
| the start-up clock the image prints (`HARNESS_STARTUP`) | crates/ryo/crates/executor/benches/lint_image/main.rs:152 | image run | inject (swappable) | stays the image's own (a tool, outside `no-local-timing`); build 139's three keys unchanged | - | - |

## Constructors after
No engine constructor. These are the tool-side factories and adapters in `tools/profile_tools`, in api.txt form (that crate has no api.txt; written for the review):
```
pub type profile_tools::instruments::types::MeteredKit = ryo_measure::Kit<profile_tools::clock::adapters::thread::ThreadClock, profile_tools::allocations::adapters::counting::CountingAllocations, profile_tools::counts::adapters::rows::RowCounts, profile_tools::trace::adapters::tracing::TracingTrace, profile_tools::instructions::adapters::callgrind::CallgrindInstructions, profile_tools::samples::adapters::perf::PerfSamples, profile_tools::heap::adapters::jemalloc::HeapSnapshots, profile_tools::hardware::adapters::perf_event::HardwareCounters>  [new: PROFILING-DI 29 Nov: every slot real; what the *_metered images and the metered `ryo` compose]
pub fn profile_tools::instruments::factory::metered() -> profile_tools::instruments::types::MeteredKit  [new: PROFILING-DI 29 Nov: `Kit::all_off().with_clock(..)...with_hardware(..)`; reads `RYO_INSTRUMENTS` (a comma list of tool names; default `clock,allocations,counts`) once at the first call; a tool not listed returns at enter on one relaxed load, so one run turns on one or two observers (profile_tools' rule: never count one observer in another)]
pub fn profile_tools::instruments::factory::thread_clock() -> profile_tools::clock::adapters::thread::ThreadClock  [new: PROFILING-DI 29 Nov]
pub fn profile_tools::instruments::factory::counting_allocations() -> profile_tools::allocations::adapters::counting::CountingAllocations  [new: PROFILING-DI 29 Nov]
pub fn profile_tools::instruments::factory::row_counts() -> profile_tools::counts::adapters::rows::RowCounts  [new: PROFILING-DI 29 Nov]
pub fn profile_tools::instruments::factory::tracing_trace() -> profile_tools::trace::adapters::tracing::TracingTrace  [new: PROFILING-DI 29 Nov]
pub fn profile_tools::instruments::factory::callgrind_instructions() -> profile_tools::instructions::adapters::callgrind::CallgrindInstructions  [new: PROFILING-DI 29 Nov]
pub fn profile_tools::instruments::factory::perf_samples() -> profile_tools::samples::adapters::perf::PerfSamples  [new: PROFILING-DI 29 Nov]
pub fn profile_tools::instruments::factory::heap_snapshots() -> profile_tools::heap::adapters::jemalloc::HeapSnapshots  [new: PROFILING-DI 29 Nov]
pub fn profile_tools::instruments::factory::hardware_counters() -> profile_tools::hardware::adapters::perf_event::HardwareCounters  [new: PROFILING-DI 29 Nov]
pub const fn profile_tools::allocations::adapters::counting::CountingAllocator::new(A) -> Self where A: core::alloc::GlobalAlloc  [new: PROFILING-DI 29 Nov: const, for a `#[global_allocator]` static; was edges/measure's `CountingAllocator` (O3), moved here as a real tool]
```

## Traits added
None. The eight tool traits are `ryo_measure`'s (bead .22). Real adapters, one per tool, each with the build-139 mechanism it carries:

| Tool trait (ryo_measure) | Real adapter (tools/profile_tools) | What it does | Built from (TIP) | Outside crate |
|---|---|---|---|---|
| `Clock` | `clock::adapters::thread::ThreadClock` | thread CPU and wall at enter and leave, self time (nested points subtracted), log2 latency histogram (p50, p90, p99, max); a per-thread table keyed by the `&'static` name's address, one registration per thread, merged by `lines` | crates/ryo/crates/executor/src/bench_support.rs:3 (`thread_cpu`); crates/ryo/crates/values/src/profile.rs:40 (the per-thread table) | `cpu-time` (=1.0.0, already the images') |
| `Allocations` | `allocations::adapters::counting::CountingAllocations` over `CountingAllocator<A>` | allocator calls and bytes on the calling thread between enter and leave | crates/ryo/crates/executor/benches/lint_image/allocator.rs:22 (the allocator it wraps) | none (std `GlobalAlloc`; needs `unsafe impl`) |
| `Counts` | `counts::adapters::rows::RowCounts` | calls, rows in, rows out, outcome counts per point | crates/ryo/crates/values/src/profile.rs:113 (`leave(.., rows, ran)`) | none |
| `Trace` | `trace::adapters::tracing::TracingTrace` | one `tracing` span per point, for tracing-chrome or tracing-flame | crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:604 (`info_span!`) | `tracing` (workspace) |
| `Instructions` | `instructions::adapters::callgrind::CallgrindInstructions` | Callgrind client request toggle-collect at enter and leave (run with `--collect-atstart=no`); a no-op outside Valgrind | crates/ryo/crates/benchmark/profile_tools/src/lib.rs:130 (whole-process Cachegrind today) | `crabgrind` (Valgrind client requests), or the request sequence written in the crate |
| `Samples` | `samples::adapters::perf::PerfSamples` | enables and disables perf through its `--control fifo:` at enter and leave | crates/ryo/crates/benchmark/profile_tools/src/lib.rs:43 (`Observer::Samples`) | none (writes the fifo) |
| `Heap` | `heap::adapters::jemalloc::HeapSnapshots` | jemalloc `stats.allocated` and `stats.resident` at leave (live bytes, peak) | crates/ryo/crates/benchmark/profile_tools/src/lib.rs:45 (`Observer::Heap`) | `tikv-jemalloc-ctl` |
| `Hardware` | `hardware::adapters::perf_event::HardwareCounters` | cycles, instructions, cache and branch misses through `perf_event_open`; lines say `unsupported` where the PMU refuses (this host: O5) | none today | `perf-event2` |
Each adapter runs `ryo_measure::fixtures::contract::tool_contract` in its test.

## Composition (the edge)
What each image composes:

| Image | Package, binary | Features | Kit | Allocator | Used for |
|---|---|---|---|---|---|
| `tm` | Tastemaker bench package (live/Cargo.toml) | its pinned Ryo release | none (old Ryo; no kit until Tastemaker moves) | jemalloc | bar cells |
| `vec`, `vec_ts`, `vec_rust` | `ryo-lint-images` (`crates/ryo/benchmarks/lint_images`), bins `vec*` | `ryo/bench-hooks` | `ryo_measure::AllOff` | jemalloc | bar cells, G1-G4 |
| release `ryo` | `idiomatic-sh-ryo` | defaults | `ryo_measure::AllOff` | jemalloc | start-up cells, G4 |
| `vec_metered`, `vec_ts_metered`, `vec_rust_metered` | `ryo-lint-images`, bins `*_metered` (`required-features = ["metered"]`, each a thin `bin/vec_metered.rs` holding `include!("vec.rs");`) | `ryo/bench-hooks`, `ryo/metered` | `profile_tools::instruments::types::MeteredKit` | `CountingAllocator<Jemalloc>` | METER rows (P7-P9, P35); never a bar cell (O6) |
| metered `ryo` | `idiomatic-sh-ryo --features metered` (built by `benchmark-collector profile image:ryo_metered`) | `metered` | `MeteredKit` | jemalloc | METER rows for `query run`/`query validate` |
| crate benches (`crate:<lib>`) | each crate's `benches/performance.rs` | none | `AllOff` (engine crates may not name real tools) | the bench's | per-crate process measures through observers (M4) |

```toml
# crates/ryo/benchmarks/lint_images/Cargo.toml
[features]
metered = ["ryo/metered", "dep:profile_tools"]
[dependencies]
profile_tools = { package = "idiomatic-sh-profile-tools", path = "../../../../tools/profile_tools", optional = true }
[[bin]]
name = "vec_metered"
path = "bin/vec_metered.rs"
required-features = ["metered"]
# (and vec_ts_metered, vec_rust_metered)
```
```rust
// crates/ryo/benchmarks/lint_images/allocator.rs: one more static, chosen by the feature
#[cfg(all(feature = "metered", /* the jemalloc targets */))]
#[global_allocator]
static GLOBAL: profile_tools::allocations::adapters::counting::CountingAllocator<tikv_jemallocator::Jemalloc> =
    profile_tools::allocations::adapters::counting::CountingAllocator::new(tikv_jemallocator::Jemalloc);
```
The collector's by-crate attribution: `benchmark-collector profile <target> --by-crate --observers <list> --out DIR`.
- Targets: `image:<vec|vec_ts|vec_rust|ryo|tm|*_metered> <workload>`, or `crate:<lib>`.
- Output: each observer's raw output, plus `by-crate.json` = `{"target", "kinds": {"<measure id>": {"<lib>": {"value", "unit"}}}}`.
- One rule attributes every observer: the source file of the debug line table belongs to the package whose manifest directory holds it (`cargo metadata`). For build 139's images the rule reads `checks/crate-map-from-moves.tsv`.
- The logic moves from the evidence script `build/one-engine/scripts/price-root-split.py` (`PRICE_BY_CRATE`, its :440 and :525) into `tools/profile_tools/src/attribute/service.rs`, with the collector's application `profile_by_crate`. It covers Callgrind (P13, P14, P21), perf samples (P6), heaptrack (P20, P22), the I/O shim (P29, P30) and Cachegrind sim (P15, P16).

## Points (the crate's point type, api.txt form)
None. The benchmarks are tools: they compose kits and read METER rows, and open no point of their own.

## Landing-gate lines
- G1, the zero-cost seam of every point in every crate: `PRICE_BY_CRATE=1` over `vec` (fastapi, dagster), `vec_ts` (hono) and `vec_rust` (ripgrep), all composing AllOff. Every crate is at +0.2% instructions or less against build 139.
- The metered images are never judged against a bar. Their own overhead is reported, not gated: the METER rows carry the call counts, and `ryo_measure`'s bench prices one point.

## Removed profiling code
- profiling.md 1.4 and 6.2 (row "benchmarks (tools)", design A) are replaced by this bead:
  - "every `pub trait` of `tools/benchmark`'s USE CASES and PORTS (through the SDK's re-export `ryo::measure`)" metered. Removed: the harness takes no kit, and the SDK has no `ryo::measure` resource;
  - the metered image set composing `MeterClock`;
  - `metered_images_build`, which becomes `metered_images_build_and_print_meter_rows` below.
- profiling.md 1.5, G4 extended `Metered|MeterClock|RecordingMeter|CountingAllocator`: the pattern is replaced by the real-tool pattern below.
- edges/measure/api.txt (design A): `Timed::new(x, spans.clone())` in a metered image's composition, `Spans::new()` once per run, and `CountingAllocator` in that crate. The allocator now lives in `tools/profile_tools`.
- The benchmarks sheet's four `[superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped ..; the injected instruments kit's points replace it (domain/measure)]` tags (sheet.md:205, :218, :419-421) are flagged, not removed. They mark main's `ProfileUseCase` and the collector's `check_profile`, `corpus_profile` and `image_profile` as superseded, but those are out-of-process profilers (heaptrack, perf, Callgrind), not the step ledger, and DECISIONS 23.4 / pick 12 restored them. They stay. The tags should be withdrawn by that sheet's editor.

## Done when
- `bash crates/tastemaker/benchmarks/project/live/images.sh REV OUTDIR vec vec_ts vec_rust vec_metered vec_ts_metered vec_rust_metered` builds the six binaries. The three plain ones come from a cargo run without `--features metered`, and the three metered ones from a separate run with it.
- **Gate G4** (gate-nocopy.md G4, extended; Tastemaker `instruments-composed-at-edge` proved on the built images). The command is `nm --defined-only OUTDIR/{tm,vec,vec_ts,vec_rust,ryo} | grep -cE 'Crossings|CountingStore|CountingAllocator|RecordingCounts|profile_tools|ThreadClock|CountingAllocations|RowCounts|TracingTrace|CallgrindInstructions|PerfSamples|HeapSnapshots|HardwareCounters'`. It is checked three ways:
  - the command prints 0;
  - every gate image's stderr on fastapi holds no line starting `METER`;
  - a planted failure (`vec` built with `--features metered` into a scratch `OUTDIR`) makes the same command print more than 0 and the gate exit non-zero.
  This is not the benchmarks sheet's row "G4" (`landing-gate.sh` always exits 0). Same name, other row: see "Not checked".
- `vec_metered` on fastapi, with `RYO_INSTRUMENTS=clock,allocations,counts`, exits 0 with the same findings as `vec`, byte for byte. Its stderr holds build 139's lines first, then `METER\tclock\t..` rows naming every crate's points that the run crosses: lint (bead .18), the SDK's two `sdk.linter.*` points (bead .20), and the engine crates' points from their beads.
- `benchmark-collector profile image:vec fastapi --by-crate --observers native,samples,heap,instructions,cachesim,counters,io --out /tmp/vec-profile` writes `/tmp/vec-profile/by-crate.json`, which names every new library on the lint path in each per-crate kind. `checks/profiling.py outputs /tmp/vec-profile` prints nothing.
- `benchmark-collector profile crate:ryo_measure --observers instructions` reports `all_off_probe` Ir equal to `bare_probe` (bead .22).
- `cargo test --manifest-path tools/Cargo.toml -p idiomatic-sh-profile-tools` passes `tool_contract` for each of the eight adapters, plus three more:
  - `by_crate_lists_every_crate` (two crates' files in a fixture trace);
  - `observer_unsupported_is_recorded_not_numbered` (P17 on this host);
  - `metered_images_build_and_print_meter_rows`.
- `cargo tree -p <every engine crate> -e normal,dev | grep -c idiomatic-sh-profile-tools` prints 0 for each. This is Tastemaker `instruments-composed-at-edge`: only `crates/edges/*`, `crates/ryo/benchmarks/lint_images` and `tools/*` depend on it.
- `tm check` over `tools/profile_tools`, `tools/benchmark` and `crates/ryo/benchmarks/lint_images` reports 0 violations of `instruments-composed-at-edge`. `measure-is-pure` and `every-tool-has-off` hold `ryo_measure` (bead .22). `service-takes-instruments` and `no-local-timing` do not apply here: these are tools.

## Not checked
- UNRESOLVED: two different "G4"s. gate-nocopy.md's G4 is "no test-only code in a release image" (this bead extends it), while the benchmarks sheet's G4 row is "`landing-gate.sh` always exits 0". The BRIEF's ENFORCEMENT means the first. The second should be renumbered by that sheet's editor.
- UNRESOLVED: `profile_tools` has `unsafe_code = "forbid"` (TIP crates/ryo/crates/benchmark/profile_tools/Cargo.toml:15), and `CountingAllocator` needs one `unsafe impl GlobalAlloc`. Either the counting allocator gets its own small package under `tools/` (my pick: `tools/profile_tools/allocator`, with `unsafe_code = "deny"` and the one impl), or the lint is lowered for one module, which "no ignores" forbids.
- The outside crates named for the adapters (`crabgrind`, `tikv-jemalloc-ctl`, `perf-event2`) are candidates by "pick the standard crate". I did not check their versions or licences.
- `RYO_INSTRUMENTS` is a runtime switch inside the real tools of the metered images only. Whether the owner wants that or one image per tool set is open. I picked the switch so that there is one metered image set.
- The SDK and the command line are published, and an optional dependency on unpublished `profile_tools` blocks their `cargo publish` (bead .20).
- No image was built and no profile was run (no Cargo, as the brief says).
