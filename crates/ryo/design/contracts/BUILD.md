# Building the new Ryo tree

This page tells the builders and the integrator what to do, in order. Everything they build was scoped and agreed
beforehand; this page points to where each decision lives. Builders design nothing.

**Epic:** ryo-fmx3.1.13.23.5 (beads .1 to .29). **Branch:** `claude/ryo-tree`, cut from build 139 (`2a207464c`).
**Contracts folder (C):** `/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts`, published at
`crates/ryo/design/contracts/` on branch `claude/ryo-contract-sheets` (draft PR #71).

## What was scoped, and where it is

| What | Where | What it settles |
|---|---|---|
| The crates, one page each | [START.md](START.md), each crate's `summary.md` | what each of the 24 crates owns, its interface, its decisions |
| Each crate's full contract | `<folder>/<crate>/sheet.md`, `api.txt` | build 139 vs main, the drafted public interface line by line |
| Each crate's work order | `<folder>/<crate>/brief.md`, `moves.tsv`, `tests.tsv` | every file moved, every test carried, done-when commands |
| How every crate is written | [PATTERN.md](PATTERN.md) | file names, DI through `new`, no `Option`, no bare primitives, measuring |
| The pass/fail rubric | [REVIEW-CHECKLIST.md](REVIEW-CHECKLIST.md), results in [recheck/](recheck/) | sections A to N; every crate passed every line on 29 Nov |
| Every owner decision | [DECISIONS.md](DECISIONS.md), [PENDING.md](PENDING.md) | 189 decisions, 0 open, in the owner's words |
| Measuring | [profiling.md](profiling.md) | one `Instruments` trait, `InstrumentsOff` by default, real adapters in `ryo_profile` |
| Flags removed | [flags-audit.md](flags-audit.md) | 17 flags and special cases replaced by adapters passed through `new` |
| The table contract's speed | [domain/table/spike-c2-diagnosis.md](domain/table/spike-c2-diagnosis.md), `spike-c3.md` scope | cause of the C2 failure and the fix; C3's early read: about 0.17% fewer instructions than build 139 on fastapi |
| Work-order trial | [domain/operators/trial.md](domain/operators/trial.md), [trial-sweep.md](trial-sweep.md) | 24 work-order fixes found by building operators, swept across every crate |
| Tastemaker entries | [tm-entries.md](tm-entries.md) | every crate's Tastemaker rules and the workspace lines |
| The gate | [gate-outcome.md](gate-outcome.md), [gate-nocopy.md](gate-nocopy.md) | what "no worse than build 139" means, cell by cell, with measured noise floors |
| Perf work after the build | [levers.md](levers.md) | 45 levers, 37 of them inside one crate |
| This build's scope | [scope-build.md](scope-build.md), review [scope-review-build.json](scope-review-build.json) | passed review in round 3 |
| Launch briefs | [builds/](builds/) | one per bead, with the lines the launch guard needs |

## Pass/fail for every crate

Every crate passes only when every row below holds. This page holds the rules; each crate's brief holds that crate's
specifics: its numbers, its files, and the exact command or file that proves each row. The full wording of every line is in
[REVIEW-CHECKLIST.md](REVIEW-CHECKLIST.md) (129 lines); all 24 crates passed it on paper on 29 Nov
([recheck/](recheck/)), and the built crate must pass it again.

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

Plus, for every crate: compiles with `-D warnings`, findings unchanged once it joins, and the Tastemaker suite still passes.

## One brief per crate

The main page sets the order and the shared rules; each crate has its own build brief, `<folder>/<crate>/brief.md`, with:
what it is; its success criteria with its performance numbers; the steps (create the crate, move the code, match the
interface, dependency injection and no flags, tests, performance, the benchmarks that prove it, Tastemaker); its checklist
A to N with how to verify each line; and its done-when commands.

| Crate | Brief | Crate | Brief |
|---|---|---|---|
| domain/measure | [brief](domain/measure/brief.md) | outbound/store | [brief](outbound/store/brief.md) |
| outbound/profile | [brief](outbound/profile/brief.md) | outbound/cache | [brief](outbound/cache/brief.md) |
| domain/table | [brief](domain/table/brief.md) | outbound/corpus | [brief](outbound/corpus/brief.md) |
| domain/tree | [brief](domain/tree/brief.md) | outbound/scheduler | [brief](outbound/scheduler/brief.md) |
| domain/symbols | [brief](domain/symbols/brief.md) | languages (nine crates) | [brief](languages/brief.md) |
| domain/relations | [brief](domain/relations/brief.md) | application/screen | [brief](application/screen/brief.md) |
| domain/operators | [brief](domain/operators/brief.md) | application/execute | [brief](application/execute/brief.md) |
| domain/ryoql | [brief](domain/ryoql/brief.md) | application/project | [brief](application/project/brief.md) |
| domain/plan | [brief](domain/plan/brief.md) | inbound/lint | [brief](inbound/lint/brief.md) |
| domain/programs | [brief](domain/programs/brief.md) | inbound/validate | [brief](inbound/validate/brief.md) |
| outbound/language | [brief](outbound/language/brief.md) | edges/sdk | [brief](edges/sdk/brief.md) |
| benchmarks | [brief](benchmarks/brief.md) | edges/cli | [brief](edges/cli/brief.md) |

## Success: the build passes when every row holds

| Criterion | Pass | Checked by | Source |
|---|---|---|---|
| Same answers | findings identical to build 139 on all 12 workloads | `build/ports/short-check.sh` | gate-outcome.md |
| Parity | Ruff 12,770 cases, Oxlint 2,644, Clippy 1,015: unchanged | `three-scores.py` | benchmarks/summary.md |
| Every bar cell (CPU on one worker, wall on ten, peak, start-up, warm, one edit, store) | `median(new) <= median(build 139) x (1 + NF)`, both in the same quiet window, three passes each | `window-nine.sh`, `gate-compare.py` | gate-outcome.md "The rule", "Noise floors measured" |
| Instructions | no more than +0.2% per crate and in total against build 139 (G1) | `price.py`, `price-root-split.py` | gate-nocopy.md |
| Allocator calls | no more than +0.5% (G3) | `price-malloc-calls.py` | gate-nocopy.md |
| No profiling in default builds | 0 real-tool symbols in `ryo`, `tm`, `vec`, `vec_ts`, `vec_rust` (G5); `ryo` links no `ryo_profile` (G6) | `nm` over each binary | gate-nocopy.md |
| Every crate | its brief's BUILDER and INTEGRATOR halves pass; its checklist A to N all PASS | each crate's brief.md | REVIEW-CHECKLIST.md |
| Tastemaker | its test suite passes on build 139's Ryo throughout | the Tastemaker workspace tests (step 4) | this page |

Build 139's figures, for orientation only: the gate always re-measures build 139 beside the new tree (one worker on CPU 4,
ten workers on CPUs 0-9). Full table, with hono, vite, ripgrep, clap and the Tastemaker replay, in gate-outcome.md
"Summary per bench".

