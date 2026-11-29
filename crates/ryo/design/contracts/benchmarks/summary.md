# benchmarks: one page

**What it does.** Measures Ryo: rule-by-rule parity with Ruff, Oxlint and Clippy, and the speed, memory, start-up and
warm figures of every cell in the plan's bar table. It is not a crate and owns no product concept.

**Where that code is today.** The shared harness `benchmark` (72,000 lines, 292 tests, plus `profile_tools` and
`benchmark_contracts`), three linter benches (418 + 70 + 96 rules, 16,888 cases), four whole-run images (`vec`,
`vec_ts`, `vec_rust` beside the executor, `tm` in Tastemaker), the Asymptote locks, and about twenty gate scripts in the
evidence repository. Today eight internal Ryo names are reached by benchmarks; after the rebuild, none.



**How it is measured.** It does the measuring: `ryo_profile` (outbound/profile, published) holds the real tools behind the kit's slots [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"] [was: tools/profile_tools], the plain images and `tm` compose `InstrumentsOff` and read build 139's clock keys only from the metered images [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8], the collector attributes every observer by crate (`--by-crate`), and the metered images pass the real kit through `Linter::instrumented`. Its own benches stay as drafted. [new: PROFILING 29 Nov] [changed: SIMPLER 29 Nov: owner "simplify it"]

SIMPLER 29 Nov: `Instruments` has no clock read (`enter`, `leave`, `outcome` only), so this crate reads no thread CPU: build 139's clock keys it fed (`ScanClocks`, `child_cpu`/`worker_cpu`, `workers_cpu`, the `CHECK_SESSION` clock keys) are `ryo_profile::outbound::instruments::adapters::run_counters::adapter::InstrumentsRunCountersAdapter`' readings at this crate's points, printed by that adapter as one `CHECK_SESSION clocks` line under build 139's names; the fields that carried them are removed from api.txt. [changed: SIMPLER 29 Nov: owner "simplify it"]

## The public API

There is no listing: the benchmarks offer nothing to Ryo. What must stay fixed is how each one is run.

```sh
# Parity and in-repo numbers, per linter (Asymptote runs these; the collector is shared with Tastemaker and Asymptote).
benchmark-collector bench   crates/languages/idiomatic-sh-ryo-{python,typescript,rust}/benchmarks/linters/{ruff,oxlint,clippy}   # from crates/ryo; was languages/<lang>/.. (REVIEW 29 Nov: J3)
benchmark-collector profile crates/languages/idiomatic-sh-ryo-{lang}/benchmarks/linters/{linter}     # phase clocks, CPU samples, heap sites
# Build the four images from source at a revision (the one builder).
images.sh REV OUTDIR [tm vec vec_ts vec_rust]
# One linter request end to end through the SDK; findings out as JSON lines.
vec|vec_ts|vec_rust [--retain-findings] PACK REQUEST OUTPUT
# The Tastemaker check, and replays of captured calls.
tm check --format sarif
tm --tm-batch MANIFEST OUT [--workers N]
# The gate against a reference, in a quiet window.
short-check.sh REV_OR_TREE [--images DIR]           # findings equal on twelve workloads, tests, identity receipts
window-nine.sh TAG b139=DIR@REV,new=DIR@REV         # every bar cell: quiet-nine, startup-nine, window-warm, keeper-live
price.py MODE TAG [project...]                      # findings equality, CPU and peak per project
three-scores.py TAG                                 # the Ruff, Oxlint and Clippy parity scores
price-line-run.py REV IMAGES MODE [project...]      # instruction counts (Callgrind), bucketed by crate
# Smaller benches.
(Rust bench) --package <crate>                      # micro-benches and each language's provider bench (divan)
edit_matrix.py SPEC EVIDENCE                        # retention: a retaining run against ordinary evaluation, after edits
bench.py measure ..                                 # Tastemaker check bench: release against candidate on 294 cases
```

