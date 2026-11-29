# Locking down the profiling-by-DI beads (ryo-fmx3.1.13.23.4.166.1 to .23)

SIMPLER and ADAPTERS 29 Nov (owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in"): this locked spec reads with the one-trait design (profiling.md, top): "the kit" is the injected `I: Instruments` adapter, `Kit::all_off()`/`AllOff` is `InstrumentsOff`, a real tool is a `ryo_profile` adapter passed by an edge (no `profile` feature, no `with_<tool>`, no `RunCounters` slot, no `thread_cpu` read in an engine crate). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]


[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]

Owner, 29 Nov (verbatim): "why isnt all of the profiling stuff DI'd in? why would you ever have an interface for it?" /
"ok so enumerate over every single crate as a bead and fix this" / on the wrapper being blind below a crate's injected
collaborators: "huh. well that's not good?" / on the fix: "yes this is right" / "eumerwte over each bead and lock it down".

## The agreed design (REVISED 29 Nov: the owner chose "B")

Owner, on two designs (A: the edge wraps injected parts in `Timed<T>`; B: a meter is injected into every crate through
`new` like any other port, called in the crate's own code, a no-op `MeterOff` in product): "B". Before that: "the tools
we're injecting in are just part of the logic. we noop them when we dont want to measure".

1. `ryo_measure` is a DOMAIN crate at the bottom of the graph (`crates/ryo/crates/domain/idiomatic-sh-ryo-measure`):
   imports no Ryo crate; every crate may import it. It holds the `Meter` trait, its point and count newtypes,
   `MeterOff` (zero-sized; every method `#[inline]` and empty, so it compiles away) and `MeterClock` (thread CPU, wall,
   allocations, per-thread table, flushed to `METER` lines), and `CountingAllocator`.
2. **The meter is injected like any other port.** Every service that does measurable work takes `M: Meter` through its
   `new` (generic, never `dyn`; children get it from the edge that composes them, never make their own), keeps it, and
   calls `enter`/`leave` at its points: each public method, and inside it each phase, stage, kernel or function worth
   seeing, with rows in/out where the crate makes rows. Product and gate builds compose `MeterOff`; the `*_metered`
   images compose `MeterClock`. No feature flags in engine crates; no attributes; no wrappers.
3. Points are typed per crate (a `<Crate>Point` enum or newtype in the crate's `types.rs`, mapping to a stable name such
   as `operators.kernel.select`), never bare strings.
4. A point is NOT placed inside per-cell, per-row, per-element or per-token loops; the sheet says so in one line per
   such place. Per-step points (each kernel run, about 1 us) are allowed and carry a landing-gate line: "+0.2%
   instructions or less against build 139 on fastapi and dagster, with MeterOff".
5. Parts worth SWAPPING on their own (kernels, screen checks, phases) are still injected through `new` (owner "yes this
   is right" earlier); list them, but measuring no longer depends on it.
6. Below the points, everything is also measured out of process by crate (Callgrind, perf, heap, allocator calls).
7. Move, don't redesign: mechanisms do not change. No Option, no bare primitives, no check exemptions ever, DI through
   `new`, primitive file names, `<Concept>Service`, kind suffixes kept.
8. The step ledger (`ryo_values::profile`) is dropped (dormant since d93a15aab4; `configure` called nowhere). Its 48
   enter/leave sites are where build 139 put points: use them as the starting list of this crate's points.

## Sources (read only)

- Product repo, read ONLY with `git -C /workspaces/idiomatic-public-benchmark show|grep|ls-tree|log` at TIP=2a207464c
  (build 139) and MAIN=f4ae3bd802. Never check out, cd, run Cargo, commit or push. In zsh quote `"${REV}:path"`.
- Contract pages (in flux: another editor is changing them; read, never write):
  `/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/<folder>/<crate>/{summary.md, sheet.md, api.txt,
  brief.md, moves.tsv}`, plus `PATTERN.md`, `mechanisms.md`, `levers.md` (45 perf levers; each needs a swappable seam),
  `profiling.md`.

## Output: one file per bead, `profiling-beads/<bead-number>-<crate>.md`, exactly this shape

```
# <bead id>: <folder/crate>
OWNS: <one sentence from summary.md>
INJECTED TODAY: <each collaborator its services take through new, with the api.txt line>
## Parts (one row each; every candidate considered, including the ones that stay private)
| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
Decision is `point`, `inject (swappable)`, or `none: per-cell|per-row|per-element|per-token`.
## Constructors after
<every changed `pub fn ...::new(..)` line, in api.txt form, tagged [changed: PROFILING-DI 29 Nov: ..]>
## Traits added
<every new pub trait and method line, api.txt form, with CROSSED>
## Composition (the edge)
<the product line (MeterOff) and the measuring line (MeterClock), as Rust, for this crate's services>
## Points (the crate's point type, api.txt form)
## Landing-gate lines
<one per new per-step seam>
## Removed profiling code
<every profiling item in the crate's current pages that conflicts with B: Profile/ledger, metered/unmetered attributes, Timed wrappers, Env Profile slots>
## Done when
<checkable lines>
## Not checked
```

Every TIP path:line must be real (you will be checked by script). Do not write any other file.

## AMENDMENT (owner, 29 Nov, after "B"): one injected kit holding every tool

Owner: "the way that we inject tools, we should have a data structure which holds all of our tools and we inject that.
That way we are necessarily including all of our tools in every single instance of it." / "It'll be a trait and that's
going to have all of our different tools sitting inside of it ... all those could either be the implementation or a
no-op ... We're necessarily aware of every single thing and have it available for us to run."

So, replacing `M: Meter` everywhere above:
- `domain/measure` holds `pub trait Instruments: Clone + Send + Sync` with one associated type and one getter per tool:
  `Clock` (thread CPU, wall, latency histogram), `Allocations` (calls, bytes), `Counts` (rows in/out, calls, outcomes),
  `Trace` (spans for tracing viewers), `Instructions` (Callgrind collection on/off around a point), `Samples` (perf
  markers), `Heap` (heap snapshot at a point), `Hardware` (cache/branch counters where supported); plus `enter(point)` /
  `leave(start, rows_in, rows_out)` that drive every tool at once. Each tool has its own trait and a zero-sized `<Tool>Off`.
  `Kit<C, A, N, T, I, S, H, W>` implements `Instruments`; `AllOff` is the alias with every slot Off; `Kit::all_off()
  .with_clock(..)` etc. pick tools one by one. `domain/measure` imports nothing and holds only contracts and no-ops.
- The real tools are outbound adapters in `tools/profile_tools` (the one home of our profiling tools), which the edges
  and tools compose; no engine crate imports it.
- Every service takes `I: Instruments` through `new` (generic, never dyn) and calls `self.instruments.enter/leave` at its
  typed points. Product and gate compose `AllOff`; `*_metered` images compose the real kit.

## ENFORCEMENT (owner, 29 Nov: "Yes and then this needs to be enforced for Tastemaker")

Tastemaker rules (entries for tm-entries.md; each bead's "Done when" names the ones that hold its crate):
- `service-takes-instruments`: every `<Concept>Service::new` in an engine crate takes a parameter bounded by
  `ryo_measure::Instruments`, generic (never `dyn Instruments`, never built inside the crate).
- `instruments-composed-at-edge`: real tool types (`tools/profile_tools` adapters, `Kit::all_on`, any non-Off slot) are
  named only in `crates/edges/*` and `tools/*`; no engine crate depends on `profile_tools`.
- `measure-is-pure`: `domain/measure` depends on no Ryo crate and no outside crate; it holds only contracts and Off types.
- `every-tool-has-off`: every tool trait in `ryo_measure` has a zero-sized `<Tool>Off` implementing it and a slot in `Kit`.
- `no-local-timing`: no engine crate calls a clock, allocator counter, tracing span or profiler itself
  (`std::time::Instant`, `cpu_time`, `tracing::span!`, valgrind/perf client calls) outside the injected kit.
Gate G4: 0 real-tool symbols in `tm`, `vec`, `vec_ts`, `vec_rust`, release `ryo`.