| Bench | CPU, 1 worker | Wall, 10 workers | Peak heap MB | Warm ms | One edit ms | Start-up ms | CPU noise floor |
|---|---|---|---|---|---|---|---|
| dagster | 18.167 s | 4.385 s | 419.3 | 225.2 | 5,384 | 299.1 | 0.75% |
| Django | 8.195 s | 1.899 s | 386.1 | 85.8 | 2,313 | 298.0 | 1.30% |
| pandas | 10.260 s | 2.142 s | 361.3 | 77.5 | 2,525 | 297.8 | 1.85% |
| fastapi | 1.990 s | 0.807 s | 240.0 | 33.9 | 836 | 298.5 | 1.67% |

## The benchmarks that prove the code

The build is proved by the benchmarks we wrote, not by inspection (full list: [benchmarks/summary.md](benchmarks/summary.md)).

| Benchmark | What it proves | Run by |
|---|---|---|
| Each crate's `benches/performance.rs` (divan; every measured method at N and 4N; an Asymptote lock per crate) | the crate alone is no slower and grows no worse than linearly | builder (compiles it), integrator (runs it) |
| Each language's provider bench | parsing and filling cost per language | integrator |
| Ruff, Oxlint and Clippy parity benches (`benchmark-collector bench ...`, 16,888 cases) | every rule gives the same answers as the reference linter | integrator, gate |
| 12-workload findings (`short-check.sh`) | the whole engine gives build 139's findings | integrator after each layer, gate |
| Bar-table windows (`window-nine.sh`: quiet-nine, startup-nine, window-warm, keeper-live) | CPU, wall, peak, start-up, warm and one edit against build 139 | gate |
| Instruction counts by crate (`price-line-run.py`, Callgrind) | which crate a lost gain is in | integrator, gate |
| Allocation tests (`CountingAllocator`, N and 4N) | no per-row or per-cell allocation crept in | builder, integrator |
| Tastemaker replay image (`tm --tm-batch`) | the Tastemaker workload through the new SDK | gate |
| Retention bench (`edit_matrix.py`) | one-edit reruns | gate |

