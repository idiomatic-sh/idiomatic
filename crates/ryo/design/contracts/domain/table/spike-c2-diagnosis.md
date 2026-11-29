# Table spike C2: why it failed two bars (bead ryo-fmx3.1.13.23.4.165)

This was a measurement-only run. No engine code was edited and nothing was built. The images are the ones spike-c2.md used:
- build 139: `vec` e7917459..
- img-c: 910ce71b..
- img-k2: 681ecbd3..

Every heap run below checked those sha256s and gave findings equal to the reference.

RESULT dagster peak: the cause is how each step's prep makes the shape it writes with. The contract's `prepare(&Shape)` forces it, and the spike's code makes it worse.
RESULT fastapi core/alloc: same cause as the dagster peak. Generic-code relabelling does not explain it.

## Hypotheses and verdicts

| id | claim | verdict | deciding number (tool) |
|---|---|---|---|
| h1 | The fastapi `core`/`alloc` OVERs are generic code relabelled from the executor into names-mode `core`/`alloc` (iterator adaptors, `Vec` growth) while the work stays the same | **refuted** | Relabelling exists, but it runs the other way: `Vec<u32>::extend_desugared` (−1,888,922 Ir) and `extend_trusted<Range<u32>>` (−1,406,537) were out-of-line in build 139's `ksel_one` and are inlined into `Store::distinct`, so 3.3 M Ir left `alloc`. The sort instantiations renamed `ksel_one` to `distinct`, and `u64` to `CellWord`, and net to −45 k Ir. Callgrind per function, median of 3 passes per arm (`runs/spike-c2-diagnosis/fn-sc2-{c,k2}-fastapi.tsv`) |
| h2 | Extra `Vec` growth in the routed paths (writer `gather` with room 0) | **refuted** for growth in the paths' own columns | `do_reserve_and_handle` calls from `ksel_one` + `Writer::gather`: 36,631 to 1,316 + 35,351 (+36). The same reserves, moved. |
| h3 | C's keyed read (`column_into` + caller `Vec` + `collect`) grows vectors | **confirmed, C only, small** | `antijoin_kernel::over` gains +17,377 reserve calls and +17,379 malloc calls in C. K2 has +105 reserve calls and none of the mallocs (the key pool). |
| h4 | Each step prep now builds the step's names and types again, and drops them again (`shape_of` then `Store::prepare` then `drop Shape`), along with column-number lists | **confirmed: the whole `core` OVER and most of `alloc`** | fastapi, C (K2 within 0.1 M): `drop_glue<Shape>` +1,077,019 (new); `Formatter::pad` +798,063; `drop_glue<select_kernel::Prep>` +419,281; `drop_glue<antijoin_kernel::Prep>` +103,044. That is 2.40 M of `core`'s +2.34 M (K2 +2.41 M). In `alloc`: `String::write_str` +2,022,219 (+38,003 calls, the `to_string` of every column name), `Rc<Vec<String>>::drop_slow` +1,340,631, `Rc<Vec<Ty>>::drop_slow` +496,226, `Box<[ColumnNumber]>::from_iter` +993,928. That is 4.85 M of `alloc`'s +5.16 M (K2 +4.05 M). |
| h5 | The malloc rise (+0.98% C, +0.74% K2 fastapi; +0.31% K2 dagster) comes from the same preps | **confirmed** | malloc calls by caller, fastapi K2: `Store::prepare` +70,063, `shape_of` +47,040, `finish_grow` +38,259 (the `to_string` grows), `Box<[ColumnNumber]>` +10,073. That is 165,435 of the net +152,938, after the −17,380 that K2 saves in `keyed_ok`. Dagster K2: +145,653, +94,393, +77,913 and +20,902, net +226,912. |
| h6 | The dagster peak rise is noise in RSS | **refuted** | Exact requested-heap high water (jemalloc hook observer, below), 2 runs per arm, dagster: build 139 1,218,357,424 / 1,217,718,280; C 1,229,487,158 / 1,235,427,835 (mean **+14.4 MB, +1.18%**); K2 1,225,179,601 / 1,226,410,159 (mean **+7.75 MB, +0.64%**) |
| h7 | The dagster rise is one large buffer (a pool, the key list, a bigger `Vec` doubling) | **refuted** | Every live block of 1 MiB or more at the peak is recorded exactly. The big set is the same in every arm: 74-76 blocks, led by the 201 MB `Vec<Observation>` growth in `check_session::visit`; its total moves with where the peak lands (event about 28 k or about 38 k), never with the arm. The whole rise is in blocks under 1 MiB: build 139 882.3 / 894.8 MB, C 906.6 / 909.3, K2 899.8 / 891.6 (`heap/big-at-peak-dagster.txt`) |
| h8 | The dagster rise is the step preps' own heap, held by live `Exec`s at the peak | **confirmed (sampled attribution, ±30%)** | Exact: `select_kernel::Prep` is 160 B in build 139 and 216 B in the spike (+56 B: `shape`, `tab_cols`, `base_cols`, `tab_width`). Sampled: about 25-48 k select preps are live at dagster's peak, which is +1.4 to 2.7 MB. Blocks allocated under `Store::prepare` (the private names and types) estimate 3.2 / 6.9 / 5.7 / 5.5 MB live at the peak, and the `Box<[ColumnNumber]>` lists 0.3-0.5 MB. Total about 8 MB, which is K2's whole +7.75 MB. C's further ~6.7 MB is not attributed; C's own two runs differ by 5.9 MB. |
| h9 | The fastapi peak result (C −1.9%, K2 +0.96% RSS) is real | **refuted** | Exact requested-heap high water, fastapi: build 139 612,017,444; C 611,704,708 (−0.05%); K2 612,627,485 (+0.10%) |