The images also print fixed stderr lines (`CHECK_SESSION live` with seven phase clocks, `HARNESS_STARTUP`, ...) and one
tracing event (`ryo::node_counters`); the scripts read them by name, so their names and meaning are part of this list.

## The contract: what each benchmark measures and must keep measuring

1. **Parity:** each rule's findings against its cases and against the pinned reference linter, scored the same way
   (Ruff from its frozen case file, Oxlint and Clippy from the packs' own cases).
2. **The bar cells:** CPU and peak memory on one and ten workers, start-up, warm and one-edit, for django, pandas,
   fastapi, dagster, hono, vite, ripgrep, clap and the Tastemaker check, each through the same process and the same
   command line as build 139, so every figure stays comparable with it.
3. **Through the front door only:** every benchmark calls Ryo the way a user does (the SDK, a language's `linked()`),
   crossing in once per process; none names an engine crate, so moving engine code can never break a measurement.
4. **Measuring costs no more than at build 139:** clocks are read per file and phase, never per step, and any digest
   is computed after the timed run.
5. **The same answers:** the reference findings, pinned images and frozen pack are checked by digest before any
   comparison, and the gate fails, never warns, on a changed answer or a cell worse than build 139 beyond its noise floor (gate-outcome.md).

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | Benchmarks may depend only on the SDK and the languages (`sdk`, `python`, `typescript`, `rust`; the `tm` image also the other six languages and Tastemaker); a provider bench also on its own language contract, a micro-bench on its own crate. The executor lines leave four manifests. | every build |
| Tastemaker rules | `crate-benchmark`, `nu-hex-benchmark`, `crate-benchmark-contracts`, `nu-hex-benchmark-contracts`, `benchmark-collector`, `benchmark-doc-page`, `crate-layers`, `provider-imports`; the harness allowlist loses `values` and gains the nine languages for the moved Ryo tests; an allowlist on the lint images and on each linter bench holds "no benchmark names an engine crate" [changed: REVIEW 29 Nov: E4: the existing allowlist rule, not a new one; the entries are for tm-entries.md (review.md, Needs)]. | pre-commit and CI |
| Tests carried and added | Carried: the harness's 292 tests and 256 scenarios, `benchmark_contracts`' 32 and 26, the linter benches' 9 + 4 + 4 tests and 16,888 cases, the 294 Tastemaker cases, `image_sources`. Received from Ryo [changed: REVIEW 29 Nov: A1, I3]: the validate oracle and the replay tests that run Tastemaker's rules (the 18 scenarios and four more), now built over the SDK alone. Added: one smoke test that `vec` prints every `CHECK_SESSION live` key as a number, one that the image still ends without a teardown (perf row 57); one planted failure per gate step that must turn it red; the lost Ruff bench tests restored where the behaviour still exists. | the crates' tests |
| Asymptote locks | Keyed by tool and benchmark name, so a move keeps them; the run template is rewritten so `{lang}` still captures `python`. Three operations pointing at deleted tests are re-pointed, never deleted. A new lock holds the Python fill bench's `ns-per-element`, `ns-per-element-4n` and `growth-percent`. | every Asymptote run |
| The gate against build 139 | Build 139's images (`/workspaces/ryo-reference-images/2a207464c/`) and the new tree's run in one quiet window; digests checked first; same findings on all twelve workloads; no cell worse than build 139 beyond its measured noise floor (gate-outcome.md). Re-checked 28 Nov: build 139 is byte-equal to the reference findings on four restored Python corpora. | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. The Tastemaker image replays captured calls through the executor's own driver, not the SDK, and the executor goes
   away. **Replay each capture as SDK `lint` calls, keeping the `--tm-batch` flags and output; before the executor is
   deleted, run both paths on build 139 and require byte-equal receipts, any difference shown to you.**
   The replay receipts hash the executor's answer format, which the new tree does not have. **Rebuild that byte form
   from the SDK's findings; if it cannot match, re-take the receipts once, as one recorded change.**
   Accepted 29 Nov (owner: accept all picks for now): the Tastemaker image replays each capture as SDK `lint` calls, keeping the `--tm-batch` flags and output; both paths run on build 139 first with byte-equal receipts; the byte form is rebuilt from the SDK's findings, else the receipts are re-taken once as one recorded change.
2. Where the three lint images go once their crate is deleted. **`crates/ryo/benchmarks/lint_images`, its own
   workspace, beside `retention`**, with the build script reading the path from one place.
   Accepted 29 Nov (owner: accept all picks for now): the three lint images go to `crates/ryo/benchmarks/lint_images`, its own workspace beside `retention`.
3. The harness reads three strings from `values`, two naming events nothing sends. **The harness holds the three
   strings itself**, as it already holds its own ten.
   Accepted 29 Nov (owner: accept all picks for now): the harness holds the three strings itself.
4. The harness's two profiling contracts (`ProfileUseCase`, `ProfileToolsPort`) were removed on the perf branch.
   **Restore both**, with `profile_tools` as the one Linux adapter.
   [changed: REVIEW 29 Nov: I1: for your audit] As built: main's port and its own Linux adapter come back as they were (jemalloc heap dumps and perf), used by the three linters' profile step as on main; `profile_tools` (heaptrack, perf, Callgrind) stays the collector's `profile` command's library. It cannot be the port's adapter without changing what the port measures (sheet 10.4). **Recommend: keep this reading.** The other way is a new port over `profile_tools`, which is a redesign.
   Accepted 29 Nov (owner: accept all picks for now): `ProfileUseCase` and `ProfileToolsPort` are restored, `profile_tools` the one Linux adapter.
   Accepted 29 Nov (owner: "sure whatever those look fine"; PENDING.md pick 12): as main had it: main's `ProfileToolsPort`, its `ProfileUseCase` and its own `linux` adapter (jeprof, perf) come back as they were, called by the three linters' `composition/profile.rs`; `profile_tools` stays the collector's `profile` library (tools/profile_tools, crate `crate-profile-tools`) and implements no port.
5. Repair the gate before the build, as one batch (review B9): **a precondition, not a pick**: retire G1 and G3, fix the rest with one planted failure each, copy the build-139 images, re-take build 139's cells.
6. Three tests fail at build 139 (the harness's `measure_corpus`, the Ruff bench's two `succeeds`). **Fix all three
   before the build; if one's behaviour is gone on purpose, you rule on it by name and the test changes, never
   skipped.**
   Accepted 29 Nov (owner: accept all picks for now): the three failing tests are fixed before the build; one whose behaviour is gone on purpose is ruled on by name and the test changes, never skipped.
7. The harness's `EnginePort` (its one door to the SDK). **Carried unchanged** in `tools/benchmark`.
   Accepted 29 Nov (owner: accept all picks for now): `EnginePort` is carried unchanged in `tools/benchmark`.
8. The seven phase clocks of `CHECK_SESSION live` that the gate scripts read. **Keep the seven names, each mapped to the new phases**, so the per-phase comparison with build 139 survives.
   Accepted 29 Nov (owner: accept all picks for now): the seven phase-clock names are kept, each mapped to the new phases.

Not a pick: the gate is repaired before the build starts (a landing script that always exits 0, a check by row count
instead of by findings, a pre-switch image found by name, no build-139 comparison in the window script); no crate is
judged against the gate until that lands.

9. Fourteen costs can only be measured on the built crates. **Measure them at each crate's landing gate**, not with spikes.
   Accepted 29 Nov (owner: sure.): at the landing gate.

**Full detail for a builder:** `sheet.md` (656 lines) and `review.md`; there is no `api.txt`. You don't need them to decide. [changed: REVIEW 29 Nov: J3: line count; decision 9 sat after this line]
