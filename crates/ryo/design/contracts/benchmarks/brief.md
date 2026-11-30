# Build benchmarks

BEAD: ryo-fmx3.1.13.23.5.25            WORKTREE: /workspaces/ryo-build/benchmarks
BRANCH: claude/ryo-tree-benchmarks            PR BASE: claude/ryo-tree-cli
CRATE: tools/benchmark (package idiomatic-sh-benchmark, library benchmark, binaries benchmark-collector and
   benchmark-collector-heap); tools/benchmark_contracts (idiomatic-sh-benchmark-contracts); tools/profile_tools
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
and they call Ryo only through the front door: the SDK and each language's `linked()`, never an engine crate. The
Tastemaker image becomes the replay image: Tastemaker's captured calls replayed as SDK `Linter::lint` calls, with no
Tastemaker product code. The images compose `InstrumentsOff` through `Linter::new`; the `*_metered` images pass
`ryo_profile::outbound::instruments::factory::on()` through `Linter::instrumented` and never stand for a bar cell. This
work order carries the whole gate's bar table.

Paths used below: C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts; $EVIDENCE =
/workspaces/ryo-poc-evidence/next (`$E` in the tables); $REFERENCE_IMAGES = /workspaces/ryo-reference-images/2a207464c
(from build/ports/gate-paths.conf); <rev> the revision under test, <images> its images (build/ports/images.sh), <tree>
its checkout. `C/checks/profiling.py` is
/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py. nf139 is the noise-floor window:
build 139's images measured against a second copy of themselves, which sets each cell's noise floor NF.

| File | What it gives you |
|---|---|
| spec.md | what the work is: the contract, the requirements, the behaviour, the decisions |
| sheet.md | the evidence: sections 5 (what a benchmark may name, (a)-(e)), 5t (Files), 7 (perf: the tool that holds each live row), 8 (the inventory of every benchmark), 10 (decisions), Reconcile and Profiling |
| moves.tsv | every file or range to move, from where, and how it changes (1,220 rows) |
| tests.tsv | every test that must pass (441 rows) |
| gate-outcome.md, gate-nocopy.md | the bar table, its floors, and the G1-G6 gate lines |
| flags-audit.md | F1, F5, F13, F16 |
| ../BUILD.md | the shared rules, the stubs (step 3), the lint settings, the PR stack |

