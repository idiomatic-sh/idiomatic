# Build benchmarks

BEAD: ryo-fmx3.1.13.23.5.25            WORKTREE: /workspaces/ryo-build/benchmarks
BRANCH: claude/ryo-tree-benchmarks            PR BASE: claude/ryo-tree-cli
CRATE: tools/benchmark (package idiomatic-sh-benchmark, library benchmark, binary benchmark-collector);
   tools/benchmark_contracts (idiomatic-sh-benchmark-contracts); tools/profile_tools
   (idiomatic-sh-profile-tools): the members of one new workspace, tools/Cargo.toml (tools/lints excluded, it keeps its
   own); crates/ryo/benchmarks/lint_images (package ryo-lint-images, its own workspace); the linter benches under
   crates/ryo/crates/languages/idiomatic-sh-ryo-{python,rust,typescript}/benchmarks/ (members of crates/ryo's workspace,
   as at the tip); the replay image crates/tastemaker/benchmarks/project/live (its own workspace)

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.25 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.27 | the spec this build follows (spec.md section 0) | open |
| ryo-fmx3.1.13.23.5.26 | the integration that runs the INTEGRATOR half of section 5 | open |
| ryo-fmx3.1.13.23.5.27 | the gate window that judges every bar cell | open |
| none yet | any follow-up found while building (one per item in build-notes.md) | none |

## 1. Inputs

The benchmarks measure Ryo: rule-by-rule parity with Ruff, Oxlint and Clippy, and every cell of the bar table (CPU,
peak, ten workers, start-up, warm, one edit, store size). They are not a Ryo crate and own no product concept. They move
to `tools/` (the harness, its contracts, the profile tools), to `crates/ryo/benchmarks/lint_images` (the `vec`,
`vec_ts`, `vec_rust` images and their `*_metered` twins) and under each language's folder (the three linter benches),
and they call Ryo only through the front door: the SDK and each language’s registration, never an engine crate. The
Tastemaker image becomes the replay image: Tastemaker's captured calls replayed as SDK `Linter::lint` calls, with no
Tastemaker product code. Every image and the harness build through `Linter::instrumented` with the SDK's
`InstrumentsOff` and a report adapter (owner D6); the `*_metered` images pass
`ryo_profile::outbound::instruments::factory::on(TraceFile(..))` instead and never stand for a bar cell. This work order
carries the whole gate's bar table.

Paths used below: C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts; $EVIDENCE =
/workspaces/ryo-poc-evidence/next (`$E` in the tables); $REFERENCE_IMAGES = /workspaces/ryo-reference-images/2a207464c
(from build/ports/gate-paths.conf); "$REV" the revision under test, "$IMAGES" its images (build/ports/images.sh), "$TREE"
its checkout. `C/checks/profiling.py` is
/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py. nf139 is the noise-floor window:
build 139's images measured against a second copy of themselves, which sets each cell's noise floor NF.

| File | What it gives you |
|---|---|
| spec.md | what the work is: the contract, the requirements, the behaviour, the decisions |
| sheet.md | the evidence: sections 5 (what a benchmark may name, (a)-(e)), 5t (Files), 7 (perf: the tool that holds each live row), 8 (the inventory of every benchmark), 10 (decisions), Reconcile and Profiling |
| moves.tsv | every file or range to move, from where, and how it changes (1,248 rows) |
| tests.tsv | every test that must pass (428 rows) |
| gate-outcome.md, gate-nocopy.md | the bar table, its floors, and the G1-G6 gate lines |
| ../BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |
| ../upgrades.md | The speed upgrades this crate carries are in `upgrades.md` section 7; they are part of this build, not later. |

PRECONDITION (decision 5; not a DONE WHEN line): the gate repair batch has landed (build/ports/stage2/gate-repair.md:
sheet defect rows G1 to G7, G12, G13 and G16, each with its planted failure under build/ports/gate-plants/; build 139
re-measured against itself, nf139). Before bead .26 builds its first image, the script changes of decision 5 land with
their plants (the identity steps through `--tm-batch` and `--mixed`; gate-window.py's `replay` part for `check`;
`root` as the replay over the ryo manifest; landing-pairs.sh on `--tm-batch`; pack paths and the replay package's lock
by revision, with a two-layout window plant). G10 (this work order's asymptote.toml row) and G11 (the languages work
order's `fillers` lock) run at bead .26, not before the build. The three failing benchmark tests (`measure_corpus`,
the Ruff bench's two `succeeds`) are fixed before the build (bead .2, decision 6), and
build/ports/landing/known-test-failures.txt is then emptied.

Your Ryo dependency is the SDK's generated stub (BUILD.md section 3 step 3):

Generate the locked workspace and register the consumer there from the contracts root.

```bash
set -eu
export C=/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts
scratch=$(mktemp -d /workspaces/idiomatic-check-target/benchmark-build.XXXXXXXX)
out="$scratch/out"
git -C /workspaces/idiomatic-public-benchmark show "2a207464c:crates/ryo/Cargo.lock" > "$scratch/Cargo.lock"
STUB_LOCK="$scratch/Cargo.lock" python3 "$C/checks/stub-workspace.py" "$C" "$out"
python3 "$C/benchmarks/probe-workspace.py" "$out"
(cd "$out" && RUSTFLAGS='-D warnings' cargo check -p benchmark-consumer --all-targets --all-features --offline \
  --target-dir /workspaces/idiomatic-check-target/benchmark-build-target)
```

Expect exit zero and zero warnings. Run the two downstream visibility checks in the same generated workspace.

```bash
(cd "$out" && RUSTFLAGS='-D warnings' cargo test --doc --offline -p benchmark-consumer --all-features \
  --target-dir /workspaces/idiomatic-check-target/benchmark-build-target)
```

Expect two compile-fail doctests to pass. WorkerCommand storage and the retired summarize entry stay inaccessible.
Use only target-local setup and direct tests of the target’s behavior.

| Dependency kind | Crates |
|---|---|
| Ryo crates a benchmark may import | `idiomatic-sh-ryo-sdk`; the languages (`python`, `typescript`, `rust` for the images and benches; all nine for the replay image); `idiomatic-sh-ryo-measure` (the `Instruments` bound of the lint images' shared `run`); `idiomatic-sh-ryo-profile` (the `*_metered` images' real adapters). Never an engine crate; the kit every other caller passes is the SDK's `InstrumentsOff` re-export |
| Outside crates | build 139's, unchanged (build 139's lock), plus divan for the harness bench |

Decisions in force (spec.md section 10; DECISIONS.md 23.1 to 23.9):

| # | Decision |
|---|---|
| 1 | the replay image replays a manifest as build 139's `batch_mode_with_workers` does, through the SDK: one slot per distinct key for a registration refusal or SDK result, one batch over valid requests, one receipt line per manifest line (`exact`/`different`, the digest, the unknowns' JSON; or `refused`), `REFUSAL` lines on stdout; flags and output kept; byte-equal probe on build 139 first; preserve both receipts on mismatch and refer the difference to the owner |
| 2 | the lint images at `crates/ryo/benchmarks/lint_images`, own workspace beside retention; the build script reads the path from one place |
| 3 | the harness holds the three values strings; execution and resource-route targets are inactive compatibility names |
| 4 | `ProfileUseCase` and `ProfileToolsPort` restored as main had them (main's `linux` adapter, jeprof and perf, called by the three linters' `composition/profile.rs`); `profile_tools` stays the collector's `profile` library and implements no port |
| 5 | the gate repair is a precondition: what gate-repair.md landed, plus this build's script changes (replay in place of `tm check`, pack paths and lock by revision) before bead .26's first image; G10 and G11 run at bead .26 |
| 6 | all four failures (three benchmark cases plus a_fresh_language_compiles_and_lacks_no_part) are fixed before the build; one whose behaviour is gone on purpose is ruled on by name, never skipped |
| 7 | `EnginePort` carried unchanged |
| 8 | the nine clocks keys (the first seven used for comparison) keep build 139's keys and meaning: `0` in every image's `CHECK_SESSION live` line, readings in the `*_metered` images' `CHECK_SESSION clocks` line (`RunClocksPort::clocks`) |
| 9 | the fourteen costs measurable only on built crates are measured at each crate's landing gate |
| 10 | Owner D4: construct retained with cache::at_with(path, kit.clone()), reusable with cache::memory_with(kit.clone()) and one-call with cache::off(). |
| 11 | every image and the harness build through `Linter::instrumented` with a report adapter (owner D6): `report::check_session_line()` in the images, `report::node_counters_event()` in the harness |
| 12 | the profile runs use the tools' profiler package `tools/profiler` (owner D5), a member of `tools/Cargo.toml` |
| 14 | I001 is rewritten over general relations in this build (owner D7, upgrades.md section 7). |
| 13 | the harness's pool is `WorkerPool::try_default(kit.clone())?`, build 139's default pool size |

## 2. Success criteria

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | Compiles clean | exit 0, 0 warnings (the tools' SDK dependency is the SDK's stub) | `cargo check --manifest-path tools/Cargo.toml -p idiomatic-sh-benchmark -p idiomatic-sh-benchmark-contracts -p idiomatic-sh-profile-tools --all-targets --all-features` with `-Dwarnings` | Builder (stubs), Integrator (bead .25; bead .26) |
| S2 | Public interface | 0 internal Ryo names reached (build 139: 8); the front-door greps of section 5 print nothing | Compare each built package to its section in api.txt and its carried exports in moves.tsv; zero missing or extra items | Builder (bead .25) |
| S3 | Every tests.tsv test passes | all tools/ rows by name, all lint-image and language-bench rows, 0 ignored (428 rows in all, item 5) | the tools' workspace, the lint images, the linter benches | Builder (stub-free), Integrator (bead .25; bead .26) |
| S4 | Checklist A-N | every line PASS or `n/a` with its reason | section 4 | Builder and Integrator (bead .25; bead .26) |
| S5 | Findings identical to build 139 | every workload equal to its reference | 12 workloads (`short-check.sh`, `landing-gate.sh` step 1, both through `--tm-batch` and `--mixed` on the new tree, decision 5); identity receipts byte-equal through the SDK replay (decision 1, probed on build 139 first) | Integrator (bead .26, .27) |
| S6 | Parity scores | prints `SCORES ruff 12770 of 13167 \| oxlint 2644 of 2687 \| clippy 1015 of 1015` | `three-scores.py "gate${REV}"` | Integrator (bead .26) |
| S7 | Linter bench summaries | the same PASS, FAIL and DEFERRED counts in its summary.json as build 139's run | `benchmark-collector bench` per linter | Integrator (bead .26) |
| S8 | G1 instructions per crate and total | no crate of at least 1% of build 139's total, and no total, more than +0.2% (gate-nocopy.md:13; measured spread 0.036-0.140%, gate-outcome.md:61) | `price-line-run.py` then `PRICE_BY_CRATE=1 price-root-split.py` on fastapi, dagster, hono, ripgrep, root | Integrator (bead .26, .27) |
| S9 | G2 peak memory | no workload worse than build 139 beyond its NF (gate-nocopy.md:14) | the heap observer's high water, `heap1`, `heap10` (bar cells below) | Integrator (gate .27) (bead .27) |
| S10 | G3 allocator calls | no workload more than build 139 +0.5% (gate-nocopy.md:15; spread ±0.0036%) | `price-malloc-calls.py "$tag" "$p"` | Integrator (bead .26, .27) |
| S11 | G4 test-only code | 0 `Crossings`, `CountingStore`, `dhat` (gate-nocopy.md G4) | `nm --defined-only` over tm, vec, vec_ts, vec_rust | Integrator (bead .26) |
| S12 | G5 real tools | 0 `ryo_profile`, `idiomatic_sh_ryo_profile`, `profile_tools`, `InstrumentsRunCountersAdapter`, `RecordingInstruments` (gate-nocopy.md:17); `vec_metered` more than 0 (the planted case) | `nm` over tm, vec, vec_ts, vec_rust and the release `ryo` | Integrator (bead .26) |
| S13 | G6 the `ryo` binary | links no ryo_profile code (gate-nocopy.md:18) | `nm` over target/release/ryo | Integrator (edges/cli's line) (bead .26) |
| S14 | Every bar-table cell | median(new) <= median(b139) x (1 + NF) per cell (store: + NF bytes), build 139 re-measured in the same window, three passes each in the order A B, B A, A B; the full table below | the gate window (`gate-window.py`, `gate-compare.py`), one worker on CPU 4, ten on CPUs 0-9 | Integrator (gate .27) (bead .27) |
| S15 | Replay-image (Tastemaker) cells | held to build 139's replay image by the same rule; their floors are measured first (build 139's replay image against itself, two copies, three passes each) and added to gate-outcome.md; a cell without its floor gives no verdict (gate-outcome.md section 8.3) | `tm --tm-batch` over the check's captured manifests, gate-window.py's replay part (decision 5): CPU and wall at one worker, ten-worker wall, heap at one and ten workers, empty-manifest start-up | Integrator (gate .27) (bead .27) |
| S16 | Row 57, ending through `exit_process` | build 139 or better beyond NF (perf-gains row 57: -141.4 M instructions, -0.74%) | the Callgrind cell: fastapi one core instructions | Integrator (bead .26) |
| S17 | Per-step seams | n/a | none (no per-step point) | n/a |
| S18 | Ruff I001 | Fastapi I001 minus F631, 1,354 M to 413 M Ir; 587 byte-equal findings; one worker 0.455 s to 0.22 s. Fastapi and dagster CPU1 improve beyond matched NF. Price the remainder under upgrades §7.6 and retain G1 and the median/NF gates. | upgrades.md §7.4 | Gate .27 |

The bar table: every cell of nf139 (gate-outcome.md:418-560, `gate-compare.py floors nf139`), build 139's median (the
b139 copy), its noise floor NF (the gap of the medians, raised on a timing cell to the narrower copy's pass spread), the
pass rule, and the plan's expectation. "info" cells are printed and never fail. The 15 `check/*` rows are the Tastemaker
product's own `tm check` (pinned to build 139's Ryo): kept as the record, not cells of this gate
(gate-outcome.md section 8.3). A window whose build-139 pass spread on a cell is more than twice its nf139 pass spread gives
no verdict for that cell and is re-run (`gate-compare.py` exit 2).

