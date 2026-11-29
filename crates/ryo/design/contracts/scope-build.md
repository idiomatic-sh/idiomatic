PROCEED
BEADS: ryo-fmx3.1.13.23.5.1 ryo-fmx3.1.13.23.5.2 ryo-fmx3.1.13.23.5.3 ryo-fmx3.1.13.23.5.4 ryo-fmx3.1.13.23.5.5 ryo-fmx3.1.13.23.5.6 ryo-fmx3.1.13.23.5.7 ryo-fmx3.1.13.23.5.8 ryo-fmx3.1.13.23.5.9 ryo-fmx3.1.13.23.5.10 ryo-fmx3.1.13.23.5.11 ryo-fmx3.1.13.23.5.12 ryo-fmx3.1.13.23.5.13 ryo-fmx3.1.13.23.5.14 ryo-fmx3.1.13.23.5.15 ryo-fmx3.1.13.23.5.16 ryo-fmx3.1.13.23.5.17 ryo-fmx3.1.13.23.5.18 ryo-fmx3.1.13.23.5.19 ryo-fmx3.1.13.23.5.20 ryo-fmx3.1.13.23.5.21 ryo-fmx3.1.13.23.5.22 ryo-fmx3.1.13.23.5.23 ryo-fmx3.1.13.23.5.24 ryo-fmx3.1.13.23.5.25 ryo-fmx3.1.13.23.5.26 ryo-fmx3.1.13.23.5.27 ryo-fmx3.1.13.23.5.28

# Scope: build the new Ryo tree to the agreed contracts (epic ryo-fmx3.1.13.23.5, rip and replace)

C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts. How to run it: C/BUILD.md. [new: HANDOFF 29 Nov]

## 1. Should it happen

Yes. The owner (28 Nov): rip and replace to the agreed contracts, no incremental migration; the sheet validates, the work
order instructs. Every crate has its work order (`brief.md`), moves, tests and listing; the listings compile together as
stubs (C/stub-compile.md; re-run in this pass: 0 errors, 0 warnings); the trial on domain/operators (C/domain/operators/trial.md)
built against those stubs and its 24 fixes are applied and swept (C/trial-sweep.md). Starts when the owner lifts the
build-139 freeze.

## 2. The design

One branch, `claude/ryo-tree` from 2a207464c. Bead .1 makes it and merges main's 5 newer commits; bead .2 fixes the 3 tests
failing at build 139. Then 24 crate builders (beads .3 to .25 and .28: 23 crates, the nine languages counted as one, and
benchmarks), five at a time, each in `/workspaces/ryo-build/<crate>` on `claude/ryo-tree-<crate>`, against generated stubs
of every other listing. One integrator (bead .26) joins them layer by layer with a check per layer. One gate (bead .27)
against build 139, then one squashed PR into `claude/tm-one-path` for the owner.

What each builder may touch: its own crate folder under `crates/ryo/crates/<layer>/<package>` (benchmarks: the paths its
moves.tsv names), the files its moves.tsv names, and its `C/<folder>/<crate>/build-notes.md`. It may not touch: another
crate, `main`, the contracts folder (except its build-notes.md), Tastemaker (`crates/tastemaker`), the stub generator, or
any CI or hook. It adds nothing that is not on its sheet and removes no contract.

What the integrator may touch: the workspace manifest and lock on `claude/ryo-tree`, the merges of the crate branches, and
fixes inside a crate only as that crate's build-notes.md records them. The gate changes nothing; it measures.

## 3. The build plan

| bead | step | done when |
|---|---|---|
| .1 | branch `claude/ryo-tree` from 2a207464c; merge main's 5 newer commits | the branch exists; `git log` shows the 5 merged; the workspace builds as before |
| .2 | fix the 3 tests failing at build 139 | `cargo test` on the three names passes |
| .3 to .25, .28 | one crate each (C/BUILD.md section 2 for the order) | every command under its brief's DONE WHEN passes |
| .26 | join in layer order: domain; outbound and languages; application; inbound; edges; benchmarks | per layer: `RUSTFLAGS='-D warnings' cargo check` of the joined packages passes; `python3 C/checks/listing-diff.py <lib> <built> C/<folder>/<crate>/api.txt` prints nothing for each joined crate; from the first layer with an image, `/workspaces/ryo-poc-evidence/next/build/ports/short-check.sh <tree>` exits 0 (findings identical on its 12 workloads) |
| .27 | the gate | every line of C/gate-outcome.md holds (findings identical; every bar cell within its floor of build 139; G1 to G5, G5 per binary; G6 the `ryo` binary links no ryo_profile code); then the squashed PR is open |

## 4. Risks

- A work order that is wrong where the trial did not reach (it stopped after 2 of 7 parts of operators): the builder stops
  on that item, writes the fix in build-notes.md and carries on; the PM folds it in. The pattern sweep (C/trial-sweep.md)
  closed the classes the trial found in every crate.
- Derives: the sweep tagged 272 listing lines; a type it did not reach (a struct with fields outside operators' argument
  closure) may still lack a derive a caller needs; the stub compile passes, so no listed caller needs one today.
- SIMPLER, ADAPTERS and FLAGS (29 Nov) changed measure, profile, the SDK constructor, lint, cache, screen, project, the cli
  and the scheduler's fakes in this pass; the stubs compile, but no builder has built against them yet.
- Build 139's clock keys now come from `RunCounterInstruments`' own `CHECK_SESSION clocks` line: the readers (full.py, the
  profile ratchet, the Tastemaker bench) read two lines where they read one (benchmarks brief, READERS).
- The 24 builders share one machine: WIP cap 5, the build lock of each brief's commands.

## Decisions for the PM

None open: every decision this scope needs is recorded (C/DECISIONS.md; the 29 Nov SIMPLER, ADAPTERS and FLAGS rulings).

## Not checked

- No crate is built yet beyond the trial; the per-crate DONE WHEN commands have not run.
- The 12-workload findings and the bar table are build 139's; nothing new is measured here.