PRECONDITION (decision 5, before any line below; not a DONE WHEN line): the gate repair batch has landed (G2, G4, G5,
G6, G7, G10, G11, G13 each with its planted failure; build 139's cells re-taken in a quiet window). The three failing
tests (`measure_corpus`, the Ruff bench's two `succeeds`) are fixed before the build (bead .2, decision 6).

Your Ryo dependency is the SDK's generated stub (BUILD.md step 3):

1. `git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock`
2. `STUB_LOCK=<scratch>/Cargo.lock python3 $C/checks/stub-workspace.py C <out>`. Stubs have no `fixtures` feature.

| Dependency kind | Crates |
|---|---|
| Ryo crates a benchmark may import | `idiomatic-sh-ryo-sdk`; the languages (`python`, `typescript`, `rust` for the images and benches; all nine for the harness's moved Ryo tests and the replay image); `idiomatic-sh-ryo-measure` (the `*_metered` images' `CountingAllocator`); `idiomatic-sh-ryo-profile` (the `*_metered` images' real adapters). Never an engine crate |
| Outside crates | build 139's, unchanged (build 139's lock), plus divan for the harness bench |

Decisions in force (spec.md section 10; DECISIONS.md 23.1 to 23.9):

| # | Decision |
|---|---|
| 1 | the replay image replays each capture as SDK `lint` calls, keeping the `--tm-batch` flags and output; byte-equal probe on build 139 first; receipts rebuilt from the SDK's findings or re-taken once, as one recorded change |
| 2 | the lint images at `crates/ryo/benchmarks/lint_images`, own workspace beside retention; the build script reads the path from one place |
| 3 | the harness holds the three `values` strings itself |
| 4 | `ProfileUseCase` and `ProfileToolsPort` restored as main had them (main's `linux` adapter, jeprof and perf, called by the three linters' `composition/profile.rs`); `profile_tools` stays the collector's `profile` library and implements no port |
| 5 | the gate repair is a precondition |
| 6 | the three failing tests are fixed before the build; one whose behaviour is gone on purpose is ruled on by name, never skipped |
| 7 | `EnginePort` carried unchanged |
| 8 | the seven phase clocks keep build 139's keys and meaning |
| 9 | the fourteen costs measurable only on built crates are measured at each crate's landing gate |

## 2. Success criteria

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | Compiles clean | exit 0, 0 warnings (the tools' SDK dependency is the SDK's stub) | `cargo check --manifest-path tools/Cargo.toml --workspace --all-targets --all-features` with `-Dwarnings` | Builder (stubs), Integrator (bead .25; bead .26) |
| S2 | Public interface | 0 internal Ryo names reached (build 139: 8); the front-door greps of section 5 print nothing | no api.txt: what a benchmark may name is sheet 5 (a)-(c) (item 3) | Builder (bead .25) |
| S3 | Every tests.tsv test passes | 412 tools/ rows by name, 5 lint-image rows, 18 linter-bench rows, 0 ignored (441 rows in all, item 5) | the tools' workspace, the lint images, the linter benches | Builder (stub-free), Integrator (bead .25; bead .26) |
| S4 | Checklist A-N | every line PASS or `n/a` with its reason | section 4 | Builder and Integrator (bead .25; bead .26) |
| S5 | Findings identical to build 139 | every workload equal to its reference | 12 workloads (`short-check.sh`, `landing-gate.sh` step 1); identity receipts byte-equal through the SDK replay (decision 1, probed on build 139 first) | Integrator (bead .26, .27) |
| S6 | Parity scores | prints `SCORES ruff 12770 of 13167 \| oxlint 2644 of 2687 \| clippy 1015 of 1015` | `three-scores.py gate<rev>` | Integrator (bead .26) |
| S7 | Linter bench summaries | the same PASS, FAIL and DEFERRED counts in its summary.json as build 139's run | `benchmark-collector bench` per linter | Integrator (bead .26) |
| S8 | G1 instructions per crate and total | no crate of at least 1% of build 139's total, and no total, more than +0.2% (gate-nocopy.md:13; measured spread 0.036-0.140%, gate-outcome.md:61) | `price-line-run.py` then `PRICE_BY_CRATE=1 price-root-split.py` on fastapi, dagster, hono, ripgrep, root | Integrator (bead .26, .27) |
| S9 | G2 peak memory | no workload worse than build 139 beyond its NF (gate-nocopy.md:14) | the heap observer's high water, `heap1`, `heap10` (bar cells below) | Integrator (gate .27) (bead .27) |
| S10 | G3 allocator calls | no workload more than build 139 +0.5% (gate-nocopy.md:15; spread ±0.0036%) | `price-malloc-calls.py <tag> <project>` | Integrator (bead .26, .27) |
| S11 | G4 test-only code | 0 `Crossings`, `CountingStore`, `CountingAllocator` (gate-nocopy.md:16) | `nm --defined-only` over tm, vec, vec_ts, vec_rust | Integrator (bead .26) |
| S12 | G5 real tools | 0 `ryo_profile`, `idiomatic_sh_ryo_profile`, `profile_tools`, `InstrumentsRunCountersAdapter`, `RecordingInstruments` (gate-nocopy.md:17); `vec_metered` more than 0 (the planted case) | `nm` over tm, vec, vec_ts, vec_rust and the release `ryo` | Integrator (bead .26) |
| S13 | G6 the `ryo` binary | links no ryo_profile code (gate-nocopy.md:18) | `nm` over target/release/ryo | Integrator (edges/cli's line) (bead .26) |
| S14 | Every bar-table cell | median(new) <= median(b139) x (1 + NF) per cell (store: + NF bytes), build 139 re-measured in the same window, three passes each in the order A B, B A, A B; the full table below | the gate window (`gate-window.py`, `gate-compare.py`), one worker on CPU 4, ten on CPUs 0-9 | Integrator (gate .27) (bead .27) |
| S15 | Replay-image (Tastemaker) cells | held to build 139's replay image by the same rule; their floors are measured first (build 139's replay image against itself, two copies, three passes each) and added to gate-outcome.md; a cell without its floor gives no verdict (gate-outcome.md:117-126) | `tm --tm-batch` over the check's captured manifests: CPU and wall at one worker, ten-worker wall, heap at one and ten workers, empty-manifest start-up | Integrator (gate .27) (bead .27) |
| S16 | Row 57, ending through `exit_process` | build 139 or better beyond NF (perf-gains row 57: -141.4 M instructions, -0.74%) | the Callgrind cell: fastapi one core instructions | Integrator (bead .26) |
| S17 | Per-step seams | n/a | none (no per-step point) | n/a |
| S18 | Expected improvements | an expected cell that does not show is OWED and a perf bead opens on its crate | none of its own (gate-outcome.md assigns none; row 42's clock goes with execute); the outcome cells it measures are K's (cache, lint), marked in the table | Integrator (gate .27) (bead .27) |

The bar table: every cell of nf139 (gate-outcome.md:279-423, `gate-compare.py floors nf139`), build 139's median (the
b139 copy), its noise floor NF (the gap of the medians, raised on a timing cell to the narrower copy's pass spread), the
pass rule, and the plan's expectation. "info" cells are printed and never fail. The 15 `check/*` rows are the Tastemaker
product's own `tm check` (pinned to build 139's Ryo): kept as the record, not cells of this gate
(gate-outcome.md:127-131). A window whose build-139 pass spread on a cell is more than twice its nf139 pass spread gives
no verdict for that cell and is re-run (`gate-compare.py` exit 2).

| cell | judged | build 139 median | NF | pass | expected with the plan | gate-outcome.md |
|---|---|---|---|---|---|---|
| django/cpu1 | yes | 8.201 s | 1.30% | <= b139 x (1 + NF) | b139 (held) | :281 |
| django/heap1 | yes | 386.06 MiB | 0.00% | <= b139 x (1 + NF) | b139 (held) | :282 |
| django/cpu10 | yes | 12.626 s | 1.91% | <= b139 x (1 + NF) | b139 (held) | :283 |
| django/wall10 | yes | 1,893.0 ms | 1.90% | <= b139 x (1 + NF) | b139 (held; row 13 is a later iteration) | :284 |
| django/heap10 | yes | 1,426.53 MiB | 1.18% | <= b139 x (1 + NF) | b139 (held) | :285 |
| django/startup_wall | yes | 300.0 ms | 2.69% | <= b139 x (1 + NF) | b139 (held) | :286 |
| django/startup_cpu | yes | 298.3 ms | 2.71% | <= b139 x (1 + NF) | b139 (held) | :287 |
| django/warm_cpu | yes | 86.0 ms | 7.20% | <= b139 x (1 + NF) | 87 ms (K), inside NF: held | :288 |
| django/warm_wall | yes | 86.3 ms | 6.67% | <= b139 x (1 + NF) | 87 ms (K), inside NF: held | :289 |
| django/edit_cpu | yes | 2,283.8 ms | 5.01% | <= b139 x (1 + NF) | 475 ms (K): outcome | :290 |
| django/edit_wall | yes | 2,317.8 ms | 6.05% | <= b139 x (1 + NF) | 475 ms (K): outcome | :291 |
| django/store | yes | 304,268,459 B | 21,172 B | <= b139 + NF bytes | 2.6 MB (K): outcome | :292 |
| django/wall1 | info | 8,206.5 ms | 1.37% | info, never fails | - | :293 |
| django/rss1 | info | 432.9 MiB | 0.07% | info, never fails | - | :294 |
| django/rss10 | info | 1,525.0 MiB | 0.46% | info, never fails | - | :295 |
| django/startup_rss | info | 179.8 MiB | 0.00% | info, never fails | - | :296 |
| pandas/cpu1 | yes | 10.321 s | 1.85% | <= b139 x (1 + NF) | b139 (held) | :297 |
| pandas/heap1 | yes | 361.28 MiB | 0.00% | <= b139 x (1 + NF) | b139 (held) | :298 |
| pandas/cpu10 | yes | 15.112 s | 1.52% | <= b139 x (1 + NF) | b139 (held) | :299 |
| pandas/wall10 | yes | 2,122.6 ms | 2.58% | <= b139 x (1 + NF) | b139 (held; row 13 is a later iteration) | :300 |
| pandas/heap10 | yes | 1,337.10 MiB | 0.07% | <= b139 x (1 + NF) | b139 (held) | :301 |
| pandas/startup_wall | yes | 303.1 ms | 3.07% | <= b139 x (1 + NF) | b139 (held) | :302 |
| pandas/startup_cpu | yes | 301.3 ms | 2.90% | <= b139 x (1 + NF) | b139 (held) | :303 |
| pandas/warm_cpu | yes | 77.8 ms | 28.32% | <= b139 x (1 + NF) | 51 ms (K): outcome | :304 |
| pandas/warm_wall | yes | 78.0 ms | 28.35% | <= b139 x (1 + NF) | 51 ms (K): outcome | :305 |
| pandas/edit_cpu | yes | 2,486.4 ms | 4.35% | <= b139 x (1 + NF) | 389 ms (K): outcome | :306 |
| pandas/edit_wall | yes | 2,521.5 ms | 9.25% | <= b139 x (1 + NF) | 389 ms (K): outcome | :307 |
| pandas/store | yes | 389,562,729 B | 257 B | <= b139 + NF bytes | 2.7 MB (K): outcome | :308 |
| pandas/wall1 | info | 10.374 s | 2.32% | info, never fails | - | :309 |
| pandas/rss1 | info | 398.3 MiB | 0.41% | info, never fails | - | :310 |
| pandas/rss10 | info | 1,484.8 MiB | 0.04% | info, never fails | - | :311 |
| pandas/startup_rss | info | 179.8 MiB | 0.00% | info, never fails | - | :312 |
| fastapi/cpu1 | yes | 1.987 s | 1.67% | <= b139 x (1 + NF) | b139 (held) | :313 |
| fastapi/heap1 | yes | 240.03 MiB | 0.00% | <= b139 x (1 + NF) | b139 (held) | :314 |
| fastapi/cpu10 | yes | 3.996 s | 1.30% | <= b139 x (1 + NF) | b139 (held) | :315 |
| fastapi/wall10 | yes | 798.0 ms | 3.95% | <= b139 x (1 + NF) | b139 (held; row 13 is a later iteration) | :316 |
| fastapi/heap10 | yes | 707.56 MiB | 0.52% | <= b139 x (1 + NF) | b139 (held) | :317 |
| fastapi/startup_wall | yes | 312.4 ms | 6.51% | <= b139 x (1 + NF) | b139 (held) | :318 |
| fastapi/startup_cpu | yes | 312.1 ms | 6.50% | <= b139 x (1 + NF) | b139 (held) | :319 |
| fastapi/warm_cpu | yes | 35.1 ms | 21.34% | <= b139 x (1 + NF) | 23 ms (K): outcome | :320 |
| fastapi/warm_wall | yes | 35.3 ms | 21.43% | <= b139 x (1 + NF) | 23 ms (K: cache, lint): outcome | :321 |
| fastapi/edit_cpu | yes | 801.6 ms | 1.35% | <= b139 x (1 + NF) | 301 ms (K): outcome | :322 |
| fastapi/edit_wall | yes | 832.2 ms | 1.77% | <= b139 x (1 + NF) | 301 ms (K): outcome | :323 |
| fastapi/store | yes | 58,810,627 B | 328 B | <= b139 + NF bytes | 0.84 MB (K): outcome | :324 |
| fastapi/wall1 | info | 1,989.1 ms | 1.82% | info, never fails | - | :325 |
| fastapi/rss1 | info | 266.7 MiB | 0.27% | info, never fails | - | :326 |
| fastapi/rss10 | info | 795.5 MiB | 0.55% | info, never fails | - | :327 |
| fastapi/startup_rss | info | 179.8 MiB | 0.00% | info, never fails | - | :328 |
| dagster/cpu1 | yes | 18.206 s | 0.75% | <= b139 x (1 + NF) | b139 (held) | :329 |
| dagster/heap1 | yes | 419.28 MiB | 0.00% | <= b139 x (1 + NF) | b139 (held) | :330 |
| dagster/cpu10 | yes | 25.586 s | 0.83% | <= b139 x (1 + NF) | b139 (held) | :331 |
| dagster/wall10 | yes | 4,377.1 ms | 1.15% | <= b139 x (1 + NF) | b139 (held; row 13 is a later iteration) | :332 |
| dagster/heap10 | yes | 1,491.11 MiB | 0.19% | <= b139 x (1 + NF) | b139 (held) | :333 |
| dagster/startup_wall | yes | 298.5 ms | 2.21% | <= b139 x (1 + NF) | b139 (held) | :334 |
| dagster/startup_cpu | yes | 298.2 ms | 2.21% | <= b139 x (1 + NF) | b139 (held) | :335 |
| dagster/warm_cpu | yes | 224.1 ms | 8.98% | <= b139 x (1 + NF) | below (K), no figure | :336 |
| dagster/warm_wall | yes | 224.3 ms | 8.98% | <= b139 x (1 + NF) | below (K), no figure | :337 |
| dagster/edit_cpu | yes | 5,386.5 ms | 3.79% | <= b139 x (1 + NF) | about 1,800 ms (K) | :338 |
| dagster/edit_wall | yes | 5,422.7 ms | 5.16% | <= b139 x (1 + NF) | about 1,800 ms (K, by Django's ratio) | :339 |
| dagster/store | yes | 576,128,730 B | 119,097 B | <= b139 + NF bytes | a few MB (K) | :340 |
| dagster/wall1 | info | 18.264 s | 0.81% | info, never fails | - | :341 |
| dagster/rss1 | info | 461.8 MiB | 0.02% | info, never fails | - | :342 |
| dagster/rss10 | info | 1,571.5 MiB | 0.17% | info, never fails | - | :343 |
| dagster/startup_rss | info | 179.8 MiB | 0.00% | info, never fails | - | :344 |
| hono/cpu1 | yes | 0.749 s | 1.55% | <= b139 x (1 + NF) | b139 (held) | :345 |
| hono/heap1 | yes | 94.20 MiB | 0.00% | <= b139 x (1 + NF) | b139 (held) | :346 |
| hono/cpu10 | yes | 1.095 s | 2.29% | <= b139 x (1 + NF) | b139 (held) | :347 |
| hono/wall10 | yes | 189.0 ms | 5.32% | <= b139 x (1 + NF) | b139 (held; row 13 is a later iteration) | :348 |
| hono/heap10 | yes | 302.70 MiB | 1.98% | <= b139 x (1 + NF) | b139 (held) | :349 |
| hono/startup_wall | yes | 27.3 ms | 3.20% | <= b139 x (1 + NF) | b139 (held) | :350 |
| hono/startup_cpu | yes | 27.2 ms | 3.11% | <= b139 x (1 + NF) | b139 (held) | :351 |
| hono/warm_cpu | yes | 6.5 ms | 12.77% | <= b139 x (1 + NF) | b139 (held) | :352 |
| hono/warm_wall | yes | 6.7 ms | 12.61% | <= b139 x (1 + NF) | b139 (held) | :353 |
| hono/edit_cpu | yes | 46.1 ms | 5.35% | <= b139 x (1 + NF) | below (K), not measured | :354 |
| hono/edit_wall | yes | 54.4 ms | 25.57% | <= b139 x (1 + NF) | below (K), not measured | :355 |
| hono/store | yes | 85,407 B | 0 B | <= b139 + NF bytes | b139 (held) | :356 |
| hono/wall1 | info | 750.1 ms | 1.40% | info, never fails | - | :357 |
| hono/rss1 | info | 179.8 MiB | 0.00% | info, never fails | - | :358 |
| hono/rss10 | info | 347.5 MiB | 1.98% | info, never fails | - | :359 |
| hono/startup_rss | info | 179.8 MiB | 0.00% | info, never fails | - | :360 |
| vite/cpu1 | yes | 1.333 s | 0.49% | <= b139 x (1 + NF) | b139 (held) | :361 |
| vite/heap1 | yes | 97.58 MiB | 0.00% | <= b139 x (1 + NF) | b139 (held) | :362 |
| vite/cpu10 | yes | 2.088 s | 9.59% | <= b139 x (1 + NF) | b139 (held) | :363 |
| vite/wall10 | yes | 341.2 ms | 10.55% | <= b139 x (1 + NF) | b139 (held; row 13 is a later iteration) | :364 |
| vite/heap10 | yes | 328.76 MiB | 1.24% | <= b139 x (1 + NF) | b139 (held) | :365 |
| vite/startup_wall | yes | 27.5 ms | 1.43% | <= b139 x (1 + NF) | b139 (held) | :366 |
| vite/startup_cpu | yes | 27.3 ms | 1.40% | <= b139 x (1 + NF) | b139 (held) | :367 |
| vite/warm_cpu | yes | 13.4 ms | 5.62% | <= b139 x (1 + NF) | b139 (held) | :368 |
| vite/warm_wall | yes | 13.6 ms | 5.67% | <= b139 x (1 + NF) | b139 (held) | :369 |
| vite/edit_cpu | yes | 60.9 ms | 1.47% | <= b139 x (1 + NF) | below (K), not measured | :370 |
| vite/edit_wall | yes | 70.9 ms | 8.94% | <= b139 x (1 + NF) | below (K), not measured | :371 |
| vite/store | yes | 298,822 B | 0 B | <= b139 + NF bytes | b139 (held) | :372 |
| vite/wall1 | info | 1,338.1 ms | 0.66% | info, never fails | - | :373 |
| vite/rss1 | info | 179.8 MiB | 0.00% | info, never fails | - | :374 |
| vite/rss10 | info | 399.7 MiB | 0.77% | info, never fails | - | :375 |
| vite/startup_rss | info | 179.8 MiB | 0.00% | info, never fails | - | :376 |
| ripgrep/cpu1 | yes | 0.394 s | 1.64% | <= b139 x (1 + NF) | b139 (held) | :377 |
| ripgrep/heap1 | yes | 95.53 MiB | 0.00% | <= b139 x (1 + NF) | b139 (held) | :378 |
| ripgrep/cpu10 | yes | 0.595 s | 0.72% | <= b139 x (1 + NF) | b139 (held) | :379 |
| ripgrep/wall10 | yes | 117.2 ms | 8.84% | <= b139 x (1 + NF) | b139 (held; row 13 is a later iteration) | :380 |
| ripgrep/heap10 | yes | 288.09 MiB | 1.50% | <= b139 x (1 + NF) | b139 (held) | :381 |
| ripgrep/startup_wall | yes | 21.8 ms | 1.65% | <= b139 x (1 + NF) | b139 (held) | :382 |
| ripgrep/startup_cpu | yes | 21.6 ms | 1.68% | <= b139 x (1 + NF) | b139 (held) | :383 |
| ripgrep/warm_cpu | yes | 4.4 ms | 10.63% | <= b139 x (1 + NF) | b139 (held) | :384 |
| ripgrep/warm_wall | yes | 4.6 ms | 10.20% | <= b139 x (1 + NF) | b139 (held) | :385 |
| ripgrep/edit_cpu | yes | 40.5 ms | 2.77% | <= b139 x (1 + NF) | below (K), not measured | :386 |
| ripgrep/edit_wall | yes | 54.6 ms | 25.49% | <= b139 x (1 + NF) | below (K), not measured | :387 |
| ripgrep/store | yes | 35,989 B | 0 B | <= b139 + NF bytes | b139 (held) | :388 |
| ripgrep/wall1 | info | 394.7 ms | 1.69% | info, never fails | - | :389 |
| ripgrep/rss1 | info | 179.8 MiB | 0.00% | info, never fails | - | :390 |
| ripgrep/rss10 | info | 303.9 MiB | 1.94% | info, never fails | - | :391 |
| ripgrep/startup_rss | info | 179.8 MiB | 0.00% | info, never fails | - | :392 |
| clap/cpu1 | yes | 0.457 s | 2.34% | <= b139 x (1 + NF) | b139 (held) | :393 |
| clap/heap1 | yes | 67.88 MiB | 0.00% | <= b139 x (1 + NF) | b139 (held) | :394 |
| clap/cpu10 | yes | 0.682 s | 2.75% | <= b139 x (1 + NF) | b139 (held) | :395 |
| clap/wall10 | yes | 124.3 ms | 16.36% | <= b139 x (1 + NF) | b139 (held; row 13 is a later iteration) | :396 |
| clap/heap10 | yes | 249.77 MiB | 0.20% | <= b139 x (1 + NF) | b139 (held) | :397 |
| clap/startup_wall | yes | 21.7 ms | 1.26% | <= b139 x (1 + NF) | b139 (held) | :398 |
| clap/startup_cpu | yes | 21.5 ms | 1.11% | <= b139 x (1 + NF) | b139 (held) | :399 |
| clap/warm_cpu | yes | 5.5 ms | 4.18% | <= b139 x (1 + NF) | b139 (held) | :400 |
| clap/warm_wall | yes | 5.6 ms | 4.33% | <= b139 x (1 + NF) | b139 (held) | :401 |
| clap/edit_cpu | yes | 46.4 ms | 2.61% | <= b139 x (1 + NF) | below (K), not measured | :402 |
| clap/edit_wall | yes | 55.4 ms | 13.63% | <= b139 x (1 + NF) | below (K), not measured | :403 |
| clap/store | yes | 50,900 B | 0 B | <= b139 + NF bytes | b139 (held) | :404 |
| clap/wall1 | info | 457.3 ms | 2.36% | info, never fails | - | :405 |
| clap/rss1 | info | 179.8 MiB | 0.00% | info, never fails | - | :406 |
| clap/rss10 | info | 288.9 MiB | 0.44% | info, never fails | - | :407 |
| clap/startup_rss | info | 179.8 MiB | 0.00% | info, never fails | - | :408 |
| check/cpu1 | record | 21.562 s | 1.11% | <= b139 x (1 + NF) | not run in this build (Tastemaker pinned) | :409 |
| check/heap1 | record | 1,053.40 MiB | 0.00% | <= b139 x (1 + NF) | not run in this build (Tastemaker pinned) | :410 |
| check/cpu10 | record | 30.636 s | 0.55% | <= b139 x (1 + NF) | not run in this build (Tastemaker pinned) | :411 |
| check/wall10 | record | 13.547 s | 0.67% | <= b139 x (1 + NF) | not run in this build (Tastemaker pinned) | :412 |
| check/heap10 | record | 1,537.80 MiB | 0.51% | <= b139 x (1 + NF) | not run in this build (Tastemaker pinned) | :413 |
| check/warm_cpu | record | 288.4 ms | 9.40% | <= b139 x (1 + NF) | not run in this build (Tastemaker pinned) | :414 |
| check/warm_wall | record | 288.6 ms | 9.37% | <= b139 x (1 + NF) | not run in this build (Tastemaker pinned) | :415 |
| check/edit_cpu | record | 15.820 s | 0.93% | <= b139 x (1 + NF) | not run in this build (Tastemaker pinned) | :416 |
| check/edit_wall | record | 15.858 s | 1.04% | <= b139 x (1 + NF) | not run in this build (Tastemaker pinned) | :417 |
| check/store | record | 2,482,937 B | 0 B | <= b139 + NF bytes | not run in this build (Tastemaker pinned) | :418 |
| check/wall1 | record | 21.592 s | 1.13% | info, never fails | not run in this build (Tastemaker pinned) | :419 |
| check/rss1 | record | 1,345.5 MiB | 0.22% | info, never fails | not run in this build (Tastemaker pinned) | :420 |
| check/rss10 | record | 1,962.8 MiB | 0.34% | info, never fails | not run in this build (Tastemaker pinned) | :421 |
| check/engine_cpu1 | record | 12.737 s | 0.49% | info, never fails | not run in this build (Tastemaker pinned) | :422 |
| check/engine_cpu10 | record | 18.701 s | 1.69% | info, never fails | not run in this build (Tastemaker pinned) | :423 |

## 3. Steps

1. CREATE THE CRATE

   Manifests:
   - `tools/Cargo.toml` (new): `resolver = "3"`, `members = ["benchmark", "benchmark_contracts", "profile_tools"]`,
     `exclude = ["lints"]`; `[workspace.package]`, `[workspace.lints]`, `[workspace.dependencies]` with exactly the
     keys the
     three manifests read. `tools/Cargo.lock` (new), resolved offline at build 139's versions.
   - `tools/benchmark/Cargo.toml`: package idiomatic-sh-benchmark, binaries `benchmark-collector` and
     `benchmark-collector-heap` (`src/bin/benchmark-collector-heap.rs`, the system allocator; F13: no `heap-profile`
     feature); depends on idiomatic-sh-benchmark-contracts, idiomatic-sh-ryo-sdk, idiomatic-sh-profile-tools (no
     `ryo_values`, decision 3); dev: the nine languages (the moved Ryo tests only), divan; keeps its own `fixtures = []`
     for its self dev-dependency; no `ryo/fixtures` (F16). `[[bench]] performance`, `harness = false`.
   - `tools/benchmark_contracts/Cargo.toml`: depends on idiomatic-sh-ryo-sdk only.
   - `tools/profile_tools/Cargo.toml`: no Ryo crate but `idiomatic-sh-ryo-measure`; the library stays free of benchmark
     types.
   - `crates/ryo/benchmarks/lint_images/Cargo.toml`: package ryo-lint-images, its own workspace, fat LTO as today;
     `idiomatic-sh-ryo-sdk` with no feature (F1: no `bench-hooks`), python, typescript, rust,
     `idiomatic-sh-ryo-measure`,
     `idiomatic-sh-ryo-profile`; six `[[bin]]`s with no `required-features`: `vec`, `vec_ts`, `vec_rust`, `vec_metered`,
     `vec_ts_metered`, `vec_rust_metered`.
   - The three linter benches' Cargo.toml: `ryo_executor` goes (request input decoded with `serde_json`); the SDK,
     benchmark and benchmark_contracts paths re-pointed.
   - `crates/tastemaker/benchmarks/project/live/Cargo.toml`: the replay image's package (own workspace): `ryo_sdk` at
     `../../../../ryo/crates/edges/idiomatic-sh-ryo-sdk` with no feature, the nine languages, no Tastemaker product
     crate;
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
   │   │   ├── lib.rs                                  # mod heap; mod report; mod attribute; pub use report::service::{compare, report, run_table};
   │   │   ├── heap.rs, report.rs, attribute.rs        # module files, each holding only its `mod service;`
   │   │   └── {heap,report,attribute}/service.rs      # the code; attribute: the by-crate rule of price-root-split.py PRICE_BY_CRATE
   │   └── benchmark/  # the harness
   │       ├── src/  # the harness's code
   │       │   ├── application/  # the harness's application services
   │       │   │   ├── {check_profile,corpus_profile,image_profile,profile_evidence,profile_images,profile_workload}.rs  # module files (D2)
   │       │   │   ├── <name>/service.rs               # each concept-named file's code, callers' paths gain `::service`
   │       │   │   ├── measurement/phases.rs           # module file of the phase clocks
   │       │   │   ├── measurement/phases/service.rs   # the seven phase clocks (decision 8)
   │       │   │   └── {profile_by_crate,build_profile}.rs + <name>/service.rs  # new: `profile --by-crate`, `build-profile`
   │       │   ├── inbound/use_cases/profile.rs + profile/  # main's ProfileUseCase, restored (decision 4): interface, types, constants, service, use_case, tests, fixtures, acceptance
   │       │   ├── outbound/profile_tools.rs + profile_tools/  # main's ProfileToolsPort, restored: interface, types, factory, fixtures, adapters/linux and tests
   │       │   └── bin/benchmark-collector-heap.rs     # the second binary with the system allocator (F13)
   │       └── tests/  # the harness's integration tests
   │           ├── validate_contract.rs                # the validate oracle, moved from the SDK
   │           ├── replay/{main,governing,manifests,rule_fixtures,scenarios}.rs  # the replay tests that read Tastemaker rules
   │           ├── fixtures/replay/{base,rules}.rs     # their support, over the SDK's types
   │           └── fixtures/replay-rules/**            # their rule data
   └── crates/ryo/  # Ryo's product folder: the images and the linter benches
       ├── benchmarks/lint_images/                     # the lint images' own workspace (decision 2)
       │   ├── Cargo.toml                              # six [[bin]]s, no required-features
       │   ├── main.rs, request.rs, allocator.rs       # the shared image code; allocator.rs picks the allocator (row 37)
       │   ├── bin/{vec,vec_ts,vec_rust}.rs            # the plain images: Linter::new, InstrumentsOff
       │   ├── bin/{vec,vec_ts,vec_rust}_metered.rs    # the measuring images: Linter::instrumented with factory::on()
       │   └── tests/{image_sources,process_contract}.rs  # the image process contracts (G2)
       └── crates/languages/idiomatic-sh-ryo-{python,rust,typescript}/benchmarks/linters/{ruff,clippy,oxlint}/  # the three linter benches at their new home
           └── composition/profile.rs                  # main's, restored (decision 4)
   ```

2. MOVE THE CODE (moves.tsv, 1,220 rows)

   Counts by kind: path-only 986, signature 164, rewritten 6, restored-main 29, new 22, left-behind 13 = 1,220. Data
   folders of rules, profiles, fragments and results are one `**` row each, every file path-only to the same relative
   place.

   | Destination | Rows | Kinds | What changes |
   |---|---|---|---|
   | tools/benchmark/src | 880 | path-only 739, signature 104, new 11, restored-main 26 | `crates/ryo/crates/benchmark/**` (2a207464c) -> `tools/benchmark/**`; signature where a file names a renamed SDK type or `ryo_values` (sheet 5e); the nine concept-named files become `<name>/service.rs` beside a module file holding only its `mod service;` (callers' paths gain `::service`); f4ae3bd802 `ProfileUseCase`, `ProfileToolsPort` and the `linux` adapter restored as main had them (decision 4); new `profile_by_crate`, `build_profile` |
   | tools/benchmark/tests | 69 | path-only 62, signature 4, rewritten 1, new 2 | the harness's tests; `validate_contract.rs` (rewritten: from 2a207464c crates/ryo/crates/sdk/tests/, `ValidateError` is validate's `Refused { error }`, the generator proves the 29 refusal rows equal in kind, message, span, origin, plus the plan-refusal and typed-check rows); the replay tests that read Tastemaker rules (cli `tests/fixtures/replay/{rules,rule_fixtures,scenarios}.rs`, `replay-rules/**`, governing.rs 1-34, manifests.rs 1-5, 12-32, 56-107, base.rs 5-6, 16-77, 172-300, tools.rs 11-32) over the SDK's types and the nine languages' `linked()`; new `tests/replay/main.rs`, `tests/fixtures/replay/base.rs` |
   | tools/benchmark (Cargo.toml, README.md, benches 5, docs 2) | 9 | signature 1, path-only 8 | manifest of item 1 (tools/install.py:102 re-pointed) |
   | tools/benchmark_contracts | 116 | path-only 105, signature 11 | renames only; manifest depends on the SDK only |
   | tools/profile_tools | 8 | signature 4, new 4 | `heap.rs`, `report.rs` become `<name>/service.rs` with module files; new `attribute.rs` + `attribute/service.rs` |
   | tools/Cargo.toml, tools/Cargo.lock | 2 | new | the tools' workspace |
   | crates/ryo/benchmarks/lint_images | 11 | signature 7, path-only 1, new 3 | renames (`languages::Language` -> `LanguageConnection`, `RelativePath` -> `FilePath`, `HostColumn` -> `HostedColumn`, `ObservationProducer` -> `ProducerSelection`, `ObservationKind` -> `CellKind`); process contract unchanged: `vec\|vec_ts\|vec_rust [--retain-findings] PACK REQUEST OUTPUT`, `HARNESS_STARTUP`; the images build `Linter::new(languages, pool, cache)` with `--retain-findings` mapped to `cache::at(root.join(".ryo_cache"))`, else `cache::off()` (F5), and write `report::check_session_line()`'s lines where build 139 called `print_measurement()` (F1); `allocator.rs` path-only (row 37); new `bin/{vec,vec_ts,vec_rust}_metered.rs` (`include!` of the plain image; `main` builds over `Linter::instrumented(.., cache, ryo_profile::outbound::instruments::factory::on(), report::check_session_line())`, writes the report and the adapter's `lines()` after the run; never a bar cell); `executor/tests/image_sources.rs` -> `tests/image_sources.rs` |
   | crates/ryo/benchmarks/retention | 1 | signature | `edit_matrix.py` reads `findings.bin` |
   | languages/python/benchmarks (linters 44, patches 3) | 47 | path-only 29, signature 17, restored-main 1 | Ruff bench at its new home; manifests and code with `ryo_executor` or renames: signature; f4ae3bd802 `composition/profile.rs` restored (decision 4) |
   | languages/rust/benchmarks (linters 22, patches 2) | 24 | path-only 16, signature 7, restored-main 1 | Clippy bench, as Ruff |
   | languages/typescript/benchmarks (linters 22, patches 2) | 24 | path-only 17, signature 6, restored-main 1 | Oxlint bench, as Ruff |
   | crates/tastemaker/benchmarks/project/live | 8 | rewritten 4, signature 2, path-only 2 | the replay image (decision 1): `capture.rs` replays each capture as SDK `Linter::lint` calls in the captured rounds over `Linter::instrumented(languages, WorkerPool::from(Workers(n)), cache, InstrumentsOff::new(), report)`, the byte form rebuilt from `ryo::linter::Finding`; `tm_main.rs` keeps `--mixed`, `--tm-batch [--workers N]`, `--tm-batch-retained` with flags and outputs unchanged, no fall-through to the product; `Cargo.toml`, `Cargo.lock` as item 1; `lib.rs:9-20` links each language with `InstrumentsOff::new()`; `images.sh` lines 25 (`vec=$src/crates/ryo/benchmarks/lint_images`, decision 2: the one variable) and 16-17 (the program list admits the three metered images); `tm.rs`, `allocator.rs` path-only |
   | crates/ryo/asymptote.toml, .asymptote/operations | 2 | rewritten 1, path-only 1 | run templates re-pointed to `crates/languages/idiomatic-sh-ryo-{lang}/benchmarks`, so `{lang}` still captures the language and the lock keys survive; three operations pointing at deleted tests re-pointed, never deleted |
   | crates/ryo/tastemaker/{rules 2, specs 4} | 6 | path-only | none |

   LEFT BEHIND (13 rows):

   | Source | Why |
   |---|---|
   | crates/ryo/crates/engine/benches/lint_image/Cargo.lock | a stray lock; the lint images keep their own |
   | crates/ryo/crates/executor/src/finish/json_input.rs, request_input.rs | decoded with serde in the linter benches, as on main; the replay image owns serde structs of the capture format |
   | crates/ryo/crates/executor/src/finish/json_output.rs | `write_finding`'s byte form is rebuilt by the replay image from `ryo::linter::Finding` |
   | crates/ryo/crates/values/src/domain/table_words{.rs,/constants,/errors,/service,/types}.rs | read only by the harness's local engine writer, which drops values (decision 3) |
   | crates/ryo/distribution/benches/{bench,instrument,measure,resources}.rs | the owner removed the distribution bench on main (cli spec 0.13.0) |

   Also not this work order's: the python and go provider benches (languages work order); core/benches corpus and
   scheduler (their crates). Nothing of the replay image is left behind: the Tastemaker product itself stays on build
   139's Ryo, pinned by bead .1.

3. MATCH THE INTERFACE (no api.txt)

   What a benchmark may name in Ryo (sheet 5 (a)-(c)); internal Ryo names reached: build 139 8, draft 0:

   | Group | What |
   |---|---|
   | the SDK | `Linter::new(languages, pool, cache)`, `Linter::instrumented(languages, pool, cache, instruments, report)` (the `*_metered` images and the replay image only), `Linter::lint`, the request and report types, `Languages`, `WorkerPool::over`, `From<Workers>`, `cache::{off, at}`, `report::{off, check_session_line}`, `query::validate`, `RyoQlQuery`, the catalog types, `ryo::linter::{LanguageConnection, SourcePath, PrimaryFileRole}` (pick 10) |
   | each language | `linked()` / `linked_with_settings(..)`, unchanged |
   | process contracts, unchanged in name and meaning | `vec\|vec_ts\|vec_rust [--retain-findings] PACK REQUEST OUTPUT` (findings JSONL; price.py, quiet-nine.py, window-warm.py); `tm check --format sarif` (keeper-live.py); `tm --tm-batch MANIFEST OUT [--workers N]`, `--mixed PACK REQUEST OUT` (full.py, switch-reference.py, startup-nine.py, check_scope.py); `tm --tm-batch-retained ROOT MANIFEST OUT` (store_matrix.py only); stderr `CHECK_SESSION live` count keys and, in a measuring image, the `CHECK_SESSION clocks` line with the seven phase clocks `prep read_parse first second project assembly admission` under build 139's names (full.py:43-44, profile_evidence.rs, measure.py; decision 8); `HARNESS_STARTUP`, `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS`; tracing target `ryo::node_counters`, event `run`, fields `runs`, `nodes` (profile_evidence.rs, writer.rs) |
   | no longer named | `ryo_executor::request_input` (-> `serde_json::from_slice`), `ryo_executor::check_session::{replay, linked::Linked}` (-> decision 1), `ryo_values` constants (-> the harness's own literals, decision 3) |

   The harness keeps its own surface (37 public traits at the tip, 39 with `ProfileUseCase` and `ProfileToolsPort`
   restored); `EnginePort` is carried unchanged with its implementors (decision 7).

4. WIRE ITS DEPENDENCIES

   a) What the benchmarks compose

   | Entry | What it is handed | Who calls it |
   |---|---|---|
   | each plain image's `main` (`vec`, `vec_ts`, `vec_rust`) | `Linter::new(languages, WorkerPool::from(Workers(n)), cache::off() or cache::at(root.join(".ryo_cache")))`; `Jemalloc` global allocator | the gate scripts (quiet-nine, startup-nine, window-warm, price.py) |
   | each `*_metered` image's `main` | `Linter::instrumented(.., cache, ryo_profile::outbound::instruments::factory::on(), report::check_session_line())`; `ryo_measure`'s `CountingAllocator` over `Jemalloc` | `benchmark-collector profile image:<name>` |
   | the replay image (`tm`) | `Linter::instrumented(languages, WorkerPool::from(Workers(n)), cache, InstrumentsOff::new(), report)` per capture round | the gate's Tastemaker cells, full.py |
   | the harness's local engine adapter | `Linter::new(..)`; `node_counters_event()` report adapter for the `ryo::node_counters` event (F3) | the linter benches |
   | the harness's `SchedulerPort` (a thread per task) | its own, unchanged | the linter benches' composition |

   b) What a benchmark must never name or build: an engine crate (no manifest lists one), a cargo feature that selects a
   tool, a real tool in a plain image's `main` or in the `ryo` binary, a non-Off adapter in a gate image.

   c) No config flags. Build 139's flags here and what replaced them (flags-audit.md):

   | Flag at build 139 | Replaced by |
   |---|---|
   | F1 the lint images' `bench-hooks` feature and `sdk::print_measurement()` | the `report::check_session_line()` adapter; its `write(&mut stderr)` where build 139 called `print_measurement()` |
   | F5 `Cache::{None, At}` in the images | `cache::off()`, `cache::at(root.join(".ryo_cache"))` for `--retain-findings` |
   | F13 the collector's `heap-profile` cargo feature (lib.rs:11, :17; `--features benchmark/heap-profile`) | a second binary, `benchmark-collector-heap` (system allocator); the cargo adapter builds it by `--bin` |
   | F16 the harness's `fixtures = ["ryo/fixtures"]` and the SDK dev-dependency's `fixtures` | gone; the harness keeps its own `fixtures = []` |
   | the lint images' `metered` feature (`required-features`) | the `*_metered` images are their own `[[bin]]`s, no feature |
   | `RYO_INSTRUMENTS` | gone: `vec_metered` passes `InstrumentsOnAdapter` |

   Kept (Tastemaker's work order, not here): the replay image's `--tm-batch-retained` flag; the capture decoder's
   `TM_CORPUS_INVENTORIES`/`TM_CORPUS_PROJECTS` reads.

5. WRITE THE TESTS (tests.tsv, 441 rows)

   All rows: carried 333, restated 94, new 14 = 441. By place: tools/ 412 (tools/benchmark/src 352,
   tools/benchmark/tests 25, tools/benchmark_contracts 32, tools/profile_tools 3); lint_images 5; linter benches 18
   (Ruff 10, Clippy 4, Oxlint 4); the replay image's byte-equal probe 1; the evidence repository's planted gate failures
   4; Tastemaker 1. The 294 frozen Tastemaker cases stay with Tastemaker.

   | What it proves | Where | Tests |
   |---|---|---|
   | the harness (291 tests and 48 scenario outlines, carried; restated where a rename touches them; measure_corpus included) | tools/benchmark/src (352: carried 285, restated 65, new 2) | tests.tsv rows; new: bar_cells_run_build_139s_command_lines, clocks_read_per_file_and_phase_only (F3) |
   | the harness contracts | tools/benchmark_contracts/src (32: carried 27, restated 5) | tests.tsv rows |
   | the moved Ryo tests (validate oracle, the replay tests that read Tastemaker rules: 18 scenarios and four more) | tools/benchmark/tests (25: carried 19, restated 6) | query_validate_answers_the_contract_the_oracle_records, a_kind_no_linked_language_has_is_refused_where_the_comparison_is_written, the replay suite's 22 |
   | the profile tools | tools/profile_tools (3) | instruction_totals_keep_the_completed_build (carried), by_crate_lists_every_crate (new), metered_images_build_and_print_meter_rows (new) |
   | the image process contracts (G2) | crates/ryo/benchmarks/lint_images (5: restated 2, new 3) | image_sources and the restated row; new: vec_prints_every_check_session_key, vec_emits_node_counters, vec_exits_through_exit_process_with_its_outputs_complete (row 57) |
   | the linter benches (both Ruff `succeeds` included, fixed before the build) | ruff (10: restated 8, carried 1, new 1), clippy (4), oxlint (4) | tests.tsv rows; new: ruff_observation_and_rejected_syntax_consumer_cases (the lost Ruff cases) |
   | the replay probe (decision 1) | crates/tastemaker/benchmarks/project/live | tm_batch_replay_is_byte_equal_through_the_sdk (on build 139 first) |
   | planted gate failures (evidence repository, gate repair) | build/ports/gate-plants | gate_G2_planted_failure, gate_G4_planted_failure, gate_G5_planted_failure, gate_G13_planted_failure |
   | the allowlist entries | Tastemaker (pre-commit) | internal-package-allowlist on every benchmark manifest |

6. PROFILE
   MAY IMPORT: idiomatic-sh-ryo-measure (tools/profile_tools; lint_images); idiomatic-sh-ryo-profile (lint_images);
      tools/benchmark: idiomatic-sh-benchmark-contracts, idiomatic-sh-ryo-sdk, idiomatic-sh-profile-tools; dev: the nine
      languages (the moved Ryo tests only). tools/benchmark_contracts: idiomatic-sh-ryo-sdk. lint_images:
      idiomatic-sh-ryo-sdk, python, typescript, rust. The linter benches: the SDK, their language, benchmark,
      benchmark_contracts. Never ryo_executor or any engine crate
   TAKES INSTRUMENTS: none of its own services (a tool); the plain images and the replay image compose `InstrumentsOff`
      through the SDK; the `*_metered` images pass `ryo_profile::outbound::instruments::factory::on()` through
      `Linter::instrumented` in their `main`
   POINTS: none (no point of its own; see TAKES INSTRUMENTS)
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own);
      measured out of process by crate
      one instruction, sample, heap site or allocator call attributed to a crate: none: per-element
   SWAPPABLE PARTS: which adapter an image passes -> each image is its own `[[bin]]` whose `main` passes it, no feature:
      `vec`, `vec_ts`, `vec_rust` call `Linter::new` (`InstrumentsOff`), `*_metered` call
      `Linter::instrumented(.., ryo_profile::outbound::instruments::factory::on(), ..)`; the image's global allocator ->
      plain: `Jemalloc` as at build 139, `*_metered`: `ryo_measure`'s `CountingAllocator` over `Jemalloc`; the image's
      measurement print -> `report::check_session_line()`'s lines, then in `*_metered` the adapter's `lines()`, one METER
      row each; the observer set -> `Observer` gains `CacheSim`, `Counters`, `Io`, `OffCpu`, one observer per run;
      simulated cache and branch misses -> `Observer::CacheSim` (Cachegrind, P15, P16); the collector's image profile ->
      `benchmark-collector profile image:<name> <workload> --by-crate`; the start-up clock the image prints ->
      `HARNESS_STARTUP`
   READERS: full.py, the profile ratchet and the Tastemaker bench read the `CHECK_SESSION live` count keys and, in a
      measuring image, the `CHECK_SESSION clocks` line's clock keys (build 139's names and meanings), each by name
   OWNS: P1, P2, P4, P5, P13-P31 runners, P38; `--by-crate`, the observers, the `crate:` target, the Asymptote template,
      the metered images
   BENCH: benches/performance.rs (divan, harness = false) through the harness's public use cases and its `fixtures` (a
      tool, so it takes no adapter): `engine`, `evidence`, `execution`, `linter`, each at N and 4N printing ns-per-element,
      ns-per-element-4n, growth-percent
   LANDING GATE: none (no per-step point)
   DO NOT: name a real tool or a non-Off adapter from any engine crate (only tools/*, crates/ryo/benchmarks/lint_images
      and the edges); pass a `ryo_profile` adapter in a plain image's `main` or in the `ryo` binary, or add a cargo
      feature that selects one; judge a bar cell on a `*_metered` image
   DONE WHEN: (INTEGRATOR: bead .26 runs these once this crate has joined; repeated in section 5)
      cargo bench -p idiomatic-sh-benchmark --bench performance -- --sample-count 3   exits 0 and prints the three growth
         measures for each bench
      benchmark-collector profile crate:benchmark --by-crate --observers all --out /tmp/benchmark-profile   exits 0 and
         writes /tmp/benchmark-profile/by-crate.json
      python3 $C/checks/profiling.py static benchmarks && \
         python3 $C/checks/profiling.py outputs /tmp/benchmark-profile --crate benchmark   prints nothing
      bash crates/tastemaker/benchmarks/project/live/images.sh "$(git rev-parse HEAD)" \
         /workspaces/idiomatic-target/metered-images vec vec_ts vec_rust vec_metered vec_ts_metered vec_rust_metered \
         exits 0 and writes the six binaries of one cargo build with no feature
      nm --defined-only /workspaces/idiomatic-target/metered-images/vec \
         /workspaces/idiomatic-target/metered-images/vec_ts /workspaces/idiomatic-target/metered-images/vec_rust \
         target/release/ryo \
         | grep -cE -e 'Crossings|CountingStore|CountingAllocator|RecordingInstruments|profile_tools|ryo_profile' \
            -e 'InstrumentsRunCountersAdapter|InstrumentsOnAdapter' \
         prints 0 (G4, G5; the same over vec_metered prints more than 0)
      benchmark-collector profile image:vec_metered fastapi --by-crate --observers native --out /tmp/vec-metered && \
         python3 $C/checks/profiling.py outputs /tmp/vec-metered   exits 0, writes /tmp/vec-metered/meter.txt (the SDK's
         `sdk.linter.*` rows and the engine crates' points) and prints nothing
      benchmark-collector profile image:vec fastapi --by-crate \
         --observers native,samples,heap,instructions,cachesim,counters,io --out /tmp/vec-profile && \
         python3 $C/checks/profiling.py outputs /tmp/vec-profile   exits 0 and prints nothing (every library on the lint
         path in every per-crate kind)
      benchmark-collector build-profile --out /tmp/build-profile   exits 0 and writes P39-binary-bytes and P40-compile-s
         for every crate
      cargo test --manifest-path tools/Cargo.toml -p idiomatic-sh-profile-tools   passes
         instruction_totals_keep_the_completed_build, by_crate_lists_every_crate and
         metered_images_build_and_print_meter_rows
      bash -c "/workspaces/idiomatic-target/metered-images/vec_metered PACK REQUEST /tmp/vec-phases.jsonl \
         2>&1 >/dev/null \
         | grep '^CHECK_SESSION clocks' | grep -E ' prep=[0-9.]*[1-9]'"   prints one line (build 139's clock keys with
         readings), and the same run of the plain `vec` prints its `CHECK_SESSION live` line and no `CHECK_SESSION clocks`
         line
      for p in $(cargo metadata --manifest-path crates/ryo/Cargo.toml --format-version 1 --no-deps \
         | jq -r '.packages[] | select(.manifest_path | test("/crates/edges/|/benchmarks/") | not) | .name'); do \
         cargo tree --manifest-path crates/ryo/Cargo.toml -p $p -e normal,dev | grep -c idiomatic-sh-profile-tools; \
         done | sort -u   prints 0 (instruments-composed-at-edge)

7. HOLD THE PERFORMANCE

   | Perf gain it carries (perf row, what it is) | Where it lives in this work order | What it depends on |
   |---|---|---|
   | 57, each linter image ends without dropping its session (fastapi one core -141.4 M instructions, -0.74%) | `exit_process` in lint_images/main.rs (main.rs:209 at build 139), moved as is | lint's promise that every kept record is on disk before `lint` returns |
   | 37, the binary picks the allocator | `allocator.rs` in the images and the replay image, path-only | none |
   | every live row's measurement (sheet 7) | quiet-nine.py (Python, TypeScript, Rust and the check: CPU, peak, ten workers: rows 3, 5-7, 11, 24, 28, 29, 31-33, 35-39, 41-45, 54, 56; parked 13), startup-nine.py (rows 1, 6, 25, 40), window-warm.py (rows 2, 14, 52; parked 53), the `CHECK_SESSION` counters (rows 11, 12, 19, 20, 22, 49, 50, 55), price-line-run.py Callgrind (rows 8, 10, 30, 57) | the process contracts of item 3, unchanged |

   Mechanisms it must not change: the clocks are read per file and phase, never per step (row 42), at build 139's places
   and no more often; the replay's digest is computed after the timed run; M45 (the Tastemaker image replays through the
   SDK).

   How each perf criterion of section 2 is measured:

   | Criterion | Command and workload | Who |
   |---|---|---|
   | nf139 (measured) | `source $E/build/ports/gate-paths.sh; R=$REFERENCE_IMAGES@$REFERENCE_REVISION; W="bash $E/build/ports/wait-timing-window.sh gate && flock /workspaces/.tm-full.lock flock /workspaces/.quiet.lock taskset -c $PRICE_CPUS"; bash -c "$W python3 -IB $E/build/tm-int/scripts/gate-window.py nf139 b139=$R self=$R"` | done, gate-outcome.md:279-423 |
   | replay-image floors (before the gate) | the same `gate-window.py` nf139 form over build 139's replay image against itself | Integrator (gate .27) |
   | every bar cell | `bash -c "$W python3 -IB $E/build/tm-int/scripts/gate-window.py gate<rev> b139=$R new=<images>@<rev>"`, then `python3 -IB $E/build/tm-int/scripts/gate-compare.py gate<rev>` (exit 1: a cell FAILs; exit 2: no verdict, re-run the window) | Integrator (gate .27) |
   | G1, row 57 | `PRICE_COMPARE_TAG=<tag> python3 $S/price-line-run.py <rev> <images> cg fastapi dagster hono ripgrep root`, then `PRICE_BY_CRATE=1 MECH_PROJECT=<project> python3 $S/price-root-split.py <tag>` | Integrator |
   | G3 | `python3 $S/price-malloc-calls.py <tag> <project>` | Integrator |
   | G4, G5 | the `nm` line of section 5 | Integrator |

   (`$E` = $EVIDENCE.)

   The benchmarks that prove it:

   | Benchmark | What it proves | Command | Pass | Who |
   |---|---|---|---|---|
   | the harness bench (divan) | `engine`, `evidence`, `execution`, `linter` flat from N to 4N | `cargo bench -p idiomatic-sh-benchmark --bench performance -- --sample-count 3` | exits 0, three growth measures; the `performance` lock holds | Integrator |
   | Ruff (12,770 of 13,167), Oxlint (2,644 of 2,687), Clippy (1,015 of 1,015) | parity unchanged through the SDK | `cd crates/ryo && benchmark-collector bench crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff && benchmark-collector bench crates/languages/idiomatic-sh-ryo-typescript/benchmarks/linters/oxlint && benchmark-collector bench crates/languages/idiomatic-sh-ryo-rust/benchmarks/linters/clippy`, then `three-scores.py gate<rev>` | the same PASS, FAIL, DEFERRED counts as build 139; `SCORES ruff 12770 of 13167 \| oxlint 2644 of 2687 \| clippy 1015 of 1015` | Integrator |
   | per-rule compile and case times (P38) | `bench/<lang>/<linter>` `python/verify/<rule>` `compile-ms`, `max-case-ms`, `total-ms` (Asymptote 1,742, 1,745 and 1,744 entries) through `verify_cases`, path-only | the linter benches above | the Asymptote locks hold | Integrator |
   | 12-workload findings | findings equal to build 139's on django pandas fastapi dagster cases hono vite tscases frontend ripgrep clap rustcases | `bash $EVIDENCE/build/ports/short-check.sh <rev> --images <images>` | exits 0, every step PASS | Integrator |
   | landing gate | findings, three scores, timing pairs, package tests, identity receipts through the SDK replay | `bash $EVIDENCE/build/ports/landing/landing-gate.sh HEAD <tree> <images>` | steps 1-5 PASS | Integrator |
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
   | `internal-package-allowlist` (2 lines) | tools/benchmark (values gone; gains the nine languages, the moved Ryo tests' dev-dependencies) and tools/benchmark_contracts (the SDK). |
   | new `internal-package-allowlist` lines | `crates/ryo/benchmarks/lint_images/Cargo.toml` (idiomatic-sh-ryo-sdk, -python, -typescript, -rust, -measure, -profile); `tools/profile_tools/Cargo.toml` (measure); each `crates/languages/idiomatic-sh-ryo-<lang>/benchmarks/linters/<linter>/Cargo.toml` (the SDK, its language, idiomatic-sh-benchmark, idiomatic-sh-benchmark-contracts): "no benchmark names an engine crate". |
   | `crate-profile-tools` | (idiomatic.arch/crate, package idiomatic-sh-profile-tools, library profile_tools, binary absent, distribution absent). |
   | `idiomatic.ryo/benchmark-linter@0.2.6` (0.2.5 plus main's `composition-profile` entry) | for the restored `composition/profile.rs`, written before the build. |
   | `crate-layers`, `provider-imports` | stay; `instruments-composed-at-edge` holds the plain images. |

## 4. Checklist

| Line | This crate's pass condition | How to verify | Who |
|---|---|---|---|
| A1 three public sections | n/a: no listing (sheet.md:277-278) | n/a | n/a |
| A2 use cases named like their dirs | n/a: no listing; the harness keeps its own hex surface | n/a | n/a |
| A3 ports declared by their user | n/a: no Ryo port; `EnginePort` is the harness's own (decision 7) | n/a | n/a |
| A4 implementer has everything public | n/a: no listing in the stub compile | n/a | n/a |
| A5 everything else private | n/a: no listing | n/a | n/a |
| A6 factories called only by edges | tools sit outside the tree's directions; only edges and tools compose | read the built work | Builder |
| A7 built API equals api.txt | n/a: no api.txt | n/a | n/a |
| B1 no public Option | n/a: check-plain reads listings; there is none | n/a | n/a |
| B2 no bare primitives | n/a: as B1 | n/a | n/a |
| B3 one definition per concept | `check-types.py` 0 defined twice (the folder defines no Ryo type) | `check-types.py` | Builder |
| B4 variants and fields listed | n/a: no listing | n/a | n/a |
| B5 no layout word | no benchmark names a table, column or row type (sheet.md:533) | read the file and line named | Builder |
| C1 deps injected once | n/a: no Ryo service (a tool) | n/a | n/a |
| C2 no store in a method | `check-di.py` prints nothing | `check-di.py` | Builder |
| C3 methods take what they act on | n/a: as C1 | n/a | n/a |
| C4 generic injected types | n/a: as C1 | n/a | n/a |
| C5 `dyn` once per call | n/a: as C1 | n/a | n/a |
| C6 only edges name concrete implementations | the images call only the SDK; the front-door greps of section 5 | section 5 commands | Builder |
| C7 a test through fakes | `EnginePort` fakes; the restored `ProfileToolsPort` fake and contract | read the built work | Builder |
| D1 spec matches namespace | tm-entries.md:217, :219 (`domain-libraries = []`), `crate-profile-tools` | read the file and line named | Integrator |
| D2 concept + primitive paths | `check-files.py` prints nothing for benchmarks; new rows use `<name>.rs` + `<name>/service.rs` | `check-files.py` | Builder |
| D3 one trait per concept | n/a: no domain concept | n/a | n/a |
| D4 no catch-all names | sheet 5t | read the built work | Builder |
| D5 imports per directions | `check-graph.py` 0; IMPORTS `sdk, python, typescript, rust, measure, profile` equals item 6's MAY IMPORT | `check-graph.py` | Builder |
| E1 no open violation | the tm-violations row done in tm-entries.md:212-222 | read the file and line named | Integrator |
| E2 entries exist | tm-entries.md:598-599 (lint_images allowlist with measure and profile, the tools/profile_tools allowlist) | read the file and line named | Integrator |
| E3 old-path rules re-pointed | the asymptote run templates and the allowlist paths | read the built work | Integrator |
| E4 new rules drafted | the front-door allowlists; `benchmark-linter@0.2.6` | read the built work | Integrator |
| F1 live gains name an item | row 57 (`exit_process`) | read the built work | Builder |
| F2 hot data in the store | no benchmark crosses per cell | read the built work | Builder |
| F3 allocation and crossing tests | `clocks_read_per_file_and_phase_only`, `vec_exits_through_exit_process_with_its_outputs_complete` | read the built work | Integrator |
| F4 perf section complete | section 2 and the bar table | read the built work | Builder |
| G1 benchmarks still build and measure the same | the front-door names of item 3 (sheet 5 (a)-(e), 8) | read the built work | Integrator |
| G2 stderr keys and events still produced | `vec_prints_every_check_session_key`, `vec_emits_node_counters` | read the built work | Integrator |
| H1 owns one thing | "the measurement of Ryo" | read the built work | Builder |
| H2 levers change inside one place | row 57 lives in the image alone | read the built work | Builder |
| I1 no open choice; commands | `check-workorders.py` prints nothing for benchmarks | `check-workorders.py` | Builder |
| I2 moves cover the concept | `coverage.py` 0 failures | `coverage.py` | Builder |
| I3 tests carried or explained | `tests-coverage.py` prints nothing; item 5 | `tests-coverage.py` | Builder |
| I4 commands run as written | section 5 | section 5 commands | Builder |
| I5 contracts compile together | n/a: no listing in the stub workspace | n/a | n/a |
| J1 quotes match | `check-quotes.py` 0 failures | `check-quotes.py` | Builder |
| J2 ledger complete | `check-ledger.py` 0 failures | `check-ledger.py` | Builder |
| J3 spec matches | spec.md section 9 matches item 6 | read the file and line named | Builder |
| K1 dataflow nodes | n/a: tools sit outside the tree; no benchmarks node | n/a | n/a |
| K2 `dataflow.py` passes | 0 failures | read the built work | Builder |
| K3 probe type-checks | n/a: not in the probe | n/a | n/a |
| L1 no language concept in Ryo crates | `leaks.py` 0 | `leaks.py` | Builder |
| L2 no rule concept in Ryo crates | `leaks.py` 0 (rule ids live in the packs, allowed by L4) | `leaks.py` | Builder |
| L3 relations declared by languages | `leaks.py` 0 | `leaks.py` | Builder |
| L4 packs only under tools/ and languages/*/benchmarks/ | the validate oracle and replay rules moved to tools/benchmark | read the built work | Builder |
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
| N36 micro-bench | `[[bench]] performance` through the harness's public use cases and `fixtures` | read the built work | Builder |
| N37 rule compile times | owner of P38 (`bench-verify` `compile-ms`, `max-case-ms`, `total-ms`) | read the built work | Integrator |
| N38 binary size | `build-profile` (P39) | read the built work | Integrator |
| N39 compile time | `build-profile` (P40) | read the built work | Integrator |
| N40 tool: clock | `vec_metered`'s METER clock rows (`ryo_profile`'s adapters) read by `profiling.py outputs` | `profiling.py outputs` | Integrator |
| N41 tool: allocations | as N40, allocations rows | read the built work | Integrator |
| N42 tool: counts | n/a for the point test (no point); counts rows in `vec_metered` | n/a | Integrator |
| N43 tool: trace | as N40, trace spans | read the built work | Integrator |
| N44 tool: instructions | as N40 | read the built work | Integrator |
| N45 tool: samples | as N40 | read the built work | Integrator |
| N46 tool: heap | as N40 | read the built work | Integrator |
| N47 tool: hardware | as N40, or `unsupported` | read the built work | Integrator |
| N48 tool: run counters | the gate images compose `InstrumentsOff` through `Linter::new`; build 139's clock keys only in `*_metered` (`CHECK_SESSION clocks`) | read the built work | Integrator |
| N49 the kit in every service | n/a: not an engine crate (profiling.md:388) | n/a | n/a |
| N50 typed points | n/a: POINTS none (a tool) | n/a | n/a |
| N51 no point per element | NOT MEASURED AT A POINT of item 6 | read the built work | Builder |
| N52 swappable parts injected | SWAPPABLE PARTS of item 6 (profiling-beads/23-benchmarks.md) | read the file and line named | Builder |
| N53 only edges pick tools | only tools/*, lint_images and the edges name `ryo_profile`; the `cargo tree` loop of section 5 prints 0 | section 5 commands | Integrator |
| N54 zero cost off | the six images built; the `nm` G4/G5 check with its planted failure | read the built work | Integrator |
| N55 per-step landing-gate line | n/a: no per-step point | n/a | n/a |
| N56 PROFILE item complete | item 6; `profiling.py static benchmarks` prints nothing | `profiling.py static benchmarks` | Builder |
| N57 IMPORTS name measure | n/a: every crate but measure and benchmarks (profiling.md:402) | n/a | n/a |
| N58 no withdrawn design | `profiling.py static` prints nothing | `profiling.py static` | Builder |
| N59 crate in every measure | `profiling.py outputs` over the run and crate profiles prints no MISSING line | `profiling.py outputs` | Integrator |

115 lines: 88 applicable, 27 n/a (A1-A5, A7, B1, B2, B4, C1, C3, C4, C5, D3, I5, K1, K3, N10, N22, N23, N24, N33, N34,
N49, N50, N55, N57).

## 5. Done when

9. DONE WHEN:

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the tools' workspace compiles with every warning as an error (its SDK dependency is the SDK's stub) | see B1 below | exits 0 with no warning |
| B2 | build 139's reference images are the pinned ones | `(cd /workspaces/ryo-reference-images/2a207464c && sha256sum -c SHA256SUMS)` | prints OK for tm, vec, vec_ts and vec_rust |
| B3 | every test that reaches no stub body passes | `cargo test --manifest-path tools/Cargo.toml --workspace --no-fail-fast` | none ignored; each failing test panics at a stub's `todo!()` and build-notes.md lists it as STUB-GAP |
| B4 | no benchmark names a Ryo crate but the SDK (`ryo::`), the languages, measure and profile | see B4 below | prints nothing |
| B5 | no benchmark manifest lists an engine crate | see B5 below | prints nothing |
| B6 | no feature or environment switch picks a tool | see B6 below | prints nothing |
| B7 | the PROFILE item agrees with the pages | `python3 $C/checks/profiling.py static benchmarks` | prints nothing |

```bash
# B1: the tools' workspace, every target and feature, warnings denied.
RUSTFLAGS=-Dwarnings cargo check --manifest-path tools/Cargo.toml --workspace --all-targets --all-features --offline
# B4: every ryo_* path in a benchmark is a language, the lint images, measure or profile (the SDK is ryo::).
git grep -nE '\bryo_[a-z_]+::' -- tools/benchmark tools/benchmark_contracts tools/profile_tools crates/ryo/benchmarks \
  'crates/ryo/crates/languages/*/benchmarks/linters' \
  | grep -vE '\bryo_(css|go|html|json|markdown|python|rust|toml|typescript|lint_images|measure|profile)::'
# B5: no engine crate in any benchmark manifest.
git grep -nE -e 'idiomatic-sh-ryo-(executor|values|core|execution|execution-domain|query-language|matching)"' \
  -e 'idiomatic-sh-ryo-(table|tree|symbols|relations|operators|ryoql|plan|programs|execute|project|screen)"' \
  -e 'idiomatic-sh-ryo-(cross_file|language|store|cache|corpus|scheduler|lint|validate)"' \
  -- 'tools/*/Cargo.toml' crates/ryo/benchmarks/lint_images/Cargo.toml \
  'crates/ryo/crates/languages/*/benchmarks/linters/*/Cargo.toml'
# B6: the removed switches stay removed.
git grep -nE 'heap-profile|bench-hooks|required-features|RYO_INSTRUMENTS' -- 'tools/*/Cargo.toml' tools/benchmark/src \
  crates/ryo/benchmarks/lint_images 'crates/ryo/crates/languages/*/benchmarks/linters/*/Cargo.toml'
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | every tools/ row of tests.tsv passes (412 rows: the harness, benchmark_contracts, profile_tools, the validate oracle, the replay's 22 tests) | `cargo test --manifest-path tools/Cargo.toml --workspace` | passes each by name, measure_corpus included |
| I2 | the image process contracts hold | `cargo test --manifest-path crates/ryo/benchmarks/lint_images/Cargo.toml` | passes image_sources and the three process_contract tests |
| I3 | the 18 linter-bench rows pass | see I3 below | passes each, both Ruff `succeeds` included |
| I4 | the linter bench summaries equal build 139's | see I4 below | each exits 0 with the same PASS, FAIL and DEFERRED counts in its summary.json as build 139's run |
| I5 | parity unchanged | see I5 below | prints `SCORES ruff 12770 of 13167 \| oxlint 2644 of 2687 \| clippy 1015 of 1015` |
| I6 | findings equal on the 12 workloads, identity receipts | `bash $EVIDENCE/build/ports/short-check.sh <rev> --images <images>` | exits 0 with every step PASS |
| I7 | the landing gate passes, receipts equal through the SDK replay | `bash $EVIDENCE/build/ports/landing/landing-gate.sh HEAD <tree> <images>` | steps 1-5 PASS |
| I8 | every bar cell at build 139 or better beyond its noise floor (after nf139) | see I8 below | every cell passes |
| I9 | the judged verdict per cell (gate .27) | see I9 below | exits 0 (exit 1: a cell FAILs; exit 2: no verdict, re-run the window) |
| I10 | allocator calls within +0.5% (G3) | see I10 below | prints MALLOC lines within +0.5% and no BREACH line |
| I11 | the harness bench runs at N and 4N | `cargo bench -p idiomatic-sh-benchmark --bench performance -- --sample-count 3` | exits 0 and prints the three growth measures for each bench |
| I12 | the harness appears in every per-crate measure | `benchmark-collector profile crate:benchmark --by-crate --observers all --out /tmp/benchmark-profile` | exits 0 and writes /tmp/benchmark-profile/by-crate.json |
| I13 | no per-crate measure is missing | `python3 $C/checks/profiling.py outputs /tmp/benchmark-profile --crate benchmark` | prints nothing |
| I14 | the six images build in one cargo build with no feature | see I14 below | exits 0 and writes the six binaries |
| I15 | no test-only or profile code in the judged images or `ryo` (G4, G5) | see I15 below | prints 0; the same over vec_metered prints more than 0 |
| I16 | the metered image prints its METER rows | see I16 below | exits 0, writes /tmp/vec-metered/meter.txt and prints nothing |
| I17 | every library on the lint path appears in every per-crate kind | see I17 below | exits 0 and prints nothing |
| I18 | binary sizes and compile times for every crate | `benchmark-collector build-profile --out /tmp/build-profile` | exits 0 and writes P39-binary-bytes and P40-compile-s for every crate |
| I19 | the profile tools' tests pass | `cargo test --manifest-path tools/Cargo.toml -p idiomatic-sh-profile-tools` | passes instruction_totals_keep_the_completed_build, by_crate_lists_every_crate and metered_images_build_and_print_meter_rows |
| I20 | only the metered image prints the clock line | see I20 below | prints one line, and the plain `vec` prints its `CHECK_SESSION live` line and no `CHECK_SESSION clocks` line |
| I21 | no Ryo library or test depends on the profile tools (instruments-composed-at-edge) | see I21 below | prints 0 |

```bash
# I3: the three linter benches' tests.
cargo test --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-python-ruff-benchmark \
  -p idiomatic-sh-ryo-rust-clippy-benchmark -p idiomatic-sh-ryo-typescript-oxlint-benchmark --benches --tests
# I4: each linter bench through the collector, from crates/ryo.
cd crates/ryo
benchmark-collector bench crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff
benchmark-collector bench crates/languages/idiomatic-sh-ryo-typescript/benchmarks/linters/oxlint
benchmark-collector bench crates/languages/idiomatic-sh-ryo-rust/benchmarks/linters/clippy
# I5: the three parity scores.
env ONE_PATH_IMAGES=<images> TIP_TREE=<tree> \
  TIP_PYTHON_PACK=<tree>/crates/ryo/crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff \
  python3 $S/three-scores.py gate<rev>
# I8: the nine-workload window, three passes, in a quiet window.
for r in 1 2 3; do
  bash $EVIDENCE/build/codex/lane.sh window bash $EVIDENCE/build/tm-int/scripts/window-nine.sh gate<rev>r$r \
    "b139=$REFERENCE_IMAGES@2a207464c,new=<images>@<rev>"
done
# I9: the gate window against build 139, then the per-cell verdict.
bash -c "source $EVIDENCE/build/ports/gate-paths.sh && bash $EVIDENCE/build/ports/wait-timing-window.sh gate && \
  flock /workspaces/.tm-full.lock flock /workspaces/.quiet.lock taskset -c \$PRICE_CPUS \
  python3 -IB $EVIDENCE/build/tm-int/scripts/gate-window.py gate<rev> \
  b139=\$REFERENCE_IMAGES@\$REFERENCE_REVISION new=<images>@<rev>" && \
  python3 -IB $EVIDENCE/build/tm-int/scripts/gate-compare.py gate<rev>
# I10: allocator calls on each gate workload.
for p in fastapi dagster hono ripgrep root; do
  python3 $S/price-malloc-calls.py "$(git rev-parse --short=9 HEAD)" $p || echo "BREACH $p"
done
# I14: the six images from one build.
bash crates/tastemaker/benchmarks/project/live/images.sh "$(git rev-parse HEAD)" /workspaces/idiomatic-target/metered-images \
  vec vec_ts vec_rust vec_metered vec_ts_metered vec_rust_metered
# I15: test-only and profile symbols in the judged images and the release ryo.
nm --defined-only /workspaces/idiomatic-target/metered-images/vec /workspaces/idiomatic-target/metered-images/vec_ts /workspaces/idiomatic-target/metered-images/vec_rust target/release/ryo \
  | grep -cE -e 'Crossings|CountingStore|CountingAllocator|RecordingInstruments|profile_tools|ryo_profile' \
    -e 'InstrumentsRunCountersAdapter|InstrumentsOnAdapter'
# I16: the metered image's profile and its meter rows (the SDK's sdk.linter.* rows and the engine crates' points).
benchmark-collector profile image:vec_metered fastapi --by-crate --observers native --out /tmp/vec-metered && \
  python3 $C/checks/profiling.py outputs /tmp/vec-metered
# I17: the plain image under every observer.
benchmark-collector profile image:vec fastapi --by-crate \
  --observers native,samples,heap,instructions,cachesim,counters,io --out /tmp/vec-profile && \
  python3 $C/checks/profiling.py outputs /tmp/vec-profile
# I20: the metered image prints the clock line with readings.
bash -c "/workspaces/idiomatic-target/metered-images/vec_metered PACK REQUEST /tmp/vec-phases.jsonl 2>&1 >/dev/null \
  | grep '^CHECK_SESSION clocks' | grep -E ' prep=[0-9.]*[1-9]'"
# I21: no Ryo package outside the edges and benchmarks depends on idiomatic-sh-profile-tools.
for p in $(cargo metadata --manifest-path crates/ryo/Cargo.toml --format-version 1 --no-deps \
    | jq -r '.packages[] | select(.manifest_path | test("/crates/edges/|/benchmarks/") | not) | .name'); do
  cargo tree --manifest-path crates/ryo/Cargo.toml -p $p -e normal,dev | grep -c idiomatic-sh-profile-tools
done | sort -u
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
| read a clock, an environment variable or a cargo feature to change behaviour |
| touch another crate, the workspace manifest or lock, `main`, CI, or the contracts |
| name an engine crate from any benchmark |
| change what a benchmark measures, a process contract's name or meaning, or a `CHECK_SESSION` key |
| re-pin a receipt silently (decision 1: re-taken once, as one recorded change, only if the byte form cannot match) |
| judge a bar cell on a `*_metered` image; pass a real adapter in a plain image or the `ryo` binary |
| add a cargo feature that selects a tool or an allocator (`heap-profile`, `metered`, `bench-hooks` are gone) |
| record a failing test as known or skip it; edit a frozen spec version; drop a harness contract |
| write Tastemaker product code (the replay image's package is this work order's; the product stays pinned) |
| edit any Ryo crate, CI or a contracts page (fixes go in build-notes.md); `rm` with a glob; touch `main` |