## Cause, and whether it is the contract's or the spike's

Both failures have one cause. It is a cost per step prep that build 139 does not have.

Build 139's preps share the step schema's `Names`/`Tys` (`Rc` clones):
- the antijoin: `empty: Rc::new(Table::with(sc.names.clone(), sc.tys.clone()))`;
- `ksel_one` reads the schema at run time through `self.empty(run, node)`.

Each spike prep makes a private copy instead:
1. `shape_of(&sc.names, &sc.tys)` builds a `Shape`, with one `Box<str>` per column.
2. `Store::prepare` turns each name back into a `String` with `n.0.to_string()`. On `Box<str>`, `to_string` goes through `Display` and `Formatter::pad`.
3. It allocates a new `Rc<Vec<String>>` and a new `Rc<Vec<Ty>>`.
4. The `Shape` is dropped.

Each prep also boxes up to three `[ColumnNumber]` lists that repeat `items`, and every kernel-2 prep prepares an empty shape it never writes with.

Build 139 makes these preps per `Exec`. There are about 2,470 `Exec`s per run on both benches, and 25,553 prepares per run on fastapi and 53,856 on dagster (`drop_glue<Shape>` calls). So "once per step at prep" (api.txt:64, :67) still means tens of thousands of copies a run. The preps live as long as their `Exec`, which is why about 8 MB is live at dagster's peak.

Estimate (inference, not measured as one number): the per-prep machinery costs about 30 M Ir on fastapi:
- 10.1 M Ir directly in the functions above;
- about 165 k extra malloc/free pairs at about 114 Ir each, which is jemalloc's average in this trace.

That is about 0.15% of fastapi. Without it, K2's −0.171% total would be about −0.3%.

- **Contract.** api.txt:67 promises "the tip's `Names`/`Tys` shared with the step's schema, never copied per table". But `prepare(&mut self, &Shape) -> Prepared` receives a borrowed value whose names are owned `Box<str>`s (api.txt:102, :118). From that, a store can only copy. With one prepare per step per `Exec`, the copy is per prep, and api.txt:64 says nothing about the copy. The signature makes a copy certain: two `Rc`s, two `Vec`s and one `String` per column, held for the prep's life. The spike did not invent the copy. On fastapi, everything per prep comes to 165,435 / 25,553 ≈ 6.5 allocations.
- **Implementation.** The spike made the cost about twice as large as the contract forces:
  - `to_string` through `fmt`: `Formatter::pad` and `write_str`, +2.8 M Ir;
  - building the `Shape` and dropping it again: `shape_of`, 47 k mallocs;
  - the empty kernel-2 shape: 2 `Rc`s per prep;
  - three column-number lists that repeat `items`.

  C's keyed read (h3) is also the spike's own choice, and K2 already removed it.

## Sheet changes

1. **table api.txt:102 (`Shape`)**. After "a value", add: "shared: its columns sit behind one `Rc`, so `Clone` is a reference count (the tip's `Names`/`Tys`). The step schema is the `Shape`. No caller builds a `Shape` from names at prep."
2. **table api.txt:67 (`Tables::prepare`)**. Replace "the tip's `Names`/`Tys` shared with the step's schema, never copied per table" with: "keeps a clone of the step's `Shape` (a reference count) and copies no column name. Spike C2: a copy per step prep cost +165 k mallocs and about 10 M Ir of direct cost on fastapi (+0.65% `alloc`, +0.20% `core`), and about 8 MB at dagster's peak (+0.64%)."
3. **operators sheet (the kernel preps, rows 42/43 of the table sheet)**:
   - a prep holds its item columns once, as `ColumnNumber`, with no parallel list beside `items`;
   - a kernel that never calls `write` holds no `Prepared`;
   - a step prep adds no heap beyond build 139's, apart from the shared `Shape` clone.