| cell | judged | build 139 median | NF | pass | expected with the plan | gate-outcome.md |
|---|---|---|---|---|---|---|
| django/cpu1 | yes | 8.201 s | 1.30% | <= b139 x (1 + NF) | b139 (held) | :418 |
| django/heap1 | yes | 386.06 MiB | 0.00% | <= b139 x (1 + NF) | b139 (held) | :419 |
| django/cpu10 | yes | 12.626 s | 1.91% | <= b139 x (1 + NF) | b139 (held) | :420 |
| django/wall10 | yes | 1,893.0 ms | 1.90% | <= b139 x (1 + NF) | b139 (held; row 13 is a later iteration) | :421 |
| django/heap10 | yes | 1,426.53 MiB | 1.18% | <= b139 x (1 + NF) | b139 (held) | :422 |
| django/startup_wall | yes | 300.0 ms | 2.69% | <= b139 x (1 + NF) | b139 (held) | :423 |
| django/startup_cpu | yes | 298.3 ms | 2.71% | <= b139 x (1 + NF) | b139 (held) | :424 |
| django/warm_cpu | yes | 86.0 ms | 7.20% | <= b139 x (1 + NF) | 87 ms (K), inside NF: held | :425 |
| django/warm_wall | yes | 86.3 ms | 6.67% | <= b139 x (1 + NF) | 87 ms (K), inside NF: held | :426 |
| django/edit_cpu | yes | 2,283.8 ms | 5.01% | <= b139 x (1 + NF) | 475 ms (K): outcome | :427 |
| django/edit_wall | yes | 2,317.8 ms | 6.05% | <= b139 x (1 + NF) | 475 ms (K): outcome | :428 |
| django/store | yes | 304,268,459 B | 21,172 B | <= b139 + NF bytes | 2.6 MB (K): outcome | :429 |
| django/wall1 | info | 8,206.5 ms | 1.37% | info, never fails | - | :430 |
| django/rss1 | info | 432.9 MiB | 0.07% | info, never fails | - | :431 |
| django/rss10 | info | 1,525.0 MiB | 0.46% | info, never fails | - | :432 |
| django/startup_rss | info | 179.8 MiB | 0.00% | info, never fails | - | :433 |
| pandas/cpu1 | yes | 10.321 s | 1.85% | <= b139 x (1 + NF) | b139 (held) | :434 |
| pandas/heap1 | yes | 361.28 MiB | 0.00% | <= b139 x (1 + NF) | b139 (held) | :435 |
| pandas/cpu10 | yes | 15.112 s | 1.52% | <= b139 x (1 + NF) | b139 (held) | :436 |
| pandas/wall10 | yes | 2,122.6 ms | 2.58% | <= b139 x (1 + NF) | b139 (held; row 13 is a later iteration) | :437 |
| pandas/heap10 | yes | 1,337.10 MiB | 0.07% | <= b139 x (1 + NF) | b139 (held) | :438 |
| pandas/startup_wall | yes | 303.1 ms | 3.07% | <= b139 x (1 + NF) | b139 (held) | :439 |
| pandas/startup_cpu | yes | 301.3 ms | 2.90% | <= b139 x (1 + NF) | b139 (held) | :440 |
| pandas/warm_cpu | yes | 77.8 ms | 28.32% | <= b139 x (1 + NF) | 51 ms (K): outcome | :441 |
| pandas/warm_wall | yes | 78.0 ms | 28.35% | <= b139 x (1 + NF) | 51 ms (K): outcome | :442 |
| pandas/edit_cpu | yes | 2,486.4 ms | 4.35% | <= b139 x (1 + NF) | 389 ms (K): outcome | :443 |
| pandas/edit_wall | yes | 2,521.5 ms | 9.25% | <= b139 x (1 + NF) | 389 ms (K): outcome | :444 |
| pandas/store | yes | 389,562,729 B | 257 B | <= b139 + NF bytes | 2.7 MB (K): outcome | :445 |
| pandas/wall1 | info | 10.374 s | 2.32% | info, never fails | - | :446 |
| pandas/rss1 | info | 398.3 MiB | 0.41% | info, never fails | - | :447 |
| pandas/rss10 | info | 1,484.8 MiB | 0.04% | info, never fails | - | :448 |
| pandas/startup_rss | info | 179.8 MiB | 0.00% | info, never fails | - | :449 |
| fastapi/cpu1 | yes | 1.987 s | 1.67% | <= b139 x (1 + NF) | b139 (held) | :450 |
| fastapi/heap1 | yes | 240.03 MiB | 0.00% | <= b139 x (1 + NF) | b139 (held) | :451 |
| fastapi/cpu10 | yes | 3.996 s | 1.30% | <= b139 x (1 + NF) | b139 (held) | :452 |
| fastapi/wall10 | yes | 798.0 ms | 3.95% | <= b139 x (1 + NF) | b139 (held; row 13 is a later iteration) | :453 |
| fastapi/heap10 | yes | 707.56 MiB | 0.52% | <= b139 x (1 + NF) | b139 (held) | :454 |
| fastapi/startup_wall | yes | 312.4 ms | 6.51% | <= b139 x (1 + NF) | b139 (held) | :455 |
| fastapi/startup_cpu | yes | 312.1 ms | 6.50% | <= b139 x (1 + NF) | b139 (held) | :456 |
| fastapi/warm_cpu | yes | 35.1 ms | 21.34% | <= b139 x (1 + NF) | 23 ms (K): outcome | :457 |
| fastapi/warm_wall | yes | 35.3 ms | 21.43% | <= b139 x (1 + NF) | 23 ms (K: cache, lint): outcome | :458 |
| fastapi/edit_cpu | yes | 801.6 ms | 1.35% | <= b139 x (1 + NF) | 301 ms (K): outcome | :459 |
| fastapi/edit_wall | yes | 832.2 ms | 1.77% | <= b139 x (1 + NF) | 301 ms (K): outcome | :460 |
| fastapi/store | yes | 58,810,627 B | 328 B | <= b139 + NF bytes | 0.84 MB (K): outcome | :461 |
| fastapi/wall1 | info | 1,989.1 ms | 1.82% | info, never fails | - | :462 |
| fastapi/rss1 | info | 266.7 MiB | 0.27% | info, never fails | - | :463 |
| fastapi/rss10 | info | 795.5 MiB | 0.55% | info, never fails | - | :464 |
| fastapi/startup_rss | info | 179.8 MiB | 0.00% | info, never fails | - | :465 |
| dagster/cpu1 | yes | 18.206 s | 0.75% | <= b139 x (1 + NF) | b139 (held) | :466 |
| dagster/heap1 | yes | 419.28 MiB | 0.00% | <= b139 x (1 + NF) | b139 (held) | :467 |
| dagster/cpu10 | yes | 25.586 s | 0.83% | <= b139 x (1 + NF) | b139 (held) | :468 |
| dagster/wall10 | yes | 4,377.1 ms | 1.15% | <= b139 x (1 + NF) | b139 (held; row 13 is a later iteration) | :469 |
| dagster/heap10 | yes | 1,491.11 MiB | 0.19% | <= b139 x (1 + NF) | b139 (held) | :470 |
| dagster/startup_wall | yes | 298.5 ms | 2.21% | <= b139 x (1 + NF) | b139 (held) | :471 |
| dagster/startup_cpu | yes | 298.2 ms | 2.21% | <= b139 x (1 + NF) | b139 (held) | :472 |
| dagster/warm_cpu | yes | 224.1 ms | 8.98% | <= b139 x (1 + NF) | below (K), no figure | :473 |
| dagster/warm_wall | yes | 224.3 ms | 8.98% | <= b139 x (1 + NF) | below (K), no figure | :474 |
| dagster/edit_cpu | yes | 5,386.5 ms | 3.79% | <= b139 x (1 + NF) | about 1,800 ms (K) | :475 |
| dagster/edit_wall | yes | 5,422.7 ms | 5.16% | <= b139 x (1 + NF) | about 1,800 ms (K, by Django's ratio) | :476 |
| dagster/store | yes | 576,128,730 B | 119,097 B | <= b139 + NF bytes | a few MB (K) | :477 |
| dagster/wall1 | info | 18.264 s | 0.81% | info, never fails | - | :478 |
| dagster/rss1 | info | 461.8 MiB | 0.02% | info, never fails | - | :479 |
| dagster/rss10 | info | 1,571.5 MiB | 0.17% | info, never fails | - | :480 |
| dagster/startup_rss | info | 179.8 MiB | 0.00% | info, never fails | - | :481 |
| hono/cpu1 | yes | 0.749 s | 1.55% | <= b139 x (1 + NF) | b139 (held) | :482 |
| hono/heap1 | yes | 94.20 MiB | 0.00% | <= b139 x (1 + NF) | b139 (held) | :483 |
| hono/cpu10 | yes | 1.095 s | 2.29% | <= b139 x (1 + NF) | b139 (held) | :484 |
| hono/wall10 | yes | 189.0 ms | 5.32% | <= b139 x (1 + NF) | b139 (held; row 13 is a later iteration) | :485 |
| hono/heap10 | yes | 302.70 MiB | 1.98% | <= b139 x (1 + NF) | b139 (held) | :486 |
| hono/startup_wall | yes | 27.3 ms | 3.20% | <= b139 x (1 + NF) | b139 (held) | :487 |
| hono/startup_cpu | yes | 27.2 ms | 3.11% | <= b139 x (1 + NF) | b139 (held) | :488 |
| hono/warm_cpu | yes | 6.5 ms | 12.77% | <= b139 x (1 + NF) | b139 (held) | :489 |
| hono/warm_wall | yes | 6.7 ms | 12.61% | <= b139 x (1 + NF) | b139 (held) | :490 |
| hono/edit_cpu | yes | 46.1 ms | 5.35% | <= b139 x (1 + NF) | below (K), not measured | :491 |
| hono/edit_wall | yes | 54.4 ms | 25.57% | <= b139 x (1 + NF) | below (K), not measured | :492 |
| hono/store | yes | 85,407 B | 0 B | <= b139 + NF bytes | b139 (held) | :493 |
| hono/wall1 | info | 750.1 ms | 1.40% | info, never fails | - | :494 |
| hono/rss1 | info | 179.8 MiB | 0.00% | info, never fails | - | :495 |
| hono/rss10 | info | 347.5 MiB | 1.98% | info, never fails | - | :496 |
| hono/startup_rss | info | 179.8 MiB | 0.00% | info, never fails | - | :497 |
| vite/cpu1 | yes | 1.333 s | 0.49% | <= b139 x (1 + NF) | b139 (held) | :498 |
| vite/heap1 | yes | 97.58 MiB | 0.00% | <= b139 x (1 + NF) | b139 (held) | :499 |
| vite/cpu10 | yes | 2.088 s | 9.59% | <= b139 x (1 + NF) | b139 (held) | :500 |
| vite/wall10 | yes | 341.2 ms | 10.55% | <= b139 x (1 + NF) | b139 (held; row 13 is a later iteration) | :501 |
| vite/heap10 | yes | 328.76 MiB | 1.24% | <= b139 x (1 + NF) | b139 (held) | :502 |
| vite/startup_wall | yes | 27.5 ms | 1.43% | <= b139 x (1 + NF) | b139 (held) | :503 |
| vite/startup_cpu | yes | 27.3 ms | 1.40% | <= b139 x (1 + NF) | b139 (held) | :504 |
| vite/warm_cpu | yes | 13.4 ms | 5.62% | <= b139 x (1 + NF) | b139 (held) | :505 |
| vite/warm_wall | yes | 13.6 ms | 5.67% | <= b139 x (1 + NF) | b139 (held) | :506 |
| vite/edit_cpu | yes | 60.9 ms | 1.47% | <= b139 x (1 + NF) | below (K), not measured | :507 |
| vite/edit_wall | yes | 70.9 ms | 8.94% | <= b139 x (1 + NF) | below (K), not measured | :508 |
| vite/store | yes | 298,822 B | 0 B | <= b139 + NF bytes | b139 (held) | :509 |
| vite/wall1 | info | 1,338.1 ms | 0.66% | info, never fails | - | :510 |
| vite/rss1 | info | 179.8 MiB | 0.00% | info, never fails | - | :511 |
| vite/rss10 | info | 399.7 MiB | 0.77% | info, never fails | - | :512 |
| vite/startup_rss | info | 179.8 MiB | 0.00% | info, never fails | - | :513 |
| ripgrep/cpu1 | yes | 0.394 s | 1.64% | <= b139 x (1 + NF) | b139 (held) | :514 |
| ripgrep/heap1 | yes | 95.53 MiB | 0.00% | <= b139 x (1 + NF) | b139 (held) | :515 |
| ripgrep/cpu10 | yes | 0.595 s | 0.72% | <= b139 x (1 + NF) | b139 (held) | :516 |
| ripgrep/wall10 | yes | 117.2 ms | 8.84% | <= b139 x (1 + NF) | b139 (held; row 13 is a later iteration) | :517 |
| ripgrep/heap10 | yes | 288.09 MiB | 1.50% | <= b139 x (1 + NF) | b139 (held) | :518 |
| ripgrep/startup_wall | yes | 21.8 ms | 1.65% | <= b139 x (1 + NF) | b139 (held) | :519 |
| ripgrep/startup_cpu | yes | 21.6 ms | 1.68% | <= b139 x (1 + NF) | b139 (held) | :520 |
| ripgrep/warm_cpu | yes | 4.4 ms | 10.63% | <= b139 x (1 + NF) | b139 (held) | :521 |
| ripgrep/warm_wall | yes | 4.6 ms | 10.20% | <= b139 x (1 + NF) | b139 (held) | :522 |
| ripgrep/edit_cpu | yes | 40.5 ms | 2.77% | <= b139 x (1 + NF) | below (K), not measured | :523 |
| ripgrep/edit_wall | yes | 54.6 ms | 25.49% | <= b139 x (1 + NF) | below (K), not measured | :524 |
| ripgrep/store | yes | 35,989 B | 0 B | <= b139 + NF bytes | b139 (held) | :525 |
| ripgrep/wall1 | info | 394.7 ms | 1.69% | info, never fails | - | :526 |
| ripgrep/rss1 | info | 179.8 MiB | 0.00% | info, never fails | - | :527 |
| ripgrep/rss10 | info | 303.9 MiB | 1.94% | info, never fails | - | :528 |
| ripgrep/startup_rss | info | 179.8 MiB | 0.00% | info, never fails | - | :529 |
| clap/cpu1 | yes | 0.457 s | 2.34% | <= b139 x (1 + NF) | b139 (held) | :530 |
| clap/heap1 | yes | 67.88 MiB | 0.00% | <= b139 x (1 + NF) | b139 (held) | :531 |
| clap/cpu10 | yes | 0.682 s | 2.75% | <= b139 x (1 + NF) | b139 (held) | :532 |
| clap/wall10 | yes | 124.3 ms | 16.36% | <= b139 x (1 + NF) | b139 (held; row 13 is a later iteration) | :533 |
| clap/heap10 | yes | 249.77 MiB | 0.20% | <= b139 x (1 + NF) | b139 (held) | :534 |
| clap/startup_wall | yes | 21.7 ms | 1.26% | <= b139 x (1 + NF) | b139 (held) | :535 |
| clap/startup_cpu | yes | 21.5 ms | 1.11% | <= b139 x (1 + NF) | b139 (held) | :536 |
| clap/warm_cpu | yes | 5.5 ms | 4.18% | <= b139 x (1 + NF) | b139 (held) | :537 |
| clap/warm_wall | yes | 5.6 ms | 4.33% | <= b139 x (1 + NF) | b139 (held) | :538 |
| clap/edit_cpu | yes | 46.4 ms | 2.61% | <= b139 x (1 + NF) | below (K), not measured | :539 |
| clap/edit_wall | yes | 55.4 ms | 13.63% | <= b139 x (1 + NF) | below (K), not measured | :540 |
| clap/store | yes | 50,900 B | 0 B | <= b139 + NF bytes | b139 (held) | :541 |
| clap/wall1 | info | 457.3 ms | 2.36% | info, never fails | - | :542 |
| clap/rss1 | info | 179.8 MiB | 0.00% | info, never fails | - | :543 |
| clap/rss10 | info | 288.9 MiB | 0.44% | info, never fails | - | :544 |
| clap/startup_rss | info | 179.8 MiB | 0.00% | info, never fails | - | :545 |
| check/cpu1 | record | 21.562 s | 1.11% | <= b139 x (1 + NF) | not run in this build (Tastemaker pinned) | :546 |
| check/heap1 | record | 1,053.40 MiB | 0.00% | <= b139 x (1 + NF) | not run in this build (Tastemaker pinned) | :547 |
| check/cpu10 | record | 30.636 s | 0.55% | <= b139 x (1 + NF) | not run in this build (Tastemaker pinned) | :548 |
| check/wall10 | record | 13.547 s | 0.67% | <= b139 x (1 + NF) | not run in this build (Tastemaker pinned) | :549 |
| check/heap10 | record | 1,537.80 MiB | 0.51% | <= b139 x (1 + NF) | not run in this build (Tastemaker pinned) | :550 |
| check/warm_cpu | record | 288.4 ms | 9.40% | <= b139 x (1 + NF) | not run in this build (Tastemaker pinned) | :551 |
| check/warm_wall | record | 288.6 ms | 9.37% | <= b139 x (1 + NF) | not run in this build (Tastemaker pinned) | :552 |
| check/edit_cpu | record | 15.820 s | 0.93% | <= b139 x (1 + NF) | not run in this build (Tastemaker pinned) | :553 |
| check/edit_wall | record | 15.858 s | 1.04% | <= b139 x (1 + NF) | not run in this build (Tastemaker pinned) | :554 |
| check/store | record | 2,482,937 B | 0 B | <= b139 + NF bytes | not run in this build (Tastemaker pinned) | :555 |
| check/wall1 | record | 21.592 s | 1.13% | info, never fails | not run in this build (Tastemaker pinned) | :556 |
| check/rss1 | record | 1,345.5 MiB | 0.22% | info, never fails | not run in this build (Tastemaker pinned) | :557 |
| check/rss10 | record | 1,962.8 MiB | 0.34% | info, never fails | not run in this build (Tastemaker pinned) | :558 |
| check/engine_cpu1 | record | 12.737 s | 0.49% | info, never fails | not run in this build (Tastemaker pinned) | :559 |
| check/engine_cpu10 | record | 18.701 s | 1.69% | info, never fails | not run in this build (Tastemaker pinned) | :560 |
| replay/cpu1 | yes | measured b139 replay | paired replay nf139 | <= b139 x (1 + NF) | CPU, one worker | gate-outcome §8.3 |
| replay/wall1 | yes | measured b139 replay | paired replay nf139 | <= b139 x (1 + NF) | wall, one worker | gate-outcome §8.3 |
| replay/wall10 | yes | measured b139 replay | paired replay nf139 | <= b139 x (1 + NF) | wall, ten workers | gate-outcome §8.3 |
| replay/heap1 | yes | measured b139 replay | paired replay nf139 | <= b139 x (1 + NF) | heap peak, one worker | gate-outcome §8.3 |
| replay/heap10 | yes | measured b139 replay | paired replay nf139 | <= b139 x (1 + NF) | heap peak, ten workers | gate-outcome §8.3 |
| replay/startup_wall | yes | measured b139 replay | paired replay nf139 | <= b139 x (1 + NF) | empty manifest | gate-outcome §8.3 |

## 3. Steps

1. CREATE THE CRATE

   Manifests:
   - Isolated tools workspace members are benchmark, benchmark_contracts and profile_tools. Integration adds profiler
     after both work orders arrive. Inherit the workspace lint, package and dependency keys and resolve the lock offline.
   - `tools/benchmark/Cargo.toml`: package idiomatic-sh-benchmark, binary `benchmark-collector`; depends on
   idiomatic-sh-benchmark-contracts, idiomatic-sh-ryo-sdk, idiomatic-sh-profile-tools (no
     `ryo_values`, decision 3); dev: divan. No package features,
     self dev-dependency or foreign test helpers (F16). `[[bench]] performance`, `harness = false`.
   - `tools/benchmark_contracts/Cargo.toml`: depends on idiomatic-sh-ryo-sdk only. Both packages expose
     production items only.
   - `tools/profile_tools/Cargo.toml`: no Ryo crate (its observers run outside the process); `rustix` (=1.1.5, build
     139's lock, feature `process`) for the `Native` launcher's `waitid`; the library stays free of benchmark types.
   - `crates/ryo/benchmarks/lint_images/Cargo.toml`: package ryo-lint-images, its own workspace, fat LTO;
     `idiomatic-sh-ryo-sdk` with no feature (F1: no `bench-hooks`), python, typescript, rust,
     `idiomatic-sh-ryo-measure` (the `Instruments` bound of the shared `run`), `idiomatic-sh-ryo-profile` (the
     `*_metered` mains); six `[[bin]]`s with no `required-features`: `vec`, `vec_ts`, `vec_rust`, `vec_metered`,
     `vec_ts_metered`, `vec_rust_metered`, each with its own `main`.
   - The three linter benches' Cargo.toml: `ryo_executor` goes (request input decoded with `serde_json`); the SDK,
   benchmark and benchmark_contracts paths re-pointed; each adapter target provides its own test support. All
     manifests declare zero features.
   - `crates/tastemaker/benchmarks/project/live/Cargo.toml`: the replay image's package (own workspace): `ryo_sdk` at
     `../../../../ryo/crates/edges/idiomatic-sh-ryo-sdk` with no feature, the nine languages, `serde`, `serde_json`,
     `sha2`, no Tastemaker product crate;
     its own `Cargo.lock` resolved offline from crates/ryo/Cargo.lock's versions.

   Tree: every path-only file keeps its tip path under its new root (sheet 5t): `crates/ryo/crates/benchmark/` ->
   `tools/benchmark/`, `.../benchmark/profile_tools/` -> `tools/profile_tools/`,
   `crates/ryo/crates/benchmark_contracts/` -> `tools/benchmark_contracts/`,
   `crates/ryo/crates/executor/benches/lint_image/` -> `crates/ryo/benchmarks/lint_images/`,
   `crates/ryo/languages/<lang>/benchmarks/` -> `crates/ryo/crates/languages/idiomatic-sh-ryo-<lang>/benchmarks/`. Files
   whose place changes:

   ```text
   .
   ├── tools/                                          # the measuring tools, outside Ryo's tree
   │   ├── Cargo.toml                                  # new: the tools' workspace (benchmark, contracts, profile tools)
   │   ├── Cargo.lock                                  # new: resolved offline at build 139's versions
   │   ├── profile_tools/src/  # the profile tools' code
   │   │   ├── lib.rs                                  # mod heap; mod report; mod attribute; mod io; the four observers (M3)
   │   │   ├── heap.rs, report.rs, attribute.rs, io.rs  # module files, each holding only its `mod service;`
   │   │   ├── {heap,report,attribute,io}/service.rs   # the code; attribute: price-root-split.py's PRICE_BY_CRATE rule
   │   │   └── io/shim.c                               # the I/O shim (LD_PRELOAD) on price-heap.c's pattern
   │   └── benchmark/  # the harness
   │       ├── src/  # the harness's code
   │       │   ├── application/  # the harness's application services
   │       │   │   ├── {check_profile,corpus_profile,image_profile,profile_evidence,profile_images,profile_workload}.rs  # module files (D2)
   │       │   │   ├── <name>/service.rs               # each concept-named file's code, callers' paths gain `::service`
   │       │   │   ├── measurement/phases.rs           # module file of the phase clocks
   │       │   │   ├── measurement/phases/service.rs   # five process-time samples for four worker intervals
   │       │   ├── {profile_by_crate,build_profile}.rs + <name>/service.rs  # new: `profile --by-crate`, `build-profile`
   │       │   ├── inbound/use_cases/profile.rs + profile/  # main's ProfileUseCase, restored (decision 4): interface, types, constants, service, use_case, tests, fixtures, acceptance
   │       │   ├── outbound/profile_tools.rs + profile_tools/  # main's ProfileToolsPort, restored: interface, types, factory, fixtures, adapters/linux and tests
   │       └── tests/  # the harness's integration tests
   │           └── collector.rs                        # dispatch and output checks
   └── crates/ryo/  # Ryo's product folder: the images and the linter benches
       ├── benchmarks/lint_images/                     # the lint images' own workspace (decision 2)
       │   ├── Cargo.toml                              # six [[bin]]s, no required-features
       │   ├── main.rs, request.rs, allocator.rs       # the shared image code; allocator.rs picks the allocator (row 37)
       │   ├── bin/{vec,vec_ts,vec_rust}.rs            # the plain images: run(.., InstrumentsOff, written_nothing)
       │   ├── bin/{vec,vec_ts,vec_rust}_metered.rs    # the measuring images: their own main, factory::on(TraceFile)
       │   └── tests/{image_sources,process_contract}.rs  # the image process contracts (G2)
       └── crates/languages/idiomatic-sh-ryo-{python,rust,typescript}/benchmarks/linters/{ruff,clippy,oxlint}/  # the three linter benches at their new home
           └── composition/profile.rs                  # main's, restored (decision 4)
   ```

2. MOVE THE CODE (moves.tsv, 1,248 rows)

   Counts by kind: signature 324, path-only 804, new 44, restored-main 33, rewritten 6, left-behind 37 = 1,248.
   The data globs preserve relative paths. The explicit I001 query row owns its evaluation rewrite.

   | Destination | Rows | Kinds | What changes |
   |---|---|---|---|
   | tools/benchmark/src | 867 | signature 243, path-only 584, new 15, restored-main 25 | `crates/ryo/crates/benchmark/**` (2a207464c) -> `tools/benchmark/**`; signature where a file names a renamed SDK type or `ryo_values` (sheet 5e); the nine concept-named files become `<name>/service.rs` beside a module file holding only its `mod service;` (callers' paths gain `::service`); f4ae3bd802 `ProfileUseCase`, `ProfileToolsPort` and the `linux` adapter restored as main had them, with main's `WorkerTracing::Chrome` (command_line/types.rs, worker_command/value.rs) (decision 4); `registration/constants.rs` `REPOSITORY_DEPTH` 7 -> 8 (the deeper bench path); the local engine adapter builds its three linters through `Linter::instrumented(.., ryo_measure::instruments::service::off(), report::node_counters_event())` over `cache::memory_with(kit.clone())`, `cache::off()` or `cache::at_with(path, kit.clone())` and one fallible SDK default pool (decisions 10, 11, 13); new `profile_by_crate`, `build_profile` |
   | tools/benchmark/tests | 60 | signature 1, path-only 59 | Collector and harness integration tests and input files. |
   | tools/benchmark (Cargo.toml, README.md, benches 9, docs 2) | 13 | signature 6, path-only 3, new 4 | manifest of item 1 (tools/install.py:102 re-pointed) |
   | tools/benchmark_contracts | 116 | signature 14, path-only 102 | renames; main's `PROFILE_RYO` back in `requests/constants.rs` (decision 4); manifest depends on the SDK only |
   | tools/profile_tools | 11 | signature 4, new 7 | `heap.rs`, `report.rs` become `<name>/service.rs` with module files; new `attribute.rs` + `attribute/service.rs`; profiling.md M3: `Observer` gains `CacheSim`, `Counters`, `Io`, `OffCpu`, the Native observer samples live worker TIDs and reads child I/O before reap and GNU time gains `%F %R %w %c` (lib.rs); new `io.rs` + `io/service.rs` + `io/shim.c`, the LD_PRELOAD I/O shim on price-heap.c's pattern |
   | tools/Cargo.toml, tools/Cargo.lock | 2 | new | the tools' workspace |
   | crates/ryo/benchmarks/lint_images | 11 | signature 7, path-only 1, new 3 | registers the provider in LanguageRegistrations<K>; renames (`RelativePath` -> `FilePath`, `HostColumn` -> `HostedColumn`, `ObservationProducer` -> `ProducerSelection`, `ObservationKind` -> `CellKind`); process contract unchanged: `vec\|vec_ts\|vec_rust [--retain-findings] PACK REQUEST OUTPUT`, `HARNESS_STARTUP`; `run` takes the kit and a `written` function and builds `Linter::instrumented(languages, pool, store, kit, report)`, the store `cache::at_with(root.join(".ryo_cache"), kit.clone())` for `--retain-findings`, else `cache::off()` (F5, decision 10), and writes the report's lines, then `written`, after worker join (F1); each `bin/<name>.rs` registers its language with `ryo_measure::instruments::service::off()` and maps link and unsupported settings failures into ProviderError; `allocator.rs` path-only (row 37); new `bin/{vec,vec_ts,vec_rust}_metered.rs`, each its own `main` with the same allocator module and `configured_provider`, passing `factory::on(TraceFile(..))` and a `written` that prints the kit's `clocks()` line and `lines()` (ledger L86; never a bar cell); `executor/tests/image_sources.rs` -> `tests/image_sources.rs`, its second test restated over the SDK's sources and run |
   | crates/ryo/benchmarks/retention | 1 | signature | `edit_matrix.py` reads `findings.bin` |
   | languages/python/benchmarks | 55 | signature 26, path-only 20, new 2, restored-main 6, rewritten 1 | Ruff bench at its new home; manifests and code with `ryo_executor`, renames or a `linked_with_settings` call (the kit, the `Result`): signature; the manifest's SDK line drops `features = ["fixtures"]`; f4ae3bd802 `composition/profile.rs` restored and wired (`pub(crate) mod profile;`, `composition::profile::command()` in bench.rs, the `Chrome` arm in commands.rs; decision 4) |
   | languages/rust/benchmarks | 26 | signature 10, path-only 13, new 2, restored-main 1 | Clippy bench, as Ruff |
   | languages/typescript/benchmarks | 26 | signature 9, path-only 14, new 2, restored-main 1 | Oxlint bench, as Ruff |
   | crates/tastemaker/benchmarks/project/live | 8 | signature 2, rewritten 4, path-only 2 | the replay image (decision 1): `capture.rs` replays a manifest as build 139's `batch_mode_with_workers`: one slot per distinct key for a registration refusal or SDK result, one batch over valid requests on `Linter::instrumented(languages, WorkerPool::current_thread(kit.clone()) at one worker or from(Workers(nonzero)), store, ryo_measure::instruments::service::off(), report)`, the store `cache::memory_with(kit.clone())` (`--tm-batch`), `cache::at_with(namespace, kit.clone())` (`--tm-batch-retained`) or `cache::off()` (`--mixed`); receipt lines, unknowns' JSON, `refused` lines and `REFUSAL` lines as replay.rs:132-140, :250-277; the digest over `write_finding`'s byte form rebuilt from `ryo::linter::Finding`; `tm_main.rs` keeps `--mixed`, `--tm-batch [--workers N]`, `--tm-batch-retained` with flags and outputs unchanged and the `exit(0)` in the completion callback, no fall-through to the product; `Cargo.toml`, `Cargo.lock` as item 1; `lib.rs` links each language with `ryo_measure::instruments::service::off()` and answers `Result<LanguageRegistrations, FixedNamesError>`; `images.sh` lines 25 (`vec=$src/crates/ryo/benchmarks/lint_images`, decision 2: the one variable) and 16-17 (the program list admits the three metered images); `tm.rs`, `allocator.rs` path-only |
   | crates/ryo/asymptote.toml, .asymptote/operations | 2 | rewritten 1, signature 1 | run templates re-pointed to `crates/languages/idiomatic-sh-ryo-{lang}/benchmarks`, so `{lang}` still captures the language and the lock keys survive; three operations pointing at deleted tests re-pointed, never deleted (G10); the six path-keyed suppression entries removed, never re-keyed |
   | crates/ryo/tastemaker/{rules 2, specs 4} | 6 | path-only | none |

   LEFT BEHIND (37 rows):

   | Source | Why |
   |---|---|
   | SDK validator tests and CLI rule scenarios with their setup | Those cases exercise validator, lint and rule semantics. |
   | The 17 benchmark port fixture contracts | D8 places the applicable assertions in direct tests of each local implementation. |
   | crates/ryo/crates/engine/benches/lint_image/Cargo.lock | a stray lock; the lint images keep their own |
   | crates/ryo/crates/executor/src/finish/json_input.rs, request_input.rs | decoded with serde in the linter benches, as on main; the replay image owns serde structs of the capture format |
   | crates/ryo/crates/executor/src/finish/json_output.rs | `write_finding`'s byte form is rebuilt by the replay image from `ryo::linter::Finding` |
   | crates/ryo/crates/values/src/domain/table_words{.rs,/constants,/errors,/service,/types}.rs | read only by the harness's local engine writer, which drops values (decision 3) |
   | crates/ryo/distribution/benches/{bench,instrument,measure,resources}.rs | the owner removed the distribution bench on main (cli spec 0.13.0) |

   Also not this work order's: the python and go provider benches (languages work order); core/benches corpus and
   scheduler (their crates). Nothing of the replay image is left behind: the Tastemaker product itself stays on build
   139's Ryo, pinned by bead .1.

3. MATCH THE INTERFACE (api.txt and sheet 5e)

   What a benchmark may name in Ryo (sheet 5 (a)-(c)); internal Ryo names reached: build 139 8, draft 0:

   | Group | What |
   |---|---|
   | the SDK | `Linter::instrumented(languages, pool, store, kit, report)` (every image and the harness; owner D6), `Linter::lint`, the request and report types, `LanguageRegistrations`, `WorkerPool` with `From<Workers>`, `Workers`, `InstrumentsOff`, `FixedNamesError`, `cache::{off, memory, at}` (owner D4; let store = ryo::linter::cache::at(path); identity/open errors reach runnable requests), `report::{check_session_line, node_counters_event}`, `query::validate`, `RyoQlQuery`, the catalog types, `ryo::linter::{LanguageConnection, SourcePath, PrimaryFileRole}` (pick 10) |
   | each language | Image callbacks call register(kit, registrations) or register_with_settings(settings, kit, registrations). Metadata readers call `linked(kit)` / `linked_with_settings(settings, kit)`, answering `Result<LanguageConnection, FixedNamesError>` (languages/api.txt:41-67; ledger L53) |
   | process contracts, image and replay commands | `vec\|vec_ts\|vec_rust [--retain-findings] PACK REQUEST OUTPUT` (findings JSONL; price.py, quiet-nine.py, window-warm.py); `tm --tm-batch MANIFEST OUT [--workers N]`, `--mixed PACK REQUEST OUT` (full.py, switch-reference.py, startup-nine.py, check_scope.py, landing-pairs.sh, gate-window.py's replay part); `tm --tm-batch-retained ROOT MANIFEST OUT` (store_matrix.py only); `CHECK_SESSION live` with build 139's 27 keys in order, the clock keys `0`, and, in a measuring image, the `CHECK_SESSION clocks` line with nine keys (compare the seven phase clocks `prep read_parse first second project assembly admission`; also require bound_proofs and worker_cpu) under build 139's names and their readings (full.py:48-50, profile_evidence.rs, measure.py; decision 8); `HARNESS_STARTUP`, `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS`; tracing target `ryo::node_counters`, event `run`, fields `runs`, `nodes`, in the harness's process (profile_evidence.rs, writer.rs) |
   | no longer named | `ryo_executor::request_input` (-> `serde_json::from_slice`), `ryo_executor::check_session::{replay, linked::Linked}` (-> decision 1), `ryo_values` constants (-> the harness's own literals, decision 3) |

   The harness keeps its own surface (37 public traits at the tip, 39 with `ProfileUseCase` and `ProfileToolsPort`
   restored); `EnginePort` is carried unchanged with its implementors (decision 7).

4. WIRE ITS DEPENDENCIES

   a) What the benchmarks compose

   | Entry | What it is handed | Who calls it |
   |---|---|---|
   | each plain image's `main` (`vec`, `vec_ts`, `vec_rust`) | `run(configured_provider, finalize_findings, ryo_measure::instruments::service::off(), written_nothing)`: `Linter::instrumented(languages, WorkerPool::from(Workers(n)), the concrete cache::off() or cache::at_with(path, kit.clone()) in separate constructor arms, kit, report::check_session_line())`, the report written to stderr after `lint`; build 139's `Jemalloc` global allocator | the gate scripts (quiet-nine, startup-nine, window-warm, gate-window, price.py) |
   | each `*_metered` image's `main` | its own `main`: `run(configured_provider, finalize_findings, ryo_profile::outbound::instruments::factory::on(TraceFile(..)), written)`, `written` printing the kit's `RunClocksPort::clocks()` line and its `lines()` after the report; call kit.finish() after all workers join and records flush; the same platform allocator module | `benchmark-collector profile image:<name>` |
   | the replay image (`tm`) | `Linter::instrumented(languages, WorkerPool::current_thread(kit.clone()) at one worker or from(Workers(nonzero)), store, ryo_measure::instruments::service::off(), report::check_session_line())`, once per process; `store` = `cache::memory_with(kit.clone())` (`--tm-batch`), `cache::at_with(namespace, kit.clone())` (`--tm-batch-retained`), `cache::off()` (`--mixed`) | the gate's Tastemaker cells, full.py |
   | the harness's local engine adapter | `Linter::instrumented(languages, WorkerPool::try_default(kit.clone())?, store, ryo_measure::instruments::service::off(), report::node_counters_event())`; `store` = `cache::memory_with(kit.clone())` (the per-verification linter), `cache::off()` (a fresh run) or `cache::at_with(path, kit.clone())` (a retained run, open failures returned per request) | the linter benches |
   | the harness's `SchedulerPort` (a thread per task) | its own, unchanged | the linter benches' composition |

   b) What a benchmark must never name or build: an engine crate (no manifest lists one), a cargo feature that selects a
   tool, a real tool in a plain image's `main` or in the `ryo` binary, a non-Off adapter in a gate image.

   c) No config flags. Build 139's flags here and what replaced them (spec.md section 9):

   | Flag at build 139 | Replaced by |
   |---|---|
   | F1 the lint images' `bench-hooks` feature and `sdk::print_measurement()` | the `report::check_session_line()` adapter; its `write(&mut stderr)` after worker join |
   | F5 kept-run storage | Each composition arm returns a Linter. Retained uses at_with, reusable uses memory_with and one-call uses off. |
   | F13 the collector's `heap-profile` cargo feature (lib.rs:11, :17; `--features benchmark/heap-profile`) | separate system-allocator ruff-heap, oxlint-heap and clippy-heap workers; seal by exact bench target |
   | F16 the harness's `fixtures = ["ryo/fixtures"]` and the SDK dev-dependency's `fixtures` | the harness declares no features and has no self dev-dependency |
   | the lint images' `metered` feature (`required-features`) | the `*_metered` images are their own `[[bin]]`s, no feature |
   | `RYO_INSTRUMENTS` | gone: each `*_metered` main passes `factory::on(TraceFile(..))` |

   Use the replay wrapper below. Omitted and supplied-empty indices have distinct identities.
   Request repository overrides root-specific then default authority; Given and Disk(path) map directly, Scoped
   maps disk or Given plus Declared roots. Explicit closed list (including empty) overrides the root index. Intern
   canonical ordered paths by content in Arc<[FilePath]> across distinct keys, cache index reads by path. Put
   selected corpus and independent ProjectAuthorityInputs { repository, inventory } on every request; given entry
   observations are distinct evidence. Retained identity includes both indices and inherited inventory content.
   Reserve slots by first (pack,request,explicit closed path); register read/decode/registration failures there
   and batch only valid requests once. Digest each distinct answer inside the measured process before fan-out. In
   manifest order including repeated ids write {id}\texact|different\t{digest} plus any unknown pairs, or
   {id}\trefused\t\n. Count reasons per invocation, print REFUSAL\t{n}\t{reason} sorted by reason. --mixed refuses
   a partial with "partial answer requires typed unknown output" before writing output. One worker enters
   WorkerPool::current_thread(kit.clone()) on main; multiple workers use Workers(nonzero).

5. WRITE THE TESTS (tests.tsv, 428 rows)

   All 428 rows: carried 285, restated 125, new 18.

   | What it proves | Where | Tests |
   |---|---|---|
   | the harness (291 tests and 48 scenario outlines, carried; restated where a rename touches them; measure_corpus included) | tools/benchmark/src (354: carried 255, restated 96, new 3) | tests.tsv rows; new: local_adapter_emits_node_counters (the `ryo::node_counters` event, in process) |
   | the harness contracts | tools/benchmark_contracts/src (32: carried 27, restated 5) | tests.tsv rows |
   | collector integration | tools/benchmark/tests | Dispatch, sealed workers and output reporting. |
   | the profile tools | tools/profile_tools (5) | instruction_totals_keep_the_completed_build (carried), by_crate_lists_every_crate, metered_images_build_and_print_meter_rows, cachesim_counters_io_and_offcpu_observe_a_command, native_reads_proc_at_exit (new) |
   | the image process contracts (G2) | crates/ryo/benchmarks/lint_images (4: restated 2, new 2) | image_sources and the restated row (no `#[ignore]`); new: vec_prints_every_check_session_key, vec_exits_through_exit_process_with_its_outputs_complete (row 57) |
   | the linter benches | Ruff, Clippy and Oxlint | tests.tsv lists each restored main case, fixture and acceptance assertion separately |
   | the replay probe (decision 1), this work order's | crates/tastemaker/benchmarks/project/live/tests/replay_probe.rs | tm_batch_replay_is_byte_equal_through_the_sdk (on build 139 first, before the executor is deleted; run by the builder once the replay package builds against build 139's SDK, DONE WHEN B8) |
   | planted gate failures (evidence repository, gate repair) | build/ports/gate-plants: plant-2-full.sh, plant-4-tests.sh, plant-5-short-check.sh, plant-9-gate-compare.sh | gate_G2_planted_failure, gate_G4_planted_failure, gate_G5_planted_failure, gate_G13_planted_failure |
   | the allowlist entries | Tastemaker (pre-commit) | internal-package-allowlist on every benchmark manifest |

6. PROFILE
   MAY IMPORT: idiomatic-sh-ryo-measure (lint_images); idiomatic-sh-ryo-profile (lint_images);
      tools/benchmark: idiomatic-sh-benchmark-contracts, idiomatic-sh-ryo-sdk, idiomatic-sh-profile-tools; dev:
      divan. tools/benchmark_contracts: idiomatic-sh-ryo-sdk. lint_images:
      idiomatic-sh-ryo-sdk, the nine languages, measure and profile. The linter benches: the SDK, their
      language, benchmark and benchmark_contracts. Never ryo_executor or any engine crate
   TAKES INSTRUMENTS: none of its own services (a tool); the plain images, the replay image and the harness pass the
      SDK's `InstrumentsOff` through `Linter::instrumented`; the `*_metered` images pass
      `ryo_profile::outbound::instruments::factory::on(TraceFile(..))` in their `main`
   POINTS: none (no point of its own; see TAKES INSTRUMENTS)
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own);
      measured out of process by crate
      one instruction, sample, heap site or allocator call attributed to a crate: none: per-element
   SWAPPABLE PARTS: which adapter an image passes -> each image is its own `[[bin]]` whose `main` passes it, no feature:
      `vec`, `vec_ts`, `vec_rust` pass `InstrumentsOff`, `*_metered` pass
      `ryo_profile::outbound::instruments::factory::on(TraceFile(..))`, both to the shared `run`; the image's global
      allocator -> `Jemalloc` as at build 139, in every image (allocation counts are `ryo-profile-alloc`'s); the image's
      measurement print -> `report::check_session_line()`'s lines, then in `*_metered` the kit's `clocks()` line and
      its per-tool lines; the observer set -> `Observer` gains `CacheSim`, `Counters`, `Io`, `OffCpu`,
      one observer per run;
      simulated cache and branch misses -> `Observer::CacheSim` (Cachegrind, P15, P16); the collector's image profile ->
      `benchmark-collector profile image:<name> <workload> --by-crate`; the start-up clock the image prints ->
      `HARNESS_STARTUP`
   READERS: full.py, the profile ratchet and the Tastemaker bench read the `CHECK_SESSION live` count keys and, in a
      measuring image, the `CHECK_SESSION clocks` nine clock fields. Compare seven phases and retain bound_proofs and worker_cpu
   OWNS: P1, P2, P4, P5, P13-P31 runners, P38; `--by-crate`, the observers, the `crate:` target, the Asymptote template,
      the metered images
   BENCH: benches/performance.rs (divan, harness = false) through the harness's public use cases and private inputs (a
      tool, so it takes no adapter): `engine`, `evidence`, `execution`, `linter`, `profile`, `use_cases` and
      `services` at N and 4N printing ns-per-element,
      ns-per-element-4n, growth-percent
   LANDING GATE: none (no per-step point)
   DO NOT: name a real tool or a non-Off adapter from any engine crate (only tools/*, crates/ryo/benchmarks/lint_images
      and the edges); pass a `ryo_profile` adapter in a plain image's `main` or in the `ryo` binary, or add a cargo
      feature that selects one; judge a bar cell on a `*_metered` image
   DONE WHEN: B7 I10 I11 I12 I13 I14 I15 I16 I17 I18 I19 I20 I21

7. HOLD THE PERFORMANCE

   | Perf gain it carries (perf row, what it is) | Where it lives in this work order | What it depends on |
   |---|---|---|
   | Ruff I001 | 1,354 M to 413 M finishing Ir, 587 byte-equal fastapi findings and 0.455 s to 0.22 s alone; fastapi/dagster CPU1 beyond NF | paired control I001 minus F631, upgrades §7.4; price any §7.6 remainder |
   | 57, each linter image ends without dropping its session (fastapi one core -141.4 M instructions, -0.74%) | `exit_process` in lint_images/main.rs (main.rs:209 at build 139), moved as is | lint's promise that every kept record is on disk before `lint` returns |
   | 37, the binary picks the allocator | `allocator.rs` in the images and the replay image, path-only | none |
   | every live row's measurement (sheet 7) | quiet-nine.py (Python, TypeScript, Rust and the check: CPU, peak, ten workers: rows 3, 5-7, 11, 24, 28, 29, 31-33, 35-39, 41-45, 54, 56; parked 13), startup-nine.py (rows 1, 6, 25, 40), window-warm.py (rows 2, 14, 52; parked 53), the `CHECK_SESSION` counters (rows 11, 12, 19, 20, 22, 49, 50, 55), price-line-run.py Callgrind (rows 8, 10, 30, 57) | the process contracts of item 3, unchanged |

   Judged engine code takes InstrumentsOff. Diagnostic kits record engine points. The replay hashes each distinct
   answer in its own process before receipt fan-out and timed completion.

   How each perf criterion of section 2 is measured:

   | Criterion | Command and workload | Who |
   |---|---|---|
   | Ruff I001 finishing and isolated CPU1 | upgrades.md §7.4, I001 minus F631 413 M Ir; 587 equal findings; 0.22 s; fastapi and dagster CPU1 beyond NF; §7.6 priced remainder | Integrator |
   | nf139 (measured) | `source $E/build/ports/gate-paths.sh; R=$REFERENCE_IMAGES@$REFERENCE_REVISION; W="bash $E/build/ports/wait-timing-window.sh gate && flock /workspaces/.tm-full.lock flock /workspaces/.quiet.lock taskset -c $PRICE_CPUS"; bash -c "$W python3 -IB $E/build/tm-int/scripts/gate-window.py nf139 b139=$R self=$R"` | done, gate-outcome.md:279-423 |
   | replay-image floors (before the gate) | the same `gate-window.py` nf139 form over build 139's replay image against itself | Integrator (gate .27) |
   | every bar cell | I9, builds/27-gate.txt; matched reference self-floor, all six replay cells | Gate .27 |
   | G1, row 57 | `PRICE_COMPARE_TAG="$tag" python3 $S/price-line-run.py "$REV" "$IMAGES" cg fastapi dagster hono ripgrep root`, then `PRICE_BY_CRATE=1 MECH_PROJECT="$p" python3 $S/price-root-split.py "$tag"` | Integrator |
   | G3 | `python3 $S/price-malloc-calls.py "$tag" "$p"` | Integrator |
   | G4, G5 | the `nm` line of section 5 | Integrator |

   (`$E` = $EVIDENCE.)

   The benchmarks that prove it:

   | Benchmark | What it proves | Command | Pass | Who |
   |---|---|---|---|---|
   | the harness bench (divan) | `engine`, `evidence`, `execution`, `linter`, `profile` flat from N to 4N | `cargo run --manifest-path tools/Cargo.toml --bin benchmark-collector -- bench crate:benchmark` | exits 0, three growth measures; the `performance` lock holds | Integrator |
   | Ruff (12,770 of 13,167), Oxlint (2,644 of 2,687), Clippy (1,015 of 1,015) | parity unchanged through the SDK | `cd crates/ryo && benchmark-collector bench crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff && benchmark-collector bench crates/languages/idiomatic-sh-ryo-typescript/benchmarks/linters/oxlint && benchmark-collector bench crates/languages/idiomatic-sh-ryo-rust/benchmarks/linters/clippy`, then `three-scores.py "gate${REV}"` | the same PASS, FAIL, DEFERRED counts as build 139; `SCORES ruff 12770 of 13167 \| oxlint 2644 of 2687 \| clippy 1015 of 1015` | Integrator |
   | per-rule compile and case times (P38) | `bench/<lang>/<linter>` `python/verify/<rule>` `compile-ms`, `max-case-ms`, `total-ms` (Asymptote 1,742, 1,745 and 1,744 entries) through `verify_cases`, path-only | the linter benches above | the Asymptote locks hold | Integrator |
   | 12-workload findings | findings equal to build 139's on django pandas fastapi dagster cases hono vite tscases frontend ripgrep clap rustcases | `bash "$EVIDENCE/build/ports/short-check.sh" "$REV" --images "$IMAGES"` | exits 0, every step PASS | Integrator |
   | landing gate | findings, three scores, timing pairs, package tests, identity receipts through the SDK replay | `bash "$EVIDENCE/build/ports/landing/landing-gate.sh" "$REV" "$TREE" "$IMAGES"` | steps 1-5 PASS | Integrator |
   | window-nine (quiet-nine, startup-nine, window-warm) | every bar cell | the `window-nine.sh` loop of section 5 | every cell at build 139 or better beyond NF | Integrator (gate .27) |
   | the gate window | the judged verdict per cell | `gate-window.py` and `gate-compare.py` (item 7) | `gate-compare.py` exits 0 | Integrator (gate .27) |
   | price line by crate | G1 per crate and total; row 57 | `price-line-run.py`, `price-root-split.py` (item 7) | no breach of +0.2% | Integrator |
   | allocator calls | G3 | `price-malloc-calls.py` | within +0.5% | Integrator |
   | retention | a retaining run against ordinary evaluation, after edits | `edit_matrix.py SPEC EVIDENCE` (crates/ryo/benchmarks/retention) | answers equal | Integrator |
   | the Tastemaker check bench | release against candidate on the 294 cases | `bench.py measure ..` (Tastemaker's) | unchanged | Tastemaker |
   | allocation tests | n/a here: lint's `tests/allocation.rs` covers the path | n/a | n/a | n/a |

8. TASTEMAKER

   In the repository's top-level tastemaker.toml:

   | Entry | What it holds |
   |---|---|
   | `crate-benchmark`, the `benchmark-collector` spec, `nu-hex-benchmark`, `crate-benchmark-contracts`, `nu-hex-benchmark-contracts`, `benchmark-doc-page` | the harness's and its contracts' crate and hex entries (`domain-libraries = []` on both nu-hex lines) |
   | `internal-package-allowlist` (2 lines) | tools/benchmark (SDK and tool libraries) and tools/benchmark_contracts (the SDK). |
   | new `internal-package-allowlist` lines | `crates/ryo/benchmarks/lint_images/Cargo.toml` (idiomatic-sh-ryo-sdk, -python, -typescript, -rust, -measure, -profile); `tools/profile_tools/Cargo.toml` (none: `allowed-packages = []`, tm-entries.md); each `crates/languages/idiomatic-sh-ryo-<lang>/benchmarks/linters/<linter>/Cargo.toml` (the SDK, its language, idiomatic-sh-benchmark, idiomatic-sh-benchmark-contracts): "no benchmark names an engine crate". |
   | `crate-profile-tools` | (idiomatic.arch/crate, package idiomatic-sh-profile-tools, library profile_tools, binary absent, distribution absent). |
   | `idiomatic.ryo/benchmark-linter@0.2.6` (0.2.5 plus main's `composition-profile` entry) | for the restored `composition/profile.rs`, written before the build. |
   | `crate-layers`, `provider-imports` | stay; `instruments-composed-at-edge` holds the plain images. |

Declare <original-worker>-heap with the same workload entry and the system allocator. Only the ordinary worker root
defines its platform allocator. Select and seal the actual executable before collection; build by target name, no
allocator feature.

The native observer directly parents the measured child inside the lease and deadline wrapper. Sample task/*/stat
while threads live, retain by TID, observe exit before reap for process I/O, return child status. Observation.load
is LoadReadings { before, after }: LoadReading::Unavailable or Measured(LoadAverage), lossless From<f64> and
inverse. The private observe_before takes Deadline::After(Duration) or Unbounded; observe delegates with Unbounded. Preserve
timeout 124.

Retain calls, cycles, instructions, cache_misses, branch_misses. Derive IPC only for supported nonzero cycles, else
unsupported. Own one perf session per controlled observer/FIFO, cloning its handle into participants; per-thread
Callgrind transitions. on(TraceFile) combines five in-process tools.

Measure the same operation on fixed N and 4N inputs with identical workers, pinned inputs and collector on both
arms. Emit ns-per-element=tN/N, ns-per-element-4n=t4N/(4N), growth-percent=100*((t4N/(4N))/(tN/N)-1); compare all
three. Restored harness runs against the pinned implementation too.

Dispatch bench crate:<lib>, profile crate:<lib> --by-crate --observers all --out DIR, profile image:<image>
WORKLOAD --by-crate --observers LIST --out DIR and build-profile --out DIR; preserve profile BENCH syntax. Validate
full argv before dispatch. Join run metrics and build P39/P40 by library and measure.

Check physical argv and child environment per layout; require equal logical inputs, digests and workers. Replay
judges CPU1, wall1, wall10, peak1,
peak10 and empty-manifest startup only; ordinary workloads keep warm/edit/store. Generate floors from identical
build-139 replay arms. Fail for missing, extra or regressed cells or unsuccessful child; plant all four and changed
workers/argv in real two-arm commands. Include root in G1/G3; G1 counts sub-1% shares in total only. Store uses
additive byte floor.

I001 runs from the first build over general relations. Reduce whole-file regex and comment/import join work.
Require byte equality of all 587 fastapi findings and unchanged cases and Ruff parity. Price 413 M finishing Ir,
0.22 s isolated fastapi, fastapi and dagster CPU1 better beyond NF; record the measured remainder. Root G1 must
retain the 7.3% join gain, at most 35,393,101,848 Ir. S1 awaits paired comparable G1 measurements.

The performance target registers each operation below. Move construction and expected output from its public
use-case fixture outside timing; call the method on 16 then 64 requests and consume every result. The profile
fixture owns local ChildrenFake and ProfileToolsPort mocks. Use the profile-ryo request to exercise both
heap and CPU children, report writing and the receipt. The ordinary command would return Unasked immediately.

| Public operation | performance target group | Timed call and fixture |
|---|---|---|
| account_defaults | use_cases::account_defaults | Use the account_defaults/use_case_test success subject, constructing the real implementation and consuming its account_defaults result. |
| admit_measurement | use_cases::admit_measurement | Use the admit_measurement/use_case_test success subject, constructing the real implementation and consuming its admit_measurement result. |
| audit | use_cases::audit | Use the audit/use_case_test success subject, constructing the real implementation and consuming its audit result. |
| certify | use_cases::certify | Use the certify/use_case_test success subject, constructing the real implementation and consuming its certify result. |
| check_worker_request | use_cases::check_worker_request | Use the check_worker_request/use_case_test success subject, constructing the real implementation and consuming its check_worker_request result. |
| collect | use_cases::collect | Use the collect/use_case_test success subject, constructing the real implementation and consuming its collect result. |
| compare | use_cases::compare | Use the compare/use_case_test success subject, constructing the real implementation and consuming its compare result. |
| measure | use_cases::measure | Use the measure/use_case_test success subject, constructing the real implementation and consuming its measure result. |
| measure_corpus | use_cases::measure_corpus | Use the measure_corpus/use_case_test success subject, constructing the real implementation and consuming its measure_corpus result. |
| operate | use_cases::operate | Use the operate/use_case_test success subject, constructing the real implementation and consuming its operate result. |
| prepare_cases | use_cases::prepare_cases | Use the prepare_cases/use_case_test success subject, constructing the real implementation and consuming its prepare_cases result. |
| run_ryo | use_cases::run_ryo | Use the run_ryo/use_case_test success subject, constructing the real implementation and consuming its run_ryo result. |
| select_cases | use_cases::select_cases | Use the select_cases/use_case_test success subject, constructing the real implementation and consuming its select_cases result. |
| stage_suite | use_cases::stage_suite | Use the stage_suite/use_case_test success subject, constructing the real implementation and consuming its stage_suite result. |
| validate_case_receipts | use_cases::validate_case_receipts | Use the validate_case_receipts/use_case_test success subject, constructing the real implementation and consuming its validate_case_receipts result. |
| verify_cases | use_cases::verify_cases | Use the verify_cases/use_case_test success subject, constructing the real implementation and consuming its verify_cases result. |
| verify_inventory | use_cases::verify_inventory | Use the verify_inventory/use_case_test success subject, constructing the real implementation and consuming its verify_inventory result. |
| verify_reference_cases | use_cases::verify_reference_cases | Use the verify_reference_cases/use_case_test success subject, constructing the real implementation and consuming its verify_reference_cases result. |
| verify_rule_profiles | use_cases::verify_rule_profiles | Use the verify_rule_profiles/use_case_test success subject, constructing the real implementation and consuming its verify_rule_profiles result. |
| profile | profile | ProfileUseCaseImpl::new(children, tools).profile(request); require both worker launches, reports and matching stdout. |
| case_execution::candidate | services::case_execution | Invoke case_execution::service::candidate using its successful collector caller inputs and verify its returned result or output. |
| case_selection::select | services::case_selection | Invoke case_selection::service::select using its successful collector caller inputs and verify its returned result or output. |
| certification_probe::probe | services::certification_probe | Invoke certification_probe::service::probe using its successful collector caller inputs and verify its returned result or output. |
| certified_measurement::admit | services::certified_measurement | Invoke certified_measurement::service::admit using its successful collector caller inputs and verify its returned result or output. |
| certified_measurement::pair | services::certified_measurement | Invoke certified_measurement::service::pair using its successful collector caller inputs and verify its returned result or output. |
| certified_measurement::conclude | services::certified_measurement | Invoke certified_measurement::service::conclude using its successful collector caller inputs and verify its returned result or output. |
| check_profile::registered | services::check_profile | Invoke check_profile::service::registered using its successful collector caller inputs and verify its returned result or output. |
| check_profile::profile | services::check_profile | Invoke check_profile::service::profile using its successful collector caller inputs and verify its returned result or output. |
| growth::plan | services::growth | Invoke growth::service::plan using its successful collector caller inputs and verify its returned result or output. |
| growth::grow | services::growth | Invoke growth::service::grow using its successful collector caller inputs and verify its returned result or output. |
| image_profile::registered | services::image_profile | Invoke image_profile::service::registered using its successful collector caller inputs and verify its returned result or output. |
| image_profile::profile | services::image_profile | Invoke image_profile::service::profile using its successful collector caller inputs and verify its returned result or output. |
| input_metadata::admit | services::input_metadata | Invoke input_metadata::service::admit using its successful collector caller inputs and verify its returned result or output. |
| input_metadata::admit_rules | services::input_metadata | Invoke input_metadata::service::admit_rules using its successful collector caller inputs and verify its returned result or output. |
| authority::require_authority | services::authority | Invoke authority::service::require_authority using its successful collector caller inputs and verify its returned result or output. |
| authority::verify_context | services::authority | Invoke authority::service::verify_context using its successful collector caller inputs and verify its returned result or output. |
| inventory_verification::verify | services::inventory_verification | Invoke inventory_verification::service::verify using its successful collector caller inputs and verify its returned result or output. |
| inventory_verification::certify_registered | services::inventory_verification | Invoke inventory_verification::service::certify_registered using its successful collector caller inputs and verify its returned result or output. |
| measurement::run | services::measurement | Invoke measurement::service::run using its successful collector caller inputs and verify its returned result or output. |
| project_request::request | services::project_request | Invoke project_request::service::request using its successful collector caller inputs and verify its returned result or output. |
| receipt_validation::validate | services::receipt_validation | Invoke receipt_validation::service::validate using its successful collector caller inputs and verify its returned result or output. |
| registered_certification::admit | services::registered_certification | Invoke registered_certification::service::admit using its successful collector caller inputs and verify its returned result or output. |
| registered_certification::pin_rule | services::registered_certification | Invoke registered_certification::service::pin_rule using its successful collector caller inputs and verify its returned result or output. |
| registration::stage_rule_profile | services::registration | Invoke registration::service::stage_rule_profile using its successful collector caller inputs and verify its returned result or output. |
| registration::register | services::registration | Invoke registration::service::register using its successful collector caller inputs and verify its returned result or output. |
| worker_identity::check | services::worker_identity | Invoke worker_identity::service::check using its successful collector caller inputs and verify its returned result or output. |
| worker_request::prepare | services::worker_request | Invoke worker_request::service::prepare using its successful collector caller inputs and verify its returned result or output. |
| worker_request::configure | services::worker_request | Invoke worker_request::service::configure using its successful collector caller inputs and verify its returned result or output. |

Run from the assembled checkout:

```bash
cargo bench --manifest-path tools/Cargo.toml --offline -p idiomatic-sh-benchmark --bench performance
```

Expect every named operation at 16 and 64 with three growth measures and matching reference locks.

The collector runs the program-load crate bench through its packaged operation; the constructor, including injected
terms, is compiled by programs. The restored provider P36 benchmarks exercise the production numbered walk and project
operations. The languages builder supplies the Python fillers operation and fixture; benchmarks registers and compares
its G11 lock at both sizes. The release smoke exercises installed query commands and all nine linked languages.
For comparative pricing keep both original measured arms. For the shared screen/tree change count 350,349 fewer
File::pass calls and 1,455,145,815 fewer Ir on the §1 control. Attribute that effect once. For §3 compare
1,470,823,231 to 544,088,380 lowering/admission Ir, 594,731 to 272,001 expansions, 700,471,502 zero-file Ir,
64 ms observer re-lowering and 19 ms empty epoch. Separate the 103 ms typing share from the 71.9–74.1 ms pack target.
For §4 require owner preparation 1.637 to 0.351 CPU-s, 412 requirement_bindings at each worker count and independent
buffer creation and scan.clear charges. Price all eight workloads at ten workers on wall, CPU and heap. The
pool-py pre-join/c63 pack ten-worker wall controls for fastapi, Django, pandas and dagster are respectively
0.276, 0.842, 1.090 and 1.668 s. For the keyed index price 548,984,111 to about 391 M Ir and zero copies;
Variant C's −0.294% dagster spike is an observation. Use each cell's own NF and record missed gains as OWED.

Keep each D2 result from gate-outcome §8.4: dagster suppression including the clean RUF100 share (2.651 to
0.680 CPU-s historical control) and both Rust mention-reading rule receipts. Require equal findings, unknowns and
ordered refusals. Use §8.3 for the independent live product Root hold: at the original worker count require equal
SARIF, at most 35,393,101,848 Ir and matched warm/edit/store evidence once the candidate-linked product is available.
Price the six replay cells against the replay control separately.

Use the catalog-backed bind fixture with two equally shaped ordinary bases of differing scope. Run substituted
passes and partition over distinct emits, catalog scope and hosted File columns. Use plan steps(n) at both sizes;
each owning package builds its inputs locally. Measure project population on a nonempty closed group through
a substitute spread with ordered shard outputs.
Price per-language fill and project as separate locked operations, including TS embedded relation counts at every
per-file read. Price SDK operator_word over actual operators. Use the normal scheduler claim benchmark; exercise a
near-limit seeded counter outside timing. Retain each worker's opening and last live CPU samples before exit.

For the fact-only N23 workload read actual borrowed contributions, require zero owned_cell and owned_at, and keep
the memory store round trip. Plan judge/lower and programs load.assemble/bind.rule exercise accepted and refused
inputs with both outcome counts recorded. Check the collector’s attributed counts and timing in the workload output.

The explicit profiler calls ryo_cli::resources::run with its kit and prints rows after join. The lint images pass
their kit and a separate report to Linter::instrumented. In diagnostic compositions select
report::check_session_line_with(kit.clone()) or report::node_counters_event_with(kit.clone()) before construction.
The five combined tools emit clock, counts, hardware, trace and run_counters. The other four use dedicated
allocation/heap processes with dhat, a collection-disabled Callgrind child with one shared InstructionControl,
and a perf-record child with its own FIFO and one shared PerfControl. Compare every point/tool/outcome against the
fixture's expected observations, save the finalized trace, scoped Ir, FIFO writes, positive samples and raw PMU
receipt. Enable/disable must bracket the operation; the off arm emits nothing. Keep the same input and findings.

At integration register retained-fastapi-warm on image:vec and retained-fastapi-edit on image:vec_metered. Seed
before each observation, change one file only in the edit case and reuse the same store. The collector publishes the
measured artifacts under the selected capture directory. Every registered zero-file image uses the original startup
pack with an empty
file list (tm uses an empty manifest). I18 records per-linked-image P39 and actual unit P40 before any join.

For I4 set REF_TREE to the build-139 checkout and REF_COLLECTOR and NEW_COLLECTOR to their respective absolute
collector executable paths. Each invocation runs from its Ryo root.

For the two-arm scripts, REV and IMAGES are the candidate revision and image directory. The reference image
directory is REFERENCE_IMAGES. Export TREE, REV, IMAGES, REFERENCE_IMAGES, REF_TREE, REF_COLLECTOR and
NEW_COLLECTOR. Run I14 first in the same shell as I2, I15 and I20.

The collector writes original target, workload, revision, arm, worker count and measured argv with each capture.
Keep artifact paths relative to the capture directory. Each by-crate row has an artifact path to its raw observer
output. Build output supplies linked_images by library, P39 components keyed by image and P40 by compilation unit.
Build each P39/P40 artifact as an index keyed by image/unit, holding library, unit, value and original artifact path.
For P39 store IMAGE.nm from nm -S --size-sort -C on that image. Each receipt maps attributed hex addresses
to the exact demangled symbols. Sum their recorded sizes. For P40 retain Cargo timings HTML and cargo metadata
JSON. Index a unit by package_id/unit_index, record its target, and compare the original UNIT_DATA duration.
For P6 keep perf script stacks separated by blank lines plus frame-map.json mapping libraries to decoded symbol names,
including inline frames. For P11 keep start_cpu_s, last_live_cpu_s, start_time_s and last_live_time_s per TID.
Select expected_points from the workload fixture before running the process. Map library to point to expected count
fields (including outcome keys); recording emissions cannot define the oracle. Store trace.json beside meter.txt.
Generate the archive from actual linked symbols and Cargo unit timings. Validate the original files before accepting.
Full.py and every phase reader consume signed admission from clocks, counters from live and four intervals from the
five process samples. Preserve both arms on the same workload, reject a missing split record and plant negative admission.

Run I18 before I13 and I17. The build writer records P39-binary-bytes and P40-compile-s in by-crate.json
under kinds, with the same library names and value records as the run writer.

The wrapper takes subcommand, retained root if used, manifest, output, workers and independently optional index
paths. Clear both TM_CORPUS_INVENTORIES and TM_CORPUS_PROJECTS; export only supplied paths for the 139 child with
historical argv. Candidate receives --inventories PATH and/or --projects PATH only when supplied, neither
environment variable. Verify actual argv and child environment against each layout, compare logical inputs, digests,
workers, receipts and ordered REFUSAL lines at one and ten workers. Plant one changed authority.
Select namespace under the supplied root using framed index presence and content digests plus inherited inventory
content. Hash once per distinct input, distinguish omitted and present-empty, preserve per-request differences and
existing namespaces. Change index bytes with identical resolved paths and verify a miss under the same root.
In inline_skipped join by file and start_line and retain byte order. Restrict that binding’s skip-line regex to
comments whose (file,start_line) occurs in import_positions. Keep skip_positions for other consumers, scan all
comments for skip_file and off/on, preserve multiline, final-line and suppression semantics.

## 4. Checklist

| Line | This crate's pass condition | How to verify | Who |
|---|---|---|---|
| A1 three public sections | Grouped package contracts, owned ports and factories in api.txt | Read the package listing and run section 1 | Builder |
| A2 use cases named like their dirs | Each collector call and image callback maps to its package in api.txt | Read the package listing and run section 1 | Builder |
| A3 ports declared by their user | EnginePort and ProfileToolsPort belong to the consuming harness | Read the listing and compile | Builder |
| A4 implementer has everything public | Public callback inputs, error variants, measurement constructors and readings in api.txt | Read the package listing and run section 1 | Builder |
| A5 everything else private | The binary owns both writer modules; implementation modules are private | Read the package listing and run section 1 | Builder |
| A6 factories called only by edges | tools sit outside the tree's directions; only edges and tools compose | read the built work | Builder |
| A7 built API equals api.txt | Compare actual public declarations package by package to api.txt and carried moves; zero omissions or extras | Run B9 and section 1 | Builder |
| B1 no public Option | PhaseObservation, WorkerProtocol and InstructionReading preserve absence with named variants | Read the package listing and run section 1 | Builder |
| B2 no bare primitives | Registration and opaque numeric readings at public boundaries | Read the package listing and run section 1 | Builder |
| B3 one definition per concept | `check-types.py` 0 defined twice (the folder defines no Ryo type) | `check-types.py` | Builder |
| B4 variants and fields listed | Read variants, fields and conversions in each listing section | Read the package listing and run section 1 | Builder |
| B5 no layout word | no benchmark names a table, column or row type (sheet.md:533) | read the file and line named | Builder |
| C1 deps injected once | The image composes the language, pool, store, kit and session report once | Read the listing and compile | Builder |
| C2 no store in a method | `check-di.py` prints nothing | `check-di.py` | Builder |
| C3 methods take what they act on | observe takes the command, observer and output directory; collect supplies a bounded duration | Read the listing and compile | Builder |
| C4 generic injected types | n/a: as C1 | n/a | n/a |
| C5 `dyn` once per call | Generic image kit, borrowed report writer and no per-cell dispatch | Read the listing and compile | Builder |
| C6 only edges name concrete implementations | the images call only the SDK; the front-door greps of section 5 | section 5 commands | Builder |
| C7 a test through fakes | `EnginePort` fakes; the target-local `ProfileToolsPort` mock and direct adapter tests | read the built work | Builder |
| D1 spec matches namespace | tm-entries.md:217, :219 (`domain-libraries = []`), `crate-profile-tools` | read the file and line named | Integrator |
| D2 concept + primitive paths | `check-files.py` prints nothing for benchmarks; new rows use `<name>.rs` + `<name>/service.rs` | `check-files.py` | Builder |
| D3 one trait per concept | n/a: no domain concept | n/a | n/a |
| D4 no catch-all names | sheet 5t | read the built work | Builder |
| D5 imports per directions | `check-graph.py` 0; IMPORTS `sdk, the nine languages, measure, profile` equals item 6's MAY IMPORT | `check-graph.py` | Builder |
| E1 no open violation | the tm-entries.md section 5.15 row done in tm-entries.md:212-222 | read the file and line named | Integrator |
| E2 entries exist | tm-entries.md:598-599 (lint_images allowlist with measure and profile, the tools/profile_tools allowlist) | read the file and line named | Integrator |
| E3 old-path rules re-pointed | the asymptote run templates and the allowlist paths | read the built work | Integrator |
| E4 new rules drafted | the front-door allowlists; `benchmark-linter@0.2.6` | read the built work | Integrator |
| F1 live gains name an item | row 57 (`exit_process`) | read the built work | Builder |
| F2 hot data in the store | no benchmark crosses per cell | read the built work | Builder |
| F3 allocation and crossing tests | `vec_exits_through_exit_process_with_its_outputs_complete`; S8 and S12 (gate-nocopy.md G1, G5: a judged image reads no clock in Ryo's code) | read the built work | Integrator |
| F4 perf section complete | section 2 and the bar table | read the built work | Builder |
| G1 benchmarks still build and measure the same | the front-door names of item 3 (sheet 5 (a)-(e), 8) | read the built work | Integrator |
| G2 stderr keys and events still produced | `vec_prints_every_check_session_key`, `local_adapter_emits_node_counters` | read the built work | Integrator |
| H1 owns one thing | "the measurement of Ryo" | read the built work | Builder |
| H2 levers change inside one place | row 57 lives in the image alone | read the built work | Builder |
| H3 self-contained tests | Check each manifest and the target-local doubles | B5 and the direct adapter assertions in tests.tsv | Builder |
| H4 minimal surface | Check the consumer inventory and the private bounded observer | Section 1 and B9 | Builder |
| I1 no open choice; commands | `check-workorders.py` prints nothing for benchmarks | `check-workorders.py` | Builder |
| I2 moves cover the concept | `coverage.py` 0 failures | `coverage.py` | Builder |
| I3 tests carried or explained | `tests-coverage.py` prints nothing; item 5 | `tests-coverage.py` | Builder |
| I4 commands run as written | section 5 | section 5 commands | Builder |
| I5 contracts compile together | Benchmark API probes in the generated workspace | n/a | n/a |
| J1 quotes match | `check-quotes.py` 0 failures | `check-quotes.py` | Builder |
| J2 ledger complete | `check-ledger.py` 0 failures | `check-ledger.py` | Builder |
| J3 spec matches | spec.md section 9 matches item 6 | read the file and line named | Builder |
| K1 dataflow nodes | n/a: tools sit outside the tree; no benchmarks node | n/a | n/a |
| K2 `dataflow.py` passes | 0 failures | read the built work | Builder |
| K3 probe type-checks | Compile the composition package per BUILD.md §3.3 and the benchmark consumer per section 1 | Read the listing and compile | Builder |
| K4 consumer compile | Section 1 warning-denied consumer compile exercises profile and image signatures | section 1 | Builder |
| L1 no language concept in Ryo crates | `leaks.py` 0 | `leaks.py` | Builder |
| L2 no rule concept in Ryo crates | `leaks.py` 0 (rule ids live in the packs, allowed by L4) | `leaks.py` | Builder |
| L3 relations declared by languages | `leaks.py` 0 | `leaks.py` | Builder |
| L4 packs only under tools/ and languages/*/benchmarks/ | benchmark packs and replay inputs belong to the tools and language benchmark directories | read the built work | Builder |
| M1 semantic relations fit | benchmarks call the SDK only | read the built work | Builder |
| M2 no parser assumption | as M1 | read the built work | Builder |
| M3 repository-wide answers | as M1 | read the built work | Builder |
| M4 earlier phase fits | as M1 | read the built work | Builder |
| M5 nothing semantic dropped | as M1 | read the built work | Builder |
| N1 wall P1 | owner of P1: window-nine wall cells | read the built work | Integrator |
| N2 CPU P2 | owner of P2: window-nine CPU cells | read the built work | Integrator |
| N3 phase clocks P3 | every `CHECK_SESSION` key kept; the seven clocks in the measuring images (decision 8) | read the built work | Integrator |
| N4 start-up P4 | owner of P4; `HARNESS_STARTUP` keeps its three keys | read the built work | Integrator |
| N5 warm and one edit P5 | owner of P5 (window-warm.py) | read the built work | Integrator |
| N6 CPU samples | collector `--by-crate` and `profiling.py outputs` | `profiling.py outputs` | Integrator |
| N7 off-CPU | `ryo_profile`'s clock adapter `off_cpu_ns` read by `profiling.py outputs` | `profiling.py outputs` | Integrator |
| N8 call time | as N7 | read the built work | Integrator |
| N9 latency | as N7 | read the built work | Integrator |
| N10 thread utilisation | n/a: P11 is scheduler's and lint's (profiling.md:238) | n/a | n/a |
| N11 start-up by crate | the zero-file run profile | read the built work | Integrator |
| N12 instructions | `price-line-run.py`, G1 | `price-line-run.py` | Integrator |
| N13 inclusive | the run profile | read the built work | Integrator |
| N14 cache misses | `cachesim` observer | read the built work | Integrator |
| N15 branch misses | `cachesim` observer | read the built work | Integrator |
| N16 hardware counters | `unsupported` recorded, never a number, where `perf stat` fails | read the built work | Integrator |
| N17 peak RSS | the run profile | read the built work | Integrator |
| N18 peak heap | the heap observer; `heap1`, `heap10` | read the built work | Integrator |
| N19 heap at peak | the run profile | read the built work | Integrator |
| N20 allocator calls | the run profile; G3 | read the built work | Integrator |
| N21 allocated bytes | the run profile | read the built work | Integrator |
| N22 allocations independent of N | n/a: benchmarks `n` (profiling.md:273) | n/a | n/a |
| N23 cell crossings | n/a: P24 `n` (profiling.md:251) | n/a | n/a |
| N24 retained bytes | n/a: execute only | n/a | n/a |
| N25 page faults | `counters` observer | read the built work | Integrator |
| N26 context switches | `counters` observer | read the built work | Integrator |
| N27 migrations | `counters` observer | read the built work | Integrator |
| N28 syscalls | `io` observer | read the built work | Integrator |
| N29 file bytes | `io` observer | read the built work | Integrator |
| N30 kept-store size | owner of P31's runner (window-warm.py `store`) | read the built work | Integrator |
| N31 session counters | every `CHECK_SESSION live`, `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS` key read by name (decision 8) | read the built work | Integrator |
| N32 node counters | `ryo::node_counters` read by profile_evidence.rs and writer.rs | read the built work | Integrator |
| N33 rows in and out | n/a: no point | n/a | n/a |
| N34 outcomes | n/a: no point | n/a | n/a |
| N35 growth | harness bench at N and 4N, three measures | read the built work | Integrator |
| N36 micro-bench | `[[bench]] performance` through the harness's public use cases and private inputs | read the built work | Builder |
| N37 rule compile times | owner of P38 (`bench-verify` `compile-ms`, `max-case-ms`, `total-ms`) | read the built work | Integrator |
| N38 binary size | `build-profile` (P39) | read the built work | Integrator |
| N39 compile time | `build-profile` (P40) | read the built work | Integrator |
| N40 tool: clock | `vec_metered`'s METER clock rows (`ryo_profile`'s adapters) read by `profiling.py outputs` | `profiling.py outputs` | Integrator |
| N41 allocations under dhat in ryo-profile-alloc | Harness declares no engine point. Verify the dedicated run and raw artifacts under I16. | outbound/profile point controls | Integrator |
| N42 tool: counts | n/a for the point test (no point); counts rows in `vec_metered` | n/a | Integrator |
| N43 tool: trace | as N40, trace spans | read the built work | Integrator |
| N44 Callgrind instructions in controlled child | Harness declares no engine point. Verify the dedicated run and raw artifacts under I16. | outbound/profile point controls | Integrator |
| N45 samples in perf-controlled child | Harness declares no engine point. Verify the dedicated run and raw artifacts under I16. | outbound/profile point controls | Integrator |
| N46 heap snapshots under dhat in ryo-profile-alloc | Harness declares no engine point. Verify the dedicated run and raw artifacts under I16. | outbound/profile point controls | Integrator |
| N47 tool: hardware | as N40, or `unsupported` | read the built work | Integrator |
| N48 tool: run counters | the gate images pass `InstrumentsOff` through `Linter::instrumented`; build 139's clock keys with readings only in `*_metered` (`CHECK_SESSION clocks`, `RunClocksPort::clocks`) | read the built work | Integrator |
| N49 the kit in every service | n/a: not an engine crate (profiling.md:388) | n/a | n/a |
| N50 typed points | n/a: POINTS none (a tool) | n/a | n/a |
| N51 no point per element | NOT MEASURED AT A POINT of item 6 | read the built work | Builder |
| N52 swappable parts injected | SWAPPABLE PARTS of item 6 (spec.md section 9) | read the file and line named | Builder |
| N53 only edges pick tools | only tools/*, lint_images and the edges name `ryo_profile`; the `cargo tree` loop of section 5 prints 0 | section 5 commands | Integrator |
| N54 zero cost off | the six images built; the `nm` G4/G5 check with its planted failure | read the built work | Integrator |
| N55 per-step landing-gate line | n/a: no per-step point | n/a | n/a |
| N56 PROFILE item complete | item 6; `profiling.py static benchmarks` prints nothing | `profiling.py static benchmarks` | Builder |
| N57 IMPORTS name measure | n/a: every crate but measure and benchmarks (profiling.md:402) | n/a | n/a |
| N58 no withdrawn design | `profiling.py static` prints nothing | `profiling.py static` | Builder |
| N59 crate in every measure | `profiling.py outputs` over the run and crate profiles prints no MISSING line | `profiling.py outputs` | Integrator |

118 checklist IDs. See qa.md for the disposition and verification stage of every ID.
The consumer compiles the four benchmark listings with a local provider callback and instrumentation kit.

Production lint, replay and validation build sdk::LanguageRegistrations::default() and pass the same mutable bundle to
each provider’s register(kit.clone(), &mut languages) in caller order. Configured Python calls register_with_settings.
The SDK records each checked connection and its typed worker at the same ordinal. Linter::instrumented consumes
LanguageRegistrations<K> with the matching kit. Direct connection metadata reads can still call linked.
Create one LanguageRegistrations<K> in run. Pass target, kit.clone() and &mut registrations to the callback.
Use its returned LanguageName for SourceLanguage::Named and move the populated bundle into Linter::instrumented.
Default registers the image’s provider. Python also registers Py310 for python-target=3.10. Each callback returns
its canonical name (python, typescript or rust) after registration succeeds. Any other explicit target returns
ProviderError::Unsupported with the original spelling before opening output.

ReportTitle and ProviderSetting own opaque text with both String conversions and AsRef<str>. WorkerCommand returns
its original borrowed argument through the inverse conversion. The heap formatter reads u64::from(&heap.allocations)
and u128::from(&heap.bytes) from the same borrowed totals in both ordinary and companion image branches.

The product query-run and zero-file registrations use command_test.rs FUNCTIONS over sample and empty roots.
Run `ryo query run --root ROOT --text FUNCTIONS` from the command fixture; zero-file uses a fresh empty directory.
Record the actual root-relative file paths and SHA-256 digests in input-files.json: the pinned sample has only
lib.rs and the zero-file map is empty. Each capture saves its query bytes in query.ryoql.
Capture the launched product PID in work/product.pid and keep
perf script headers with comm and pid/tid. Attribute CLI samples to that PID, P12 to zero-file, P39 to the linked
release ryo image and P40 to the actual compilation unit.

All benchmark packages have zero Cargo features and export only production items. Unit tests own their mocks.
The BDD, performance and collector targets keep their own setup. Each package tests the adapters it implements.
Its tests construct local inputs and assert results, errors and side effects directly. tests.tsv records the behaviors.
Ruff, Clippy and Oxlint each test their own preparation directory, operational errors, rule configuration,
canonical identity texts, deterministic settings and pinned version. No test imports another package’s test code.
The image probe passes a local provider, kit, findings finalizer and completion callback to the listed run function.
The replay process test compares the benchmark’s receipt order, refusal records and output bytes.

## 5. Done when

9. DONE WHEN:

### Builder checks on the actual crate PR head

Apply the [crate PR landing gate](../BUILD.md#22-landing-a-crate-pr). Compile and test the real package and its
affected migrated consumers before stacking dependent work. Keep generated-interface fit probes separate.

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the benchmark tool packages compile with warnings denied (its SDK dependency is the SDK's stub) | see B1 below | exits 0 with no warning |
| B2 | build 139's reference images are the pinned ones | `(cd /workspaces/ryo-reference-images/2a207464c && sha256sum -c SHA256SUMS)` | prints OK for tm, vec, vec_ts and vec_rust |
| B3 | all applicable package tests pass | `cargo test --manifest-path tools/Cargo.toml -p idiomatic-sh-benchmark -p idiomatic-sh-benchmark-contracts -p idiomatic-sh-profile-tools --no-fail-fast` | All applicable cases execute and pass on the PR head, with zero ignored or missing. |
| B4 | no benchmark names a Ryo crate but the SDK (`ryo::`), the languages, measure and profile | see B4 below | prints nothing |
| B5 | no benchmark manifest lists an engine crate | see B5 below | prints nothing |
| B6 | no feature or environment switch picks a tool | see B6 below | prints nothing |
| B7 | the PROFILE item agrees with the pages | `python3 $C/checks/profiling.py static benchmarks` | prints nothing |
| B9 | each built public surface matches its package listing and carried exports | see B9 below | four rustdoc comparisons exit zero with no added, missing or different items |
| B8 | the replay through the SDK writes build 139's receipts (decision 1), on build 139 before the executor is deleted | see B8 below | passes tm_batch_replay_is_byte_equal_through_the_sdk (byte-equal receipt files); a difference goes to the owner with the receipts |

```bash
# B1: the tools' workspace, every target and feature, warnings denied.
RUSTFLAGS=-Dwarnings cargo check --manifest-path tools/Cargo.toml -p idiomatic-sh-benchmark \
  -p idiomatic-sh-benchmark-contracts -p idiomatic-sh-profile-tools --all-targets --all-features --offline
# B4: check each path in each source line, including replay.
python3 "$C/benchmarks/verify.py" sources .
# B5: inspect resolved package names, including replay.
python3 "$C/benchmarks/verify.py" dependencies .
# B6: the removed switches stay removed.
bash -eu <<'SWITCHES'
status=0
git grep -nE 'heap-profile|bench-hooks|required-features|RYO_INSTRUMENTS' -- 'tools/*/Cargo.toml' tools/benchmark/src \
  crates/ryo/benchmarks/lint_images 'crates/ryo/crates/languages/*/benchmarks/linters/*/Cargo.toml' || status=$?
test "$status" -eq 1
SWITCHES
# B9: extract complete rustdoc JSON from each assembled package and compare its exported paths and signatures.
bash -euo pipefail <<'PUBLIC_API'
for lib in benchmark benchmark_contracts profile_tools ryo_lint_images; do
  manifest=tools/Cargo.toml
  pkg="idiomatic-sh-${lib//_/-}"
  if [[ $lib == ryo_lint_images ]]; then manifest=crates/ryo/benchmarks/lint_images/Cargo.toml; pkg=ryo-lint-images; fi
  target=$(mktemp -d)
  cargo +nightly rustdoc --offline --lib --manifest-path "$manifest" -p "$pkg" --target-dir "$target" -- \
    -Z unstable-options --output-format json
  python3 "$C/checks/listing-diff.py" "$lib" "$target/doc/$lib.json" "$C"
done
PUBLIC_API
# B8: on a checkout of build 139, the probe replays every identity manifest through capture.rs's batching over build
# 139's sdk::Linter (the reference one-batch replay and the candidate memory adapter) and through the executor's
# batch_mode_with_workers, and compares the receipt files byte for byte.
cargo test --manifest-path crates/tastemaker/benchmarks/project/live/Cargo.toml --test replay_probe
```

Run the report/parser regression in the shared runner's package, first at PR 1 and again when the collector
joins at PR 24. Include the previously covered paired medians and invalid-input cases. The table package's
contract and allocation targets exercise table behavior. See [BUILD §2.1](../BUILD.md#21-domain-package-test-acceptance).

For PR 24, exercise the dev runner introduced before the table PR. Select the same captured case on both
revisions, verify its results, collect the applicable tools and compare with the recorded settings. As a
negative control, supply a different fixture digest and require the comparison to refuse the pair. At final
join run the metered Django workload, verify findings and match the table build in its production caller
to the pinned index capture. Keep the raw tool outputs at their declared scope, including the isolated
allocation and heap runs. See the [build checkpoints](../BUILD.md#isolated-replay-and-the-whole-program-run)
and the [shared runner contract](../profiling.md#replaycase-and-the-shared-runner).

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | after both work orders join, require benchmark, benchmark_contracts, profile_tools and profiler in tools workspace metadata; every tools/ row of tests.tsv passes (the harness, benchmark_contracts, profile_tools) | see I1 below | passes each by name, measure_corpus included |
| I2 | the image process contracts hold (after I14, which builds tm and vec families in their two target subdirectories) | see I2 below | passes image_sources' two tests and the two process_contract tests, none ignored |
| I3 | all linter-bench rows pass | see I3 below | passes each, both Ruff `succeeds` included |
| I4 | the linter bench summaries equal build 139's | see I4 below | each exits 0 with the same PASS, FAIL and DEFERRED counts in its summary.json as build 139's run |
| I5 | parity unchanged | see I5 below | prints `SCORES ruff 12770 of 13167 \| oxlint 2644 of 2687 \| clippy 1015 of 1015` |
| I6 | findings equal on the 12 workloads, identity receipts | `bash "$EVIDENCE/build/ports/short-check.sh" "$REV" --images "$IMAGES"` | exits 0 with every step PASS |
| I7 | the landing gate passes, receipts equal through the SDK replay | `bash "$EVIDENCE/build/ports/landing/landing-gate.sh" "$REV" "$TREE" "$IMAGES"` | steps 1-5 PASS |
| I8 | every bar cell at build 139 or better beyond its noise floor (after nf139) | see I8 below | every cell passes |
| I9 | the judged verdict per cell (gate .27) | see I9 below | exits 0 (exit 1: a cell FAILs; exit 2: no verdict, re-run the window) |
| I10 | allocator calls within +0.5% (G3) | see I10 below | prints MALLOC lines within +0.5% and no BREACH line |
| I11 | the harness bench runs at N and 4N | `cargo run --manifest-path tools/Cargo.toml --bin benchmark-collector -- bench crate:benchmark` | exits 0 and prints the three growth measures for each bench |
| I12 | exercise each benchmark tool library | see I12 below | three crate profiles, each with positive own P6 and real P21 |
| I13 | validate each tool against its own run and build receipts | see I13 below | exits zero for benchmark, benchmark_contracts and profile_tools |
| I14 | the six lint images and tm build in one cargo build and tm with no feature | see I14 below | exits 0 and writes seven binaries |
| I15 | no test-only or profile code in the judged images or `ryo` (G4, G5) | see I15 below | every plain symbol table is clean and every metered positive control matches |
| I16 | the metered image prints its METER rows | see I16 below | exits 0, writes /tmp/vec-metered/meter.txt and prints nothing |
| I17 | exercising image and startup evidence | see I17 below | each library passes the joined check for its workload |
| I18 | binary sizes and compile times for every crate | see I18 below | exits 0 and writes P39-binary-bytes and P40-compile-s for every crate |
| I19 | the profile tools' tests pass | `cargo test --manifest-path tools/Cargo.toml -p idiomatic-sh-profile-tools` | passes instruction_totals_keep_the_completed_build, by_crate_lists_every_crate, metered_images_build_and_print_meter_rows, cachesim_counters_io_and_offcpu_observe_a_command and native_reads_proc_at_exit |
| I20 | only the metered image prints the clock line | see I20 below | exits zero after checking both captured records for each of the three language pairs, equal findings and real clocks only on the twin |
| I21 | no Ryo library or test depends on the profile tools (instruments-composed-at-edge) | see I21 below | prints 0 |

```bash
# I1: verify integration membership and exercise the assembled profiler under its own build rules.
cargo metadata --offline --no-deps --format-version 1 --manifest-path tools/Cargo.toml | jq -e '
  [.workspace_members[] as $id | .packages[] | select(.id == $id) | .name] | sort ==
  (["idiomatic-sh-benchmark","idiomatic-sh-benchmark-contracts","idiomatic-sh-profile-tools",
    "idiomatic-sh-ryo-profiler"] | sort)'
cargo test --manifest-path tools/Cargo.toml -p idiomatic-sh-benchmark -p idiomatic-sh-benchmark-contracts -p idiomatic-sh-profile-tools --offline
# I2: the images' tests, reading the four images' dep-info from the target folder I14 built them in.
cargo test --offline --target-dir "$image_dir/target/vec" --manifest-path crates/ryo/benchmarks/lint_images/Cargo.toml
# I3: the three linter benches' tests.
cargo test --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-python-ruff-benchmark \
  -p idiomatic-sh-ryo-rust-clippy-benchmark -p idiomatic-sh-ryo-typescript-oxlint-benchmark --benches --tests
# I4: use the matching collector and registration on each arm. REF_TREE is a built build-139 checkout.
bash -euo pipefail <<'BENCH_COUNTS'
evidence=$(mktemp -d)
for arm in reference candidate; do
  if [ "$arm" = reference ]; then tree=$REF_TREE; runner=$REF_COLLECTOR; else tree=$PWD; runner=$NEW_COLLECTOR; fi
  (cd "$tree/crates/ryo"
   target=$(cargo metadata --offline --no-deps --format-version 1 | jq -er .target_directory)
   for pair in python/ruff typescript/oxlint rust/clippy; do
     lang=${pair%/*}; linter=${pair#*/}
     if [ "$arm" = reference ]; then pkg=$lang; prefix=languages; else pkg=idiomatic-sh-ryo-$lang; prefix=crates/languages; fi
     taskset -c 0-3 env RAYON_NUM_THREADS=4 "$runner" bench "$prefix/$pkg/benchmarks/linters/$linter"
     jq -ceS '.counts | select(type == "object" and length >= 3)' \
       "$target/benchmark/$pkg/$linter/bench/inventory/summary.json" > "$evidence/$arm-$linter"
   done)
done
for linter in ruff oxlint clippy; do cmp "$evidence/reference-$linter" "$evidence/candidate-$linter"; done
BENCH_COUNTS
# I5: run from the integration checkout with the candidate image bundle.
test -d "${TREE:?}" && test -d "${IMAGES:?}"
: "${TREE:?candidate checkout}" "${IMAGES:?candidate bundle}" "${REV:?candidate revision}"
export EVIDENCE=/workspaces/ryo-poc-evidence/next
P="$EVIDENCE/build/ports"
S="$EVIDENCE/build/one-engine/scripts"
G="$EVIDENCE/build/tm-int/scripts"
export TIP_TREE="$TREE"
export TIP_PYTHON_PACK="$TREE/crates/ryo/crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff"
ONE_PATH_IMAGES="$IMAGES" python3 "$S/three-scores.py" "gate${REV}"
bash "$C/benchmarks/price-i001.sh"
# Expect 587 equal findings, positive finishing Ir at most 413 M, and positive one-worker wall at most 0.22 s.
# I8: window-nine dispatches cold and startup replay, warm/edit/store only for the eight ordinary corpora.
bash -euo pipefail <<'BAR_WINDOW'
for r in 1 2 3; do
  bash "$EVIDENCE/build/codex/lane.sh" window bash "$EVIDENCE/build/tm-int/scripts/window-nine.sh" "gate${REV}r$r" \
    "b139=$REFERENCE_IMAGES@2a207464c,new=$IMAGES@$REV"
done
BAR_WINDOW
# I9: gate .27 only. Collect a fresh reference self-floor and record the masks in builds/27-gate.txt.
test -f "$P/gate-paths.sh"
(
  set -eu
  source "$P/gate-paths.sh"
  : "${REFERENCE_IMAGES:?}" "${PRICE_CPUS:?}"
  window() {
    bash "$P/wait-timing-window.sh" gate
    flock /workspaces/.tm-full.lock flock /workspaces/.quiet.lock taskset -c "$PRICE_CPUS" \
      python3 -IB "$G/gate-window.py" "$@"
  }
  unset GATE_WINDOW_ONLY GATE_WINDOW_PARTS GATE_WINDOW_STEPS
  floor=$(basename "$(mktemp -d)")
  window "$floor" "b139=${REFERENCE_IMAGES}@2a207464c" "self=${REFERENCE_IMAGES}@2a207464c"
  window "gate${REV}" "b139=${REFERENCE_IMAGES}@2a207464c" "new=${IMAGES}@${REV}"
  python3 -IB "$G/gate-compare.py" "gate${REV}" "$floor"
)
# I10: run after the five paired files-mode Callgrind traces in builds/26-integrate.txt.
test -f "$S/price-malloc-calls.py"
(
  failed=0
  tag=${REV:0:9}
  for p in fastapi dagster hono ripgrep root; do
    if ! split=$(PRICE_BY_CRATE=1 MECH_PROJECT="$p" python3 "$S/price-root-split.py" "$tag"); then failed=1; fi
    if ! result=$(python3 "$S/price-malloc-calls.py" "$tag" "$p"); then failed=1; fi
    printf '%s\n' "$split" "$result"
    if grep -Eq 'BREACH| OVER( |$)' <<< "$split $result"; then failed=1; fi
    if ! grep -Eq "^TOTAL b139=[1-9][0-9]* new=[1-9][0-9]* delta=" <<< "$split"; then failed=1; fi
    if ! grep -Eq "^MALLOC $p b139=[1-9][0-9]* new=[1-9][0-9]* delta=[+-][0-9.]+%$" <<< "$result"; then failed=1; fi
  done
  exit "$failed"
)
# I18: collect the build profile before any matrix joins.
if ! CAP=$(mktemp -d); then exit 1; fi
benchmark-collector build-profile --out "$CAP/build"
# I12: exercise each tool. Their startup cell is inapplicable.
for lib in benchmark benchmark_contracts profile_tools; do
  bench="$CAP/$lib"
  benchmark-collector profile "crate:$lib" --by-crate --observers all --out "$bench"
done
# I13: join each bench to its own positive samples and build evidence.
for lib in benchmark benchmark_contracts profile_tools; do
  bench="$CAP/$lib"
  python3 "$C/benchmarks/verify.py" matrix-set "$CAP/build" "$bench" "$bench" "$bench" "$lib"
done
python3 "$C/benchmarks/verify.py" plants "$CAP/build" "$CAP"
# Expect exit 0 after rejecting missing build, a missing second library, zero samples and misplaced startup.
# I14: build both groups into a fresh common image directory. Run before I2, I15 and I20.
if ! image_dir=$(mktemp -d); then exit 1; fi
bash crates/tastemaker/benchmarks/project/live/images.sh "$(git rev-parse HEAD)" "$image_dir" \
  tm vec vec_ts vec_rust vec_metered vec_ts_metered vec_rust_metered
# I15: read each actual table and require positive controls.
python3 "$C/benchmarks/verify.py" symbols "$image_dir" "${RELEASE_RYO:?absolute built release executable}" "$TREE"
# I16: the metered image's profile and its meter rows (the SDK's sdk.linter.* rows and the engine crates' points).
benchmark-collector profile image:vec_metered fastapi --by-crate --observers native --out /tmp/vec-metered && \
  python3 $C/benchmarks/verify.py meter /tmp/vec-metered
# Dedicated retained fixture; seed each process identically and measure the one-file edit on the same root.
benchmark-collector profile image:vec_metered retained-fastapi-edit --by-crate --observers all --out "$CAP/edit"
python3 "$C/benchmarks/verify.py" meter "$CAP/edit"
# Expect exit 0 and nonempty retained-edit meter output.
# I17: check actual SDK benchmark, exercising lint image and matching zero-file input.
benchmark-collector profile crate:ryo --by-crate --observers all --out "$CAP/sdk"
benchmark-collector profile image:vec fastapi --by-crate --observers all --out "$CAP/work"
benchmark-collector profile image:vec zero-file --by-crate --observers all --out "$CAP/zero"
python3 "$C/benchmarks/verify.py" matrix-set "$CAP/build" "$CAP/sdk" "$CAP/work" "$CAP/zero" ryo
# Verify query-run and its matched startup capture on the actual product child.
benchmark-collector profile crate:ryo_cli --by-crate --observers all --out "$CAP/cli-bench"
benchmark-collector profile image:ryo query-run --by-crate --observers all --out "$CAP/cli-work"
benchmark-collector profile image:ryo zero-file --by-crate --observers all --out "$CAP/cli-zero"
python3 "$C/benchmarks/verify.py" matrix-set "$CAP/build" "$CAP/cli-bench" "$CAP/cli-work" "$CAP/cli-zero" ryo_cli
# Expect exit 0, exact positive product PID samples, positive startup Ir, release ryo sizes and CLI unit seconds.
# I20: check positive findings, split records and trace on each language pair.
python3 "$C/benchmarks/verify.py" clocks "$image_dir" .
# Expect exit 0, equal nonempty findings in each pair and unchanged E722 findings under Python 3.10.
# I21: no Ryo package outside the edges and benchmarks depends on idiomatic-sh-profile-tools.
bash -euo pipefail <<'DEPENDENCIES'
packages=$(cargo metadata --manifest-path crates/ryo/Cargo.toml --offline --format-version 1 --no-deps |
  jq -er '[.packages[] | select(.manifest_path | test("/crates/edges/|/benchmarks/") | not) | .name] |
          select(length > 0) | .[]')
while read -r p; do
  tree=$(cargo tree --manifest-path crates/ryo/Cargo.toml --offline -p "$p" -e normal,dev)
  if [[ $tree == *idiomatic-sh-profile-tools* ]]; then echo "unexpected profile-tools dependency: $p"; exit 1; fi
done <<< "$packages"
echo 0
DEPENDENCIES
```

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `build-notes.md` beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| add anything that is not on the sheet; remove no contract |
| use `Option` in a public signature, a bare primitive, or any lint suppression (`#[allow]`, `#[expect]`, an allow-list entry) |
| read environment variables to locate either replay index; pass both paths explicitly |
| touch another crate, the workspace manifest or lock, `main`, CI, or the contracts |
| name an engine crate from any benchmark |
| change what a benchmark measures, a process contract's name or meaning, or a `CHECK_SESSION` key |
| rebaseline a differing receipt before the owner has seen both arms and authorized the change |
| judge a bar cell on a `*_metered` image; pass a real adapter in a plain image or the `ryo` binary |
| add a cargo feature that selects a tool or an allocator (`heap-profile`, `metered`, `bench-hooks` are gone) |
| record a failing test as known or skip it; edit a frozen spec version; drop a harness contract |
| write Tastemaker product code (the replay image's package is this work order's; the product stays pinned) |
| edit any Ryo crate, CI or a contracts page (fixes go in build-notes.md); `rm` with a glob; touch `main` |