## Dependency injection and no flags

| Rule | What it means for a builder |
|---|---|
| Everything a crate uses is handed in through `new` | a crate never builds its own store, scheduler, clock, cache or another crate's service; the edges (SDK, cli) compose everything once and hand it down (PATTERN.md section 7; `check-di.py`) |
| Behaviour is chosen by the adapter passed in | no cargo feature, environment variable, mode or boolean argument that picks an algorithm, or `cfg` switch; the only feature is the test-only `fixtures`. Build 139's 17 flags are gone ([flags-audit.md](flags-audit.md)): for example the cache is `cache::off()` or `cache::at(path)`, never a `Cache` enum |
| Measuring is an adapter too | every measured service takes `I: Instruments`; default builds pass `InstrumentsOff`, which compiles to nothing; `ryo-profile` and `Linter::instrumented` pass real ones from `ryo_profile` |
| Generic, never `dyn`, on hot paths | collaborators are type parameters; `dyn` only at once-per-call seams |

Each crate's brief lists its own constructors, what each is handed, what it must never build itself, and the flags its
code lost.

## The order

| Step | Beads | Who | Done when |
|---|---|---|---|
| 1. Prepare the branch | .1 (with .29) | one builder | the branch exists with main's 5 newer commits, Tastemaker pinned, Tastemaker entries landed |
| 2. Fix build 139's failing tests | .2 | one builder | 4 named tests pass |
| 3. Build every crate | .3 to .25, .28 | 24 builders, 5 at a time | each brief's BUILDER half passes |
| 4. Integrate, layer by layer | .26 | the integrator | each layer's checks pass; old crates deleted |
| 5. Gate | .27 | the integrator | `gate-outcome.md` holds on `claude/ryo-tree-integration`; one PR from it goes to the owner |

## Pull requests: one per crate, stacked, brought together on one integration branch

Owner, 30 Nov: "for the crates work, we want to use a github stacked PR. one pr for each crate".

| # | PR | Head branch | Base branch |
|---|---|---|---|
| 0 | prep (beads .1, .2, .29) | `claude/ryo-tree` | `claude/tm-one-path` |
| 1 | domain/measure | `claude/ryo-tree-measure` | `claude/ryo-tree` |
| 2 | outbound/profile | `claude/ryo-tree-profile` | `claude/ryo-tree-measure` |
| 3 to 24 | each next crate, in the wave order of step 3 | `claude/ryo-tree-<crate>` | the branch of the PR before it |

- **Building stays parallel.** Builders work against stubs, five at a time, each on `claude/ryo-tree-<crate>` cut from
  `claude/ryo-tree`.
- **Stacking for review.** Bead .26 keeps the stack: when a crate is built, it rebases the crate's branch onto the branch
  of the PR below and opens or updates its draft PR:
  `gh pr create --draft --base <previous branch> --head claude/ryo-tree-<crate> --title "ryo tree NN/24: <folder>/<crate>"`.
  Each PR shows one crate's change, for review.
