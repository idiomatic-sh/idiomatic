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

## The order

| Step | Beads | Who | Done when |
|---|---|---|---|
| 1. Prepare the branch | .1 (with .29) | one builder | the branch exists with main's 5 newer commits, Tastemaker pinned, Tastemaker entries landed |
| 2. Fix build 139's failing tests | .2 | one builder | 4 named tests pass |
| 3. Build every crate | .3 to .25, .28 | 24 builders, 5 at a time | each brief's BUILDER half passes |
| 4. Integrate, layer by layer | .26 | the integrator | each layer's checks pass; old crates deleted |
| 5. Gate | .27 | the integrator | `gate-outcome.md` holds; one squashed PR into `claude/tm-one-path` |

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

**Launch order** (5 at a time; the next starts when one finishes), most-depended-on and riskiest first:

| # | Crate | Bead | # | Crate | Bead |
|---|---|---|---|---|---|
| 1 | domain/measure | .3 | 13 | outbound/cache | .17 |
| 2 | outbound/profile | .28 | 14 | outbound/corpus | .18 |
| 3 | domain/table | .4 | 15 | outbound/scheduler | .19 |
| 4 | domain/tree | .5 | 16 | languages (nine crates) | .20 |
| 5 | domain/symbols | .6 | 17 | application/screen | .12 |
| 6 | domain/relations | .7 | 18 | application/execute | .13 |
| 7 | domain/operators | .8 | 19 | application/project | .14 |
| 8 | domain/ryoql | .9 | 20 | inbound/lint | .21 |
| 9 | domain/plan | .10 | 21 | inbound/validate | .22 |
| 10 | domain/programs | .11 | 22 | edges/sdk | .23 |
| 11 | outbound/language | .15 | 23 | edges/cli | .24 |
| 12 | outbound/store | .16 | 24 | benchmarks | .25 |

## Step 4: integrate, layer by layer (bead .26, brief `builds/26-integrate.txt`)

Join the crate branches in layer order: domain; outbound and languages; application; inbound; edges; benchmarks.

For each joined crate:
- rewrite its manifest to the tree's form (no `[workspace]`, Ryo dependencies as paths inside `crates/ryo/crates/`,
  workspace dependencies as build 139 has them, features as its `moves.tsv` says) and add it to the workspace members.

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

Then one squashed PR into `claude/tm-one-path`, for the owner to merge.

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