## Note for bead ryo-fmx3.1.13.23.4.137: is a +0.5% peak bar on fastapi measurable?

Not with RSS on 5 paired runs:
- **Spread.** Build 139's 10 fastapi runs (the base arms of sc2-c and sc2-k2, same `vec`) span 636.8-663.1 MiB, with a standard deviation of 1.08% per run.
- **5-run medians.** Over all 252 ways to split those 10 runs into two groups of 5, the medians differ by more than 0.5% in 16.7% of splits. The 95th percentile is 1.04%. So an identical binary fails a +0.5% bar about one time in six (counting both directions).
- **Runs needed.** For a median difference whose 2σ is ≤ 0.5%, you need about 2·(1.2533·1.08/0.25)² ≈ 59 runs per arm.

The exact requested-heap high water from the jemalloc hook observer (`heap.so`, `RAYON_NUM_THREADS=1`) is about 10 times tighter:
- repeats differ by 0.05% (build 139, dagster), 0.10% (K2) and 0.48% (C), because the high water lands at one of two events;
- on fastapi it separated the arms to −0.05% and +0.10%, where RSS read −1.9% and +0.96%.

Recommendation: judge the peak bar on the observer's requested-heap high water, median of 3 runs per arm, and keep RSS as an informational line. Why RSS moves more than the heap (inference): jemalloc returns dirty pages by time-based decay, so RSS at the high water depends on wall time.

## Not measured

- C's dagster rise beyond about 8 MB (+6.7 MB on average): not attributed. C's own two runs differ by 5.9 MB.
- Sampled attribution under 1 MiB is an inverse-probability estimate (heap-report.py's weights; ±30% at about 40 k small blocks). Only the per-block `Prep` size (+56 B) and the high-water totals are exact.
- No arm was rebuilt to remove the prep copies (no Cargo). "Without it, about −0.3%" is inference.
- TypeScript, Rust and Tastemaker: not run. The spike built only `vec`.

## Commands and outputs

**Heap tool.** heaptrack cannot see these images' heap. jemalloc is linked statically, with local symbols (`t _rjem_malloc`, `t _rjem_sdallocx`), so `LD_PRELOAD` interposition catches only glibc's few `malloc` calls. A jemalloc profile is not available either: `_RJEM_MALLOC_CONF=stats_print:true,prof:true` prints `Invalid conf pair: prof:true` and `config.prof: false` for both build 139 and img-k2. I used the earlier allocation studies' jemalloc hook observer, `/workspaces/idiomatic-target/ryo-tm-map/heap.so`, with `MAP_CTL` set to `_rjem_mallctl`. It gives:
- the exact requested-heap high water;
- an exact record of blocks of 1 MiB or more;
- a sample of smaller blocks with probability size/1 MiB.

**Callgrind.** I re-read the spike's own price-line traces. Nothing was re-run.
`python3 -I runs/spike-c2-diagnosis/scripts/fndiff.py runs/price-line/sc2-{c,k2}/fastapi runs/spike-c2-diagnosis/fn-sc2-{c,k2}-fastapi.tsv`, and the same for sc2-k2/dagster. This is the exclusive Ir per function, median of the three pinned passes per arm (CPUs 4-9), through price-callgraph.py's `graph()`. Caller queries used `scripts/callers.py`. The `.edges.json` dumps were deleted after use; `fndiff.py` writes them again.

**Heap runs.** Recorded load: 0.2 at start, up to 4.96 by the end. No timing figure is used from these runs. The command was:

```
bash -c 'bash /workspaces/ryo-poc-evidence/next/build/ports/wait-timing-window.sh spike-c2-diagnosis && flock /workspaces/.measure.lock flock /workspaces/.tm-full.lock flock -s /workspaces/.quiet.lock env TIP_PYTHON_PACK=/workspaces/idiomatic-target/ryo-redo-empty/tm-int/tip-2a207464c-5a3556d2/crates/ryo/languages/python/benchmarks/linters/ruff taskset -c 4-9 python3 -IB runs/spike-c2-diagnosis/scripts/heap-run.py <image dir> <fastapi|dagster> <label> runs/spike-c2-diagnosis/heap'
```

`heap-run.py` builds the request with price.py's own `inputs()`. The runs went in this order: fastapi build 139, C, K2; then dagster build 139, C, K2, twice. Each run's record is `heap/<label>-<bench>.json` (the observer's `HEAP` line, rusage, equality). The peak tables are `heap/*-peak.tsv` (`scripts/heap-peak.py`) and `heap/big-at-peak-dagster.txt` (`scripts/heap-big.py`). The `.heap.bin` records were deleted after attribution.

**Peak-bar noise.** Computed from `runs/sc2-{c,k2}-fastapi-{0..4}-base.json`.