- **One integration branch instead of a series of merges** (owner, 30 Nov: "instead of doing a series of merges, what
  we'll do is bring them all into an integration branch"). Bead .26 brings every crate branch into
  `claude/ryo-tree-integration` (cut from `claude/ryo-tree`), in wave order. As each comes in, .26 swaps that crate's stub
  for the real crate (manifest rewritten to the tree's form, crate added to the workspace members), runs its INTEGRATOR
  half, and after each layer runs the layer checks of step 4. The deletions of build 139's old crates happen on the
  integration branch when the domain layer is in. Nobody merges the crate PRs one by one.
- **Each crate PR's description** says: the crate's brief (link); its success table with what passed; its checklist result
  A to N; the PR below and above; and the integration commit that brought it in.
- **The gate and the one merge.** The gate (step 5) runs on `claude/ryo-tree-integration`. When it passes, one PR,
  `claude/ryo-tree-integration` into `claude/tm-one-path`, goes to the owner to merge, linking all 25 crate PRs; the crate
  PRs are then closed as brought in through it. Agents never merge.
- **A fix found later** goes onto the crate's own branch (and its PR), and .26 brings it into the integration branch again.

## Passing the compiler, lints and checks

Owner, 30 Nov: "we need a strategy for passing lints, compiler, etc". The rule: every check is the same one CI runs, with
the same settings, from the first build; a failure is fixed in the code, never allowed away.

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
`-D warnings` (0 errors, 0 warnings, `stub-compile.md`). Run clippy with `-p <package>` so it reports the builder's crate.

**When a check fails:**
- Fix the code. No `#[allow]`, no `#[expect]` to silence a lint, no allowlist row, no baseline, no `--cap-lints`.
- If the work order makes the failure unavoidable (a listed signature clippy rejects), stop on that item and write the
  exact fix in `build-notes.md`; the PM changes the contract.
- If a lint or Tastemaker rule is itself wrong, the rule is fixed (a new spec version), never worked around; that is
  the PM's and the Tastemaker steward's, not the builder's.

## Measuring a crate alone

Each crate's `benches/performance.rs` runs on its own: it drives the crate's measured methods through the crate's own
fixtures (its fakes of what it is handed), never through stubs, at N and 4N. Run against the stubs, it shows growth with
input size and catches a regression between two commits of the same crate, and its Asymptote lock holds that number from
then on. What it cannot show is "as fast as build 139": build 139 has no such crates to compare with. That comparison is
made on the integration branch, with the instruction counts split by crate (`price-line-run.py`) and the bar-table
windows against build 139's images.

## Step 1: prepare the branch (bead .1, brief `builds/1-prep-branch.txt`)

1. Cut `claude/ryo-tree` from `2a207464c`, then merge main's 5 newer commits (`git log 2a207464c..main`).
2. **Pin Tastemaker to build 139's Ryo** (bead .29, done here). Tastemaker keeps running on the old Ryo until the new one
   passes its gate (owner: "tm needs to be on old ryo no?" / "until new is done"). In `crates/tastemaker/Cargo.toml`, each
   line of the `[patch.crates-io]` table (lines 249-262) becomes
   `{ git = "https://github.com/idiomatic-sh/idiomatic", rev = "2a207464cebad3f30235abc5c9276de4bc6a1e9e" }`. Re-resolve
   `crates/tastemaker/Cargo.lock` for that source only. Branch `claude/keep/build-139` keeps this commit fetchable after the
   perf branch is squashed.
3. Copy the Tastemaker assets: `C/tm-assets/tastemaker/` into `tastemaker/`, and `C/tm-assets/crates/ryo/tastemaker/` into
   `crates/ryo/tastemaker/`. New version folders only; a frozen version is never edited.
4. Land the rewritten `crates/ryo/tastemaker.toml` (tm-entries.md sections 1-3, 9, 10) and re-resolve its lock, so every
   builder's branch has its crate's Tastemaker entries.
   Its two rows, in moves.tsv form (`checks/coverage.py` reads them here; no crate's moves.tsv carries them, and no crate
   builder edits either file) [changed: GAPS 29 Nov: gap 13: moved from edges/cli/moves.tsv]:
   ```
2a207464c	crates/ryo/tastemaker.toml		crates/ryo/tastemaker.toml	rewritten	[CONSIST 28 Nov, coverage] the product's Tastemaker entries, rewritten to tm-entries.md (every crate's lines, the re-points of its section 3) [FACT 29 Nov: read @2a207464c:crates/ryo/tastemaker.toml (193 lines; no items (module file, manifest, licence, readme or data)); source present and the range inside the file; destination as stated] [changed: PICKS 29 Nov: DECISIONS.md domain/programs 8 accepted (owner: sure.): the builder drops lines 16-17 (the execution seam's words), which go with the seam] [changed: SCOPE-R1 29 Nov: scope review S9(2): landed by bead .1 on claude/ryo-tree before any crate builder starts, with C/tm-assets copied in, so every builder's branch carries the entries; this builder does not edit it] [changed: GAPS 29 Nov: gap 13: moved here from edges/cli/moves.tsv: the workspace file is this bead's, not the command line builder's]
2a207464c	crates/ryo/tastemaker.lock		crates/ryo/tastemaker.lock	rewritten	[CONSIST 28 Nov, coverage] re-resolved by tm for the new definition versions (tm-entries.md section 4) [FACT 29 Nov: read @2a207464c:crates/ryo/tastemaker.lock (242 lines; no items (module file, manifest, licence, readme or data)); source present and the range inside the file; destination as stated] [changed: SCOPE-R1 29 Nov: scope review S9(2): landed by bead .1 on claude/ryo-tree before any crate builder starts, with C/tm-assets copied in, so every builder's branch carries the entries; this builder does not edit it] [changed: GAPS 29 Nov: gap 13: moved here from edges/cli/moves.tsv: the workspace file is this bead's, not the command line builder's]
   ```

Done when: `git log --oneline 2a207464c..claude/ryo-tree` lists main's 5 commits; the workspace builds as before;
`cargo tree --manifest-path crates/tastemaker/Cargo.toml -i idiomatic-sh-ryo-sdk` shows the git source at `2a207464c`;
`tm` builds from the tree (it is the `tm` every later `tm check` uses); the copied assets validate (220 versions hold).

## Step 2: fix build 139's failing tests (bead .2, brief `builds/2-prep-tests.txt`)

| Test | Where |
|---|---|
| `measure_corpus` | the benchmark harness |
| `engine_test::succeeds`, `schemas_test::succeeds` | the Ruff bench |
| `a_fresh_language_compiles_and_lacks_no_part` | `crates/tastemaker/cli/tests/replay/scaffold.rs:135` |

The scaffold test copies the live `crates/ryo` (line 143) and builds a generated language in it (lines 189-204). Once the new
tree replaces `crates/ryo`, that fails. So it copies build 139's tree instead: `git archive 2a207464c crates/ryo`, unpacked
after `copy_locks` so build 139's lock wins. Done when all four pass by name and
`grep -n 'join("crates/ryo")' crates/tastemaker/cli/tests/replay/scaffold.rs` prints nothing.

## Step 3: build every crate (beads .3 to .25 and .28)

**What a builder has:** its crate's `brief.md`, `moves.tsv`, `tests.tsv` and `api.txt`, and nothing else. `sheet.md`
explains them.

**Where it works:** worktree `/workspaces/ryo-build/<crate>`, branch `claude/ryo-tree-<crate>`, cut from `claude/ryo-tree`
after steps 1 and 2.

**How its crate finds the other crates:** every other crate is a stub generated from its agreed `api.txt`, as the
operators trial did (trial.md:880-881):
```
git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock
STUB_LOCK=<scratch>/Cargo.lock python3 C/checks/stub-workspace.py C <out>     # 32 packages
```
The builder's crate is its own workspace root (an empty `[workspace]` table), with each Ryo dependency as an absolute path
into `<out>`, outside crates at build 139's versions, and build 139's lock beside it, resolved offline. Stubs have no
`fixtures` feature, so leave that feature off stub dev-dependencies. Bead .26 rewrites the manifest when the crate joins.

**Done when** the BUILDER half of the brief's DONE WHEN passes. Each brief has two halves, and `checks/check-workorders.py`
enforces the split:

| Half | Run by | Contains |
|---|---|---|
| BUILDER | the builder, against stubs | `cargo check -D warnings --all-targets`, `cargo public-api` plus `listing-diff.py`, clippy, source checks on its own folder, every test that touches no stub (the rest listed as STUB-GAP in `build-notes.md`) |
| INTEGRATOR | bead .26, per layer | the full test run, `tm check`, `cargo tree`, benches, allocation tests, symbol checks, price lines, images, the profile commands |

**What a builder may touch:** its crate's folder, the files its `moves.tsv` names (moved with `git mv`; left-behind files
removed from its source crate), and its `build-notes.md`. Nothing else: no other crate, no workspace manifest or lock, no
Tastemaker product code, no CI, no contracts page. Reviewers hold this: the leak review compares each branch's changed paths
with its `moves.tsv` before .26 merges it.

**Order: stubs for speed, dependency order for flow.** Every builder builds against stubs, so no builder waits for
another. They are still launched in dependency order (owner, 30 Nov: "we should absolutely use stubs. the poiint though is
that we can still fowllow some ordr"): a crate is launched once the crates it imports have been launched, so the lower
crates finish first and bead .26 can stack and integrate them while the upper ones are still being built. Five at a time;
the next in the list starts when one finishes. The waves come from each crate's `IMPORTS:` line in its sheet.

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
| 12 | edges/cli, benchmarks | .24, .25 | sdk, languages, profile |

**When a builder's imports are already integrated**, it may rebase onto the PR stack and run its tests against the real
crates instead of the stubs; that only adds tests it can run, it changes nothing it must pass.

## Step 4: integrate, layer by layer (bead .26, brief `builds/26-integrate.txt`)

Join the crate branches in layer order: domain; outbound and languages; application; inbound; edges; benchmarks.

For each joined crate:
- rewrite its manifest to the tree's form (no `[workspace]`, Ryo dependencies as paths inside `crates/ryo/crates/`,
  workspace dependencies as build 139 has them, features as its `moves.tsv` says) and add it to the workspace members.
- add its package to `crates/ryo/release-plz.toml`'s crate list and re-resolve `crates/ryo/Cargo.lock` offline.

The workspace's own three files are this bead's alone (no crate builder edits them), in moves.tsv form (`checks/coverage.py`
reads them here) [changed: GAPS 29 Nov: gap 13: moved from edges/cli/moves.tsv]:
```
2a207464c	crates/ryo/Cargo.toml		crates/ryo/Cargo.toml	rewritten	[CONSIST 28 Nov, coverage] the product's workspace: members the 23 crates' folders under crates/<layer>/ (PLAN section 4) and `crates/languages/*/benchmarks/linters/*`, the three linter-bench packages (members at the tip, 2a207464c:crates/ryo/Cargo.toml:2; benchmarks brief 7 tests them through this workspace) [changed: RECONCILE 29 Nov: benchmarks' REVIEW 29 Nov item 4]; the old members (core, executor, execution, execution_domain, query_language, matching, values, sdk, language, relations, cli, languages/*) go; [workspace.dependencies] as at the tip [FACT 29 Nov: read @2a207464c:crates/ryo/Cargo.toml (317 lines; no items (module file, manifest, licence, readme or data)); source present and the range inside the file; destination as stated] [changed: SCOPE-R1 29 Nov: scope review S9(4): written by bead .26 layer by layer (BUILD.md section 3: members join as their layer joins; build 139's members leave at the domain join); this builder does not edit it] [changed: GAPS 29 Nov: gap 13: moved here from edges/cli/moves.tsv: the workspace file is this bead's, not the command line builder's]
2a207464c	crates/ryo/Cargo.lock		crates/ryo/Cargo.lock	rewritten	[CONSIST 28 Nov, coverage] regenerated offline for the new members [FACT 29 Nov: read @2a207464c:crates/ryo/Cargo.lock (4614 lines; no items (module file, manifest, licence, readme or data)); source present and the range inside the file; destination as stated] [changed: GAPS 29 Nov: gap 13: moved here from edges/cli/moves.tsv: the workspace file is this bead's, not the command line builder's]
2a207464c	crates/ryo/release-plz.toml		crates/ryo/release-plz.toml	rewritten	[CONSIST 28 Nov, coverage] its crate list becomes the new packages [FACT 29 Nov: read @2a207464c:crates/ryo/release-plz.toml (127 lines; no items (module file, manifest, licence, readme or data)); source present and the range inside the file; destination as stated] [changed: GAPS 29 Nov: gap 13: moved here from edges/cli/moves.tsv: the workspace file is this bead's, not the command line builder's]
```

When the domain layer joins, delete build 139's old crates and their workspace members:
`crates/ryo/crates/{core, execution, execution_domain, executor, matching, query_language, values}` and the stray
`crates/ryo/crates/engine`. `describe` is never built. The other old folders leave through their builders' `git mv`.

Also: re-point `crates/tastemaker/asymptote.toml` lines 178, 187, 196 and 213 (drop `../ryo/languages`, keep
`../ryo/crates`), and change `release.yml:232` to `crates/ryo/crates/edges/idiomatic-sh-ryo`.

**After each layer, all of these pass before the next joins:**
- `RUSTFLAGS='-D warnings' cargo check` of the joined packages;
- `listing-diff.py` for each joined crate prints nothing;
- each joined crate's INTEGRATOR half;
- findings on the 12 workloads of `build/ports/short-check.sh` identical to build 139's, from the first layer that can build
  an image;
- `cargo test --manifest-path crates/tastemaker/Cargo.toml --workspace` (Tastemaker on build 139's Ryo still passes).

At the end, `git ls-files` over every old crate folder prints 0. Nothing lands before the gate.

## Step 5: the gate (bead .27, brief `builds/27-gate.txt`)

It measures and changes nothing. [gate-outcome.md](gate-outcome.md) exactly:
- findings identical on all 12 workloads; Ruff, Oxlint and Clippy parity scores unchanged;
- every bar-table cell no worse than build 139 beyond its measured noise floor (one worker on CPU 4, ten workers on CPUs 0-9,
  peak judged on the heap observer);
- G1 to G6, including no real profiling tool in any default binary (`ryo`, `tm`, `vec`, `vec_ts`, `vec_rust`) and the `ryo`
  binary linking no `ryo_profile` code;
- the Tastemaker test suite passes.

The gate's Tastemaker cells come from the benchmark's replay image, which replays Tastemaker's captured calls through the new
SDK and needs no Tastemaker product code. The product's own live cells (warm rerun, one edit, kept store) wait until
Tastemaker moves onto the new SDK, after this gate. The replay cells need their noise floor measured against build 139
first.

Then one PR, `claude/ryo-tree-integration` into `claude/tm-one-path`, goes to the owner to merge (section "Pull requests").

## Rules every builder follows

- **Move, don't redesign.** Build 139's mechanism goes behind the contract unchanged; changes are later perf work.
- **No `Option` in a public signature, no bare primitives, no exemptions.** No allowlist row and no `#[allow]` to pass a check.
- **Dependencies go in through `new`.** A method takes only what it acts on.
- **Measuring:** every measured service takes `I: Instruments` through `new`; default compositions pass `InstrumentsOff`.
- **No flags.** Behaviour is chosen by the adapter passed in, never a cargo feature, an environment variable or a mode argument.
- **Files are named by role:** `interface.rs`, `service.rs`, `types.rs`, `value.rs` (PATTERN.md section 2).
- **Add nothing that isn't on the sheet, and remove no contract.** Never touch `main`; never `rm` with a glob.

## When a work order is wrong

Stop on that item only. Write the exact fix (file, line, replacement text) in `C/<folder>/<crate>/build-notes.md`, and carry
on with the rest. The PM folds fixes into the contracts; builders never edit them.
