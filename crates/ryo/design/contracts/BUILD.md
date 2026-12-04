# Build the new Ryo tree

BEAD: ryo-fmx3.1.13.23.5            WORKTREE: /workspaces/ryo-build/integration
BRANCH: claude/ryo-tree-integration            PR BASE: claude/tm-one-path
CRATE: crates/ryo (every crate of the new tree; contracts folder C =
/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts, published at `crates/ryo/design/contracts/` on branch
`claude/ryo-contract-sheets`, draft PR #71)

This page is the brief for the whole build: what the builders and the integrator do, in order, and the rules they share.
Everything they build was scoped and agreed beforehand; builders design nothing. Each crate's own brief
(`<folder>/<crate>/brief.md`) holds that crate's specifics.

**What the build is for.** The build moves the Ryo code that exists into the agreed tree: small crates that each own
one thing behind a contract, with every dependency handed in. It has three goals:

| Goal | Held by |
|---|---|
| Keep the performance wins, and take the fastest measured way for each crate from the start | the bar-table, instruction and upgrade rows of section 2; [upgrades.md](upgrades.md) |
| Keep the benchmarks | section 3, "The benchmarks that prove the code" |
| Make later performance work quick: profile one crate, swap one part | the contracts, the injected `Instruments`, [levers.md](levers.md) |

**How a difference from build 139 is judged.** Build 139 is where the code sits and the reference for answers and
speed. Reproducing it line for line is not a goal: the new structure is the design improvement. A difference from
build 139 is a defect when it changes an answer, costs performance, or is a mechanism that no decision in the crate's
`spec.md` section 10 records ([mechanisms.md](mechanisms.md) holds the fate of each) and no section of
[upgrades.md](upgrades.md) names. Each crate is built once, with the speed upgrades `upgrades.md` gives it in from the
start; for the mechanisms it names, that page wins over the crate's other pages. A contract that the moved code cannot
do its work through is a defect in the contract; section 6 says how it is corrected.

**Paths.** Commands on this page and in every crate brief use these variables:

| Variable | Path | What lives there |
|---|---|---|
| `$C` | `/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts` (in the product tree: `crates/ryo/design/contracts`) | The contracts: every spec, brief, listing, work order and `checks/` script |
| `$S` | `/workspaces/ryo-poc-evidence/next/build/one-engine/scripts` | Instruction pricing: `price.py`, `price-root-split.py`, `price-line-run.py`, `price-malloc-calls.py`, `three-scores.py` |
| `$G` | `/workspaces/ryo-poc-evidence/next/build/tm-int/scripts` | The bar-table windows and their comparison: `window-nine.sh`, `window-warm.py`, `gate-compare.py` |
| `$P` | `/workspaces/ryo-poc-evidence/next/build/ports` | The gate: `short-check.sh`, `images.sh`, `gate-paths.conf`, `landing/landing-gate.sh` |

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5 | The whole build (epic) | open |
| ryo-fmx3.1.13.23.5.1 | Prepare the branch `claude/ryo-tree` from `2a207464c` and merge main's 5 newer commits (step 1) | open |
| ryo-fmx3.1.13.23.5.29 | Pin Tastemaker to build 139's Ryo for the whole build (step 1) | open |
| ryo-fmx3.1.13.23.5.2 | Fix the 4 tests failing at build 139 (step 2) | open |
| ryo-fmx3.1.13.23.5.3 | Build domain/measure (step 3) | open |
| ryo-fmx3.1.13.23.5.4 | Build domain/table (step 3) | open |
| ryo-fmx3.1.13.23.5.5 | Build domain/tree (step 3) | open |
| ryo-fmx3.1.13.23.5.6 | Build domain/symbols (step 3) | open |
| ryo-fmx3.1.13.23.5.7 | Build domain/relations (step 3) | open |
| ryo-fmx3.1.13.23.5.8 | Build domain/operators (step 3) | open |
| ryo-fmx3.1.13.23.5.9 | Build domain/ryoql (step 3) | open |
| ryo-fmx3.1.13.23.5.10 | Build domain/plan (step 3) | open |
| ryo-fmx3.1.13.23.5.11 | Build domain/programs (step 3) | open |
| ryo-fmx3.1.13.23.5.12 | Build application/screen (step 3) | open |
| ryo-fmx3.1.13.23.5.13 | Build application/execute (step 3) | open |
| ryo-fmx3.1.13.23.5.14 | Build application/project (step 3) | open |
| ryo-fmx3.1.13.23.5.15 | Build outbound/language (step 3) | open |
| ryo-fmx3.1.13.23.5.16 | Build outbound/store (step 3) | open |
| ryo-fmx3.1.13.23.5.17 | Build outbound/cache (step 3) | open |
| ryo-fmx3.1.13.23.5.18 | Build outbound/corpus (step 3) | open |
| ryo-fmx3.1.13.23.5.19 | Build outbound/scheduler (step 3) | open |
| ryo-fmx3.1.13.23.5.20 | Build languages (step 3) | open |
| ryo-fmx3.1.13.23.5.21 | Build inbound/lint (step 3) | open |
| ryo-fmx3.1.13.23.5.22 | Build inbound/validate (step 3) | open |
| ryo-fmx3.1.13.23.5.23 | Build edges/sdk (step 3) | open |
| ryo-fmx3.1.13.23.5.24 | Build edges/cli (step 3) | open |
| ryo-fmx3.1.13.23.5.25 | Build benchmarks (step 3) | open |
| ryo-fmx3.1.13.23.5.28 | Build outbound/profile (step 3) | open |
| ryo-fmx3.1.13.23.5.26 | Integrate the crate branches layer by layer and keep the PR stack (step 4) | open |
| ryo-fmx3.1.13.23.5.27 | The gate against build 139 (step 5) | open |
| ryo-fmx3.1.13.23.4.171.3 | This page in the brief template | open |

## 1. Inputs

| File | What it gives you |
|---|---|
| [START.md](START.md), each crate's `spec.md` | What each of the 24 crates owns, its contract, its decisions |
| `<folder>/<crate>/sheet.md`, `api.txt` | Each crate's full contract against build 139 and main, and its exact public interface |
| `<folder>/<crate>/brief.md`, `moves.tsv`, `tests.tsv` | Each crate's work order: every file moved, every test carried, the done-when commands |
| [PATTERN.md](PATTERN.md) | How every crate is written: file names, injection through `new`, no `Option`, no bare primitives, measuring |
| [REVIEW-CHECKLIST.md](REVIEW-CHECKLIST.md) | The pass/fail checklist, sections A to N (115 lines) |
| [DECISIONS.md](DECISIONS.md) | Every owner decision (191, 0 open) |
| [profiling.md](profiling.md) | Measuring: one `Instruments` trait, `InstrumentsOff` by default, real adapters in `ryo_profile` |
| `<folder>/<crate>/spec.md` section 9 | What the crate is handed through `new`, its measuring points, and build 139's flags and special cases in its code (17 in all), each replaced by an adapter |
| [tm-entries.md](tm-entries.md) | The Tastemaker rules that reach Ryo, the drafts' violations of them (all fixed), every crate's entries and the workspace lines |
| [gate-outcome.md](gate-outcome.md), [gate-nocopy.md](gate-nocopy.md) | What "no worse than build 139" means, cell by cell, with measured noise floors; the measurements still open (gate-outcome.md section 8.9: the table contract's speed, S1) |
| [upgrades.md](upgrades.md) | The seven measured speed upgrades, each in the crates that carry it: the faster code, the rows and listing lines, the target and what is not settled |
| [levers.md](levers.md) | The perf levers: those `upgrades.md` covers are in this build; the rest are perf work after the build |
| [scope-build.md](scope-build.md), [scope-review-build.json](scope-review-build.json) | This build's scope and its passed review |
| [builds/](builds/) | One launch brief per bead, with the lines the launch guard needs |

## 2. Success criteria

The build passes when every row holds.

| Criterion | Pass | Checked by | Source |
|---|---|---|---|
| Same answers | findings identical to build 139 on all 12 workloads | `$P/short-check.sh` | gate-outcome.md |
| Parity | Ruff 12,770 cases, Oxlint 2,644, Clippy 1,015: unchanged | `$S/three-scores.py` | benchmarks/spec.md |
| Every bar cell (CPU on one worker, wall on ten, peak, start-up, warm, one edit, store) | `median(new) <= median(build 139) x (1 + NF)`, both in the same quiet window, three passes each | `$G/window-nine.sh`, `$G/gate-compare.py` | gate-outcome.md "The rule", "Noise floors measured" |
| Instructions | no more than +0.2% per crate and in total against build 139 (G1) | `$S/price-line-run.py` (Callgrind), `$S/price-root-split.py` | gate-nocopy.md |
| Allocator calls | no more than +0.5% (G3) | `$S/price-malloc-calls.py` | gate-nocopy.md |
| No profiling in default builds | 0 real-tool symbols in `ryo`, `tm`, `vec`, `vec_ts`, `vec_rust` (G5); `ryo` links no `ryo_profile` (G6) | `nm` over each binary | gate-nocopy.md |
| Every crate | its brief's BUILDER and INTEGRATOR halves pass; its checklist A to N all PASS | each crate's brief.md | REVIEW-CHECKLIST.md |
| Tastemaker | its test suite passes on build 139's Ryo throughout | the Tastemaker workspace tests (step 4) | this page |
| Speed upgrades | each upgrade in `upgrades.md` has landed with its measured effect on its target line and cells, or the page records the measured reason it could not; the Tastemaker check's 7.3% instruction gain over the pre-join control is kept | `$S/price-line-run.py`, `$S/price-root-split.py`, `$G/gate-compare.py` | upgrades.md sections 1-8 |

Build 139's figures, for orientation only (the gate always re-measures build 139 beside the new tree, one worker on CPU
4,
ten workers on CPUs 0-9; the full table, with hono, vite, ripgrep, clap and the Tastemaker replay, is in gate-outcome.md
"Summary per bench"):

| Bench | CPU, 1 worker | Wall, 10 workers | Peak heap MB | Warm ms | One edit ms | Start-up ms | CPU noise floor |
|---|---|---|---|---|---|---|---|
| dagster | 18.167 s | 4.385 s | 419.3 | 225.2 | 5,384 | 299.1 | 0.75% |
| Django | 8.195 s | 1.899 s | 386.1 | 85.8 | 2,313 | 298.0 | 1.30% |
| pandas | 10.260 s | 2.142 s | 361.3 | 77.5 | 2,525 | 297.8 | 1.85% |
| fastapi | 1.990 s | 0.807 s | 240.0 | 33.9 | 836 | 298.5 | 1.67% |

## 3. Steps

1. PREPARE THE BRANCH (ryo-fmx3.1.13.23.5.1 with .29; brief `builds/1-prep-branch.txt`)
   1. Cut `claude/ryo-tree` from `2a207464c`, then merge main's 5 newer commits (`git log 2a207464c..main`).
   2. Pin Tastemaker to build 139's Ryo: Tastemaker runs on the old Ryo until the new one passes its gate ("until new is
      done"). In `crates/tastemaker/Cargo.toml`, each line of the `[patch.crates-io]` table (lines 249-262) becomes
      `{ git = "https://github.com/idiomatic-sh/idiomatic", rev = "2a207464cebad3f30235abc5c9276de4bc6a1e9e" }`.
      Re-resolve `crates/tastemaker/Cargo.lock` for that source only. Branch `claude/keep/build-139` keeps this commit
      fetchable after the perf branch is squashed.
   3. Copy the Tastemaker assets: `$C/tm-assets/tastemaker/` into `tastemaker/`, and `$C/tm-assets/crates/ryo/tastemaker/`
      into `crates/ryo/tastemaker/`. New version folders only; a frozen version is never edited.
   4. Land the rewritten `crates/ryo/tastemaker.toml` (tm-entries.md sections 1-3, 9, 10) and re-resolve its lock, so
      every builder's branch has its crate's Tastemaker entries. No crate builder edits either file. Their two rows, in
      moves.tsv form (`checks/coverage.py` reads them here):

      ```tsv
      2a207464c	crates/ryo/tastemaker.toml		crates/ryo/tastemaker.toml	rewritten	the product's Tastemaker entries, rewritten to tm-entries.md (every crate's lines, the re-points of its section 3)
      2a207464c	crates/ryo/tastemaker.lock		crates/ryo/tastemaker.lock	rewritten	re-resolved by tm for the new definition versions (tm-entries.md section 4)
      ```

   5. Enforce the contract docs' prose in CI:
      1. Add Vale to the repository's tools: `"vale": {"package": "vale", "version": "3.28.1.0"}` in `TOOLS` of
         `tools/install.py`.
      2. Add markdownlint: `"markdownlint-cli2": "0.24.1"` in `NODE_TOOLS` of `tools/install.py`.
      3. Copy `$C/.vale.ini` into `crates/ryo/design/contracts/` (it travels with the contracts folder, as does its own
         `asymptote.toml`); its rules are the repository's `.vale/styles/Idiomatic/`, which the root `.vale.ini` runs over
         every Markdown file.
      4. Add an Asymptote tool to the lint group of `crates/ryo/asymptote.toml` that runs
         `asymptote check --root design/contracts --groups docs,contracts`, so CI runs Vale, markdownlint, the template
         check and the contract checks.
2. FIX BUILD 139'S FAILING TESTS (ryo-fmx3.1.13.23.5.2; brief `builds/2-prep-tests.txt`)

   | Test | Where |
   |---|---|
   | `measure_corpus` | the benchmark harness |
   | `engine_test::succeeds`, `schemas_test::succeeds` | the Ruff bench |
   | `a_fresh_language_compiles_and_lacks_no_part` | `crates/tastemaker/cli/tests/replay/scaffold.rs:135` |

   The scaffold test copies the live `crates/ryo` (line 143) and builds a generated language in it (lines 189-204),
   which fails once the new tree replaces `crates/ryo`. It copies build 139's tree instead: `git archive 2a207464c
   crates/ryo`,
   unpacked after `copy_locks` so build 139's lock wins.
3. BUILD EVERY CRATE (beads .3 to .25 and .28; 24 builders, five at a time)

   1. A builder has its crate's `brief.md`, `moves.tsv`, `tests.tsv` and `api.txt`, and the sections of
      [upgrades.md](upgrades.md) its brief names, and nothing else; `sheet.md` explains them. The upgrades are built in
      the crate from its first step, as part of its work order: there is no separate step for them after integration.
   2. It works in worktree `/workspaces/ryo-build/<crate>`, on branch `claude/ryo-tree-<crate>` cut from
      `claude/ryo-tree`
      after steps 1 and 2.
   3. Every other crate is a stub generated from its agreed `api.txt` (as the operators trial did):

      ```text
      git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock
      STUB_LOCK=<scratch>/Cargo.lock python3 $C/checks/stub-workspace.py $C <out>   # 32 packages
      ```

      A crate folder may hold `fit.rs`, the crate's compile probes: plain Rust that uses the listed interface the way
      the moved code must (a borrow, a lifetime, a bound, a method it calls). It may name the crate, the crates on its
      sheet's `IMPORTS:` line, `std` and the stub's external crates, nothing else; the languages folder's one `fit.rs`
      names its language through the alias `lang`. The generator writes it as the stub package's `tests/fit.rs`, so
      `cargo check -p <package> --all-targets` compiles it, and an edit to any listing that breaks it fails. A reviewer
      reads `fit.rs` as evidence: a finding a compiler can prove is proven there.

   4. The builder's crate is its own workspace root (an empty `[workspace]` table), with each Ryo dependency as an
      absolute path into `<out>`, outside crates at build 139's versions, and build 139's lock beside it, resolved
      offline. The stubs carry the `fixtures` feature (checks/stub-workspace.py:39-41); a dev-dependency on
      idiomatic-sh-ryo-measure always names `features = ["fixtures"]`. Bead .26 rewrites the manifest when
      the crate joins.
   5. Lint settings travel with the builder (section "Compiler, lints and checks" below).
   6. Builders launch in dependency order, five at a time; the next starts when one finishes. A crate launches once the
      crates it imports have launched, so lower crates finish first and bead .26 can stack and integrate them while
      upper ones are still being built. The waves come from each sheet's `IMPORTS:` line:

      | Wave | Crates (any order within the wave) | Beads | Imports already built by then |
      |---|---|---|---|
      | 1 | domain/measure, domain/table, domain/symbols | .3, .4, .6 | none |
      | 2 | domain/tree, outbound/store, outbound/cache, outbound/scheduler, outbound/profile | .5, .16, .17, .19, .28 | measure, table |
      | 3 | domain/relations, domain/operators | .7, .8 | table, tree, symbols, measure |
      | 4 | domain/ryoql, outbound/language | .9, .15 | relations, operators |
      | 5 | domain/plan, outbound/corpus, languages (nine crates) | .10, .18, .20 | ryoql, language |
      | 6 | domain/programs, inbound/validate | .11, .22 | plan |
      | 7 | application/screen | .12 | programs, language |
      | 8 | application/execute | .13 | screen, corpus |
      | 9 | application/project | .14 | execute, scheduler |
      | 10 | inbound/lint | .21 | project, cache |
      | 11 | edges/sdk | .23 | lint, validate |
      | 12 | edges/cli, benchmarks, the profiler package `tools/profiler` | .24, .25, .28 | sdk, languages, profile, cli |

      The tools list: the profiler package `idiomatic-sh-ryo-profiler` (`tools/profiler`, the binaries `ryo-profile` and
      `ryo-profile-alloc`, described on outbound/profile's pages) joins the tools' workspace `tools/Cargo.toml` beside
      `benchmark`, `benchmark_contracts` and `profile_tools`. Check all four members together after both work orders
      join. The isolated benchmark builder checks its three packages. The profiler stays outside the product workspace and
      off
      `release-plz.toml`'s crate list, so installing idiomatic-sh-ryo compiles no profiling tool crate (ledger L77).

   7. When a builder's imports are already integrated, it may rebase onto the PR stack and run its tests against the
      real crates instead of the stubs; that only adds tests it can run, it changes nothing it must pass.
   8. A builder is done when the BUILDER half of its brief's DONE WHEN passes (section 5).
4. INTEGRATE, LAYER BY LAYER (ryo-fmx3.1.13.23.5.26; brief `builds/26-integrate.txt`)

   1. Bring the crate branches into `claude/ryo-tree-integration` (cut from `claude/ryo-tree`) in wave order, by layer:
      domain; outbound and languages; application; inbound; edges; benchmarks. Nobody merges the crate PRs one by one.
   2. For each crate that comes in: swap its stub for the real crate; rewrite its manifest to the tree's form (no
      `[workspace]`, Ryo dependencies as paths inside `crates/ryo/crates/`, workspace dependencies as build 139 has
      them, features as its `moves.tsv` says); add it to the workspace members and to `crates/ryo/release-plz.toml`'s
      crate list; re-resolve `crates/ryo/Cargo.lock` offline; run its INTEGRATOR half.
   3. The workspace's own three files are this bead's alone (no crate builder edits them); in moves.tsv form
      (`checks/coverage.py` reads them here):

      ```tsv
      2a207464c	crates/ryo/Cargo.toml		crates/ryo/Cargo.toml	rewritten	the product's workspace: members the new crates' folders under crates/<layer>/ (the import directions of `checks/check-graph.py`) and `crates/languages/*/benchmarks/linters/*`, the three linter-bench packages (members at build 139, 2a207464c:crates/ryo/Cargo.toml:2; benchmarks brief 7 tests them through this workspace); the old members (core, executor, execution, execution_domain, query_language, matching, values, sdk, language, relations, cli, languages/*) go; [workspace.dependencies] as at build 139
      2a207464c	crates/ryo/Cargo.lock		crates/ryo/Cargo.lock	rewritten	regenerated offline for the new members
      2a207464c	crates/ryo/release-plz.toml		crates/ryo/release-plz.toml	rewritten	its crate list becomes the new packages
      ```

   4. When the domain layer is in, delete build 139's old crates and their workspace members:
      `crates/ryo/crates/{core, execution, execution_domain, executor, matching, query_language, values}` and the stray
      `crates/ryo/crates/engine`. `describe` is never built. The other old folders leave through their builders' `git
      mv`.
   5. Re-point `crates/tastemaker/asymptote.toml` lines 178, 187, 196 and 213 (drop `../ryo/languages`, keep
      `../ryo/crates`), and change `release.yml:232` to `crates/ryo/crates/edges/idiomatic-sh-ryo`.
   6. After each layer, the layer checks of section 5 pass before the next layer comes in.
   7. Keep the PR stack (section "Pull requests" below).
5. GATE (ryo-fmx3.1.13.23.5.27; brief `builds/27-gate.txt`)

   1. Measure on `claude/ryo-tree-integration`; change nothing. [gate-outcome.md](gate-outcome.md) exactly: findings
      identical on all 12 workloads; Ruff, Oxlint and Clippy parity unchanged; every bar-table cell no worse than build
      139
      beyond its measured noise floor (one worker on CPU 4, ten workers on CPUs 0-9, peak judged on the heap observer);
      G1 to G6, including no real profiling tool in any default binary (`ryo`, `tm`, `vec`, `vec_ts`, `vec_rust`) and
      the `ryo` binary linking no `ryo_profile` code; the Tastemaker test suite passes.
   2. The gate's Tastemaker cells come from the benchmark's replay image, which replays Tastemaker's captured calls
      through the new SDK and needs no Tastemaker product code. Their noise floor is measured against build 139 first.
      The
      product's own live cells (warm rerun, one edit, kept store) wait until Tastemaker moves onto the new SDK, after
      this gate.
   3. Open the one PR, `claude/ryo-tree-integration` into `claude/tm-one-path`, for the owner to merge.

### Pull requests: one per crate, stacked, brought together on one integration branch

Owner: "one pr for each crate"; "instead of doing a series of merges, what we'll do is bring them all into an
integration branch". Each crate brief's PR BASE line is the Base branch of its row below.

| # | PR | Bead | Head branch | Base branch |
|---|---|---|---|---|
| 0 | prep | ryo-fmx3.1.13.23.5.1, .2, .29 | `claude/ryo-tree` | `claude/tm-one-path` |
| 1 | domain/measure | ryo-fmx3.1.13.23.5.3 | `claude/ryo-tree-measure` | `claude/ryo-tree` |
| 2 | domain/table | ryo-fmx3.1.13.23.5.4 | `claude/ryo-tree-table` | `claude/ryo-tree-measure` |
| 3 | domain/symbols | ryo-fmx3.1.13.23.5.6 | `claude/ryo-tree-symbols` | `claude/ryo-tree-table` |
| 4 | domain/tree | ryo-fmx3.1.13.23.5.5 | `claude/ryo-tree-tree` | `claude/ryo-tree-symbols` |
| 5 | outbound/store | ryo-fmx3.1.13.23.5.16 | `claude/ryo-tree-store` | `claude/ryo-tree-tree` |
| 6 | outbound/cache | ryo-fmx3.1.13.23.5.17 | `claude/ryo-tree-cache` | `claude/ryo-tree-store` |
| 7 | outbound/scheduler | ryo-fmx3.1.13.23.5.19 | `claude/ryo-tree-scheduler` | `claude/ryo-tree-cache` |
| 8 | outbound/profile | ryo-fmx3.1.13.23.5.28 | `claude/ryo-tree-profile` | `claude/ryo-tree-scheduler` |
| 9 | domain/relations | ryo-fmx3.1.13.23.5.7 | `claude/ryo-tree-relations` | `claude/ryo-tree-profile` |
| 10 | domain/operators | ryo-fmx3.1.13.23.5.8 | `claude/ryo-tree-operators` | `claude/ryo-tree-relations` |
| 11 | domain/ryoql | ryo-fmx3.1.13.23.5.9 | `claude/ryo-tree-ryoql` | `claude/ryo-tree-operators` |
| 12 | outbound/language | ryo-fmx3.1.13.23.5.15 | `claude/ryo-tree-language` | `claude/ryo-tree-ryoql` |
| 13 | domain/plan | ryo-fmx3.1.13.23.5.10 | `claude/ryo-tree-plan` | `claude/ryo-tree-language` |
| 14 | outbound/corpus | ryo-fmx3.1.13.23.5.18 | `claude/ryo-tree-corpus` | `claude/ryo-tree-plan` |
| 15 | languages | ryo-fmx3.1.13.23.5.20 | `claude/ryo-tree-languages` | `claude/ryo-tree-corpus` |
| 16 | domain/programs | ryo-fmx3.1.13.23.5.11 | `claude/ryo-tree-programs` | `claude/ryo-tree-languages` |
| 17 | inbound/validate | ryo-fmx3.1.13.23.5.22 | `claude/ryo-tree-validate` | `claude/ryo-tree-programs` |
| 18 | application/screen | ryo-fmx3.1.13.23.5.12 | `claude/ryo-tree-screen` | `claude/ryo-tree-validate` |
| 19 | application/execute | ryo-fmx3.1.13.23.5.13 | `claude/ryo-tree-execute` | `claude/ryo-tree-screen` |
| 20 | application/project | ryo-fmx3.1.13.23.5.14 | `claude/ryo-tree-project` | `claude/ryo-tree-execute` |
| 21 | inbound/lint | ryo-fmx3.1.13.23.5.21 | `claude/ryo-tree-lint` | `claude/ryo-tree-project` |
| 22 | edges/sdk | ryo-fmx3.1.13.23.5.23 | `claude/ryo-tree-sdk` | `claude/ryo-tree-lint` |
| 23 | edges/cli | ryo-fmx3.1.13.23.5.24 | `claude/ryo-tree-cli` | `claude/ryo-tree-sdk` |
| 24 | benchmarks | ryo-fmx3.1.13.23.5.25 | `claude/ryo-tree-benchmarks` | `claude/ryo-tree-cli` |
| 25 | integration (the one PR the owner merges) | ryo-fmx3.1.13.23.5.26 | `claude/ryo-tree-integration` | `claude/tm-one-path` |

1. Builders work in parallel against stubs, each on `claude/ryo-tree-<crate>` cut from `claude/ryo-tree`.
2. When a crate is built, bead .26 rebases its branch onto the head branch of the row above and opens or updates its
   draft PR: `gh pr create --draft --base <base branch> --head claude/ryo-tree-<crate> --title "ryo tree NN/24:
   <folder>/<crate>"`,
   NN being its row number. Each PR shows one crate's change, for review.
3. Each crate PR's description gives: the crate's brief (link); its success table with what passed; its checklist result
   A to N; the PRs below and above; and the integration commit that brought it in.
4. When the gate passes, PR 25 goes to the owner, linking PRs 0 to 24; those are then closed as brought in through it.
   Agents never merge.
5. A fix found later goes onto the crate's own branch (and its PR), and bead .26 brings it into the integration branch
   again.

### The benchmarks that prove the code

The build is proved by the benchmarks we wrote, not by inspection (full list: the benchmarks spec).

| Benchmark | What it proves | Run by |
|---|---|---|
| Each crate's `benches/performance.rs` (divan; every measured method at N and 4N; an Asymptote lock per crate) | the crate alone is no slower and grows no worse than linearly | builder (compiles it), integrator (runs it) |
| Each language's provider bench | parsing and filling cost per language | integrator |
| Ruff, Oxlint and Clippy parity benches (`benchmark-collector bench ...`, 16,888 cases) | every rule gives the same answers as the reference linter | integrator, gate |
| 12-workload findings (`short-check.sh`) | the whole engine gives build 139's findings | integrator after each layer, gate |
| Bar-table windows (`window-nine.sh`: quiet-nine, startup-nine, window-warm, keeper-live) | CPU, wall, peak, start-up, warm and one edit against build 139 | gate |
| Instruction counts by crate (`price-line-run.py`, Callgrind) | which crate a lost gain is in | integrator, gate |
| Allocation tests (`dhat`, N and 4N) | no per-row or per-cell allocation crept in | builder, integrator |
| Tastemaker replay image (`tm --tm-batch`) | the Tastemaker workload through the new SDK | gate |
| Retention bench (`edit_matrix.py`) | one-edit reruns | gate |

Each crate's `benches/performance.rs` runs on its own, driving the crate's measured methods through its own fixtures,
never through stubs, at N and 4N. Against the stubs it shows growth with input size and catches a regression between two
commits of the same crate; its Asymptote lock holds that number. It cannot show "as fast as build 139", since build 139
has no such crates: that comparison is made on the integration branch, with instruction counts split by crate
(`price-line-run.py`) and the bar-table windows against build 139's images.

### Dependency injection and no flags

| Rule | What it means for a builder |
|---|---|
| Everything a crate uses is handed in through `new` | a crate never builds its own store, scheduler, clock, cache or another crate's service; the edges (SDK, cli) compose everything once and hand it down (PATTERN.md section 7; `check-di.py`) |
| Behaviour is chosen by the adapter passed in | no cargo feature, environment variable, mode or boolean argument that picks an algorithm, or `cfg` switch; the only feature is the test-only `fixtures`. Build 139's 17 flags are gone ([spec.md section 9](spec.md section 9)): for example the cache is `cache::off()` or `cache::at(path)`, never a `Cache` enum |
| Measuring is an adapter too | every measured service takes `I: Instruments`; default builds pass `InstrumentsOff`, which compiles to nothing; `ryo-profile` and `Linter::instrumented` pass real ones from `ryo_profile` |
| Generic, never `dyn`, on hot paths | collaborators are type parameters; `dyn` only at once-per-call seams |

Each crate's brief lists its constructors, what each is handed, what it never builds itself, and the flags its code
lost.

### Compiler, lints and checks

Every check is the one CI runs, with the same settings, from the first build; a failure is fixed in the code, never
allowed away.

| Check | Command | Builder (on stubs) | Integrator (each crate in, then each layer) | Settings come from |
|---|---|---|---|---|
| Toolchain | `rustup show` reads `rust-toolchain.toml` | 1.100.0, as build 139 | same | `rust-toolchain.toml` (MSRV 1.97, cargo-msrv at the gate) |
| Format | `cargo fmt --all -- --check` | its crate | the workspace | `rustfmt` defaults, as build 139 |
| Compiler | `RUSTFLAGS=-Dwarnings cargo check --all-targets --all-features --offline` | its crate | the workspace | build 139's `[workspace.lints.rust]`: `unsafe_code` forbid, `dead_code`, `unused_must_use`, `unfulfilled_lint_expectations` deny, and the rest |
| Clippy | `cargo clippy --all-targets --all-features --locked -- -D warnings` | its crate | the workspace | build 139's `[workspace.lints.clippy]`: pedantic in full; `unwrap_used`, `expect_used`, `as_conversions`, `wildcard_enum_match_arm`, `mod_module_files` deny |
| Public interface | `cargo public-api` plus `checks/listing-diff.py` | its crate | each crate | `api.txt` |
| Tests | `cargo nextest run` (or `cargo test`) behind the build lock | tests that reach no stub | full | `tests.tsv` |
| Tastemaker | `tm check --format sarif` (the pinned build 139 `tm`) | its crate's entries | `crates/ryo` | `crates/ryo/tastemaker.toml` (landed in step 1) |
| Unused dependencies | `cargo-machete` | its crate | the workspace | build 139's asymptote tool |
| Licences, bans, sources | `cargo-deny check bans licenses sources` | n/a | the workspace | build 139's `deny.toml` |
| SDK surface | `ci/scripts/checks/sdk_api.py` | n/a | when sdk is in | build 139's asymptote tool |
| Everything CI runs | `asymptote check --hook pre-commit`, then the product's groups | n/a | after each layer, and at the gate | `crates/ryo/asymptote.toml` |

**The settings travel with the builder.** A builder's crate is its own workspace root, so it would lose the workspace's
lint tables. Its harness root therefore copies build 139's `[workspace.lints.rust]` and `[workspace.lints.clippy]`
tables (`crates/ryo/Cargo.toml` at `2a207464c`, lines 80 onwards) and `rust-toolchain.toml`, and the crate's manifest
says `[lints] workspace = true`. The crate then meets exactly the lints it will meet in the tree. The stubs carry no
`[lints]` table, so the tables apply to the builder's crate only; the stubs themselves already compile with
`-D warnings` (0 errors, 0 warnings, `checks/stub-workspace.py`). Run clippy with `-p <package>` so it reports the builder's
crate.

## 4. Checklist

A crate passes only when every row holds. Each crate's brief gives that crate's pass condition and the exact command or
file that proves each line; the full wording is in [REVIEW-CHECKLIST.md](REVIEW-CHECKLIST.md). The built crate must pass
it again on the built code.

| # | Area | PASS when | FAIL when (examples) |
|---|---|---|---|
| A | Public contract | the built crate's public API equals its `api.txt` line for line; only use cases, ports and factories are public | an extra public item; a listing diff |
| B | Types in signatures | no `Option`, no bare primitive (str, integers, bool, tuples) in any public signature or field; every type defined once | `fn x(&self) -> Option<u32>` |
| C | Dependency injection | everything the crate uses is handed in through `new`; no getter hands out an injected part; edges compose | a service building its own store or clock; `check-di.py` prints a line |
| D | Pattern and layout | files named by role (`interface.rs`, `service.rs`, `types.rs`, `value.rs`), nu-hex layers, no file over 400 lines, no ignore line | a `utils.rs`; a lint `#[allow]` to pass a check |
| E | Tastemaker | every Tastemaker entry for the crate passes | `tm check` fails on the crate |
| F | Performance | instructions within +0.2% of build 139 (G1), allocator calls within +0.5% (G3), its bar cells within their noise floors, its expected improvements shown or reported OWED | a slower kernel; an allocation per row |
| G | Benchmarks | its bench runs and keeps measuring the same thing; its Asymptote lock holds | a bench deleted or measuring something else |
| H | Modularity | a change to one implementation touches only this crate | an edit that has to reach another crate's internals |
| I | Work order | every move done as `moves.tsv` says, every `tests.tsv` test passes, nothing added that is not on the sheet | a skipped row; an invented item |
| J | Proof | every quoted line of build 139 or main still matches | a stale quote |
| K | Data flow | its edges in the data-flow graph exist in the built code | a call the graph does not show |
| L | No leaks | no language name and no benchmark rule inside a Ryo crate | `if lang == "python"` |
| M | Semantic analysis | nothing in its contract blocks semantic analysis later | a signature that only fits syntax |
| N | Profiling | takes `I: Instruments` through `new` at its points; no local timing; default builds pass `InstrumentsOff`; no flags | an `Instant::now()` in engine code; a cargo feature |

Plus, for every crate: it compiles with `-D warnings`, findings are unchanged once it joins, and the Tastemaker suite
still passes.

## 5. Done when

9. DONE WHEN:

### Builder checks (each crate, in its worktree, against the stubs)

Each crate's brief lists its own builder checks (its section 5); `checks/check-workorders.py` enforces the split
between builder and integrator checks. Every test that touches a stub is listed as STUB-GAP in `build-notes.md`.

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check -p <pkg> --all-targets --offline` | exits 0 |
| B2 | the public interface equals api.txt | see B2 below | prints nothing |
| B3 | clippy passes with the workspace lints | `cargo clippy -p <pkg> --all-targets --locked -- -D warnings` | exits 0 |
| B4 | every test that touches no stub passes | `cargo test -p <pkg> --no-fail-fast` | none fail outside a stub |

```bash
# B2: list the built crate's public items and compare them with api.txt.
cargo public-api -p <pkg> -sss > /tmp/<lib>.api && python3 $C/checks/listing-diff.py <lib> /tmp/<lib>.api
```

### Prep checks (steps 1 and 2)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| P1 | main's newer commits are on the branch | `git log --oneline 2a207464c..claude/ryo-tree` | lists main's 5 commits |
| P2 | Tastemaker runs on build 139's Ryo | `cargo tree --manifest-path crates/tastemaker/Cargo.toml -i idiomatic-sh-ryo-sdk` | shows the git source at `2a207464c` |
| P3 | the copied Tastemaker assets are valid | `tm` built from the tree, then its asset validation | 220 versions hold |
| P4 | the contract docs pass their checks in CI | `asymptote check --root crates/ryo/design/contracts --groups docs,contracts` | passes; the lint group of `crates/ryo/asymptote.toml` runs it |
| P5 | build 139's failing tests pass | the four tests of step 2, run by name | all pass |
| P6 | the scaffold test no longer copies the live tree | `grep -n 'join("crates/ryo")' crates/tastemaker/cli/tests/replay/scaffold.rs` | prints nothing |

### Integrator checks (after each layer, before the next comes in)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | the joined packages compile | `RUSTFLAGS='-D warnings' cargo check -p <each joined package>` | 0 errors, 0 warnings |
| I2 | each joined crate's interface equals its api.txt | `python3 $C/checks/listing-diff.py <lib> <listing>` per joined crate | prints nothing |
| I3 | each joined crate holds its own bar | each joined crate's integrator checks (full tests, `tm check`, `cargo tree`, benches, allocation tests, symbol checks, price lines, images, profile commands) | every row passes |
| I4 | the engine still gives build 139's answers | `$P/short-check.sh` (from the first layer that can build an image) | findings on the 12 workloads identical to build 139's |
| I5 | Tastemaker on build 139's Ryo still passes | `cargo test --manifest-path crates/tastemaker/Cargo.toml --workspace` | exits 0 |
| I6 | every old crate is gone (at the end) | `git ls-files crates/ryo/crates/{core,execution,execution_domain,executor,matching,query_language,values,engine}` | prints nothing |

### Gate checks (step 5)

Every row of section 2 holds, each with the command named there. The build is not done until each upgrade in
[upgrades.md](upgrades.md) has landed with its measured effect, or that page records the measured reason it could not
(its section 8).

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `$C/<folder>/<crate>/build-notes.md`.
3. Carry on with the rest. The PM folds the fix into the contracts; builders never edit them.
4. If a lint or Tastemaker rule is itself wrong, the PM and the Tastemaker steward fix the rule (a new spec version); it
   is never worked around.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| invent a mechanism: the code that exists moves behind the contract; a mechanism build 139 does not have needs a decision in the crate's `spec.md` section 10 or a section of [upgrades.md](upgrades.md); the faster mechanisms that page names are built in from the start, and the other levers are perf work after the build ([levers.md](levers.md)) |
| add anything that is not on the sheet; remove no contract |
| use `Option` in a public signature or a bare primitive; silence a lint or check (`#[allow]`, `#[expect]`, a list of excused items, a baseline, `--cap-lints`): fix the code |
| read a clock, an environment variable or a cargo feature to change behaviour; behaviour is the adapter passed through `new` |
| build a dependency inside a crate: dependencies go in through `new`; every measured service takes `I: Instruments`, and default compositions pass `InstrumentsOff` |
| name a file other than by its role (`interface.rs`, `service.rs`, `types.rs`, `value.rs`; PATTERN.md section 2) |
| touch another crate, the workspace manifest or lock, Tastemaker product code, `main`, CI, or the contracts (a builder touches only its crate's folder, the files its `moves.tsv` names, moved with `git mv`, and its `build-notes.md`; the leak review compares each branch's changed paths with its `moves.tsv`) |
| merge a PR (the owner merges); `rm` with a glob |
