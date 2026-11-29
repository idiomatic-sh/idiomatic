# BUILD: the one page a builder or the integrator needs

Epic ryo-fmx3.1.13.23.5 (beads .1 to .28; `bd show ryo-fmx3.1.13.23.5` from /workspaces/idiomatic). C =
/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts. Scope report: C/scope-build.md. Launch briefs: C/builds/.
[new: HANDOFF 29 Nov]

## 1. The branch
- `claude/ryo-tree`, cut from 2a207464c (build 139's tree). Before any crate builder starts: bead .1 makes the branch and
  merges main's 5 newer commits into it; bead .2 fixes the 3 tests failing at build 139 (`measure_corpus`; Ruff
  `engine_test::succeeds`, `schemas_test::succeeds`). Never touch `main`.

## 2. Each crate builder
- Worktree `/workspaces/ryo-build/<crate>` on branch `claude/ryo-tree-<crate>`, off `claude/ryo-tree` after .1 and .2.
- Builds its crate from `C/<folder>/<crate>/{brief.md, moves.tsv, tests.tsv, api.txt}` alone (`sheet.md` explains them).
- Every dependency is a stub of its agreed listing, generated, never hand-written:
  `git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock`, then
  `STUB_LOCK=<scratch>/Cargo.lock python3 C/checks/stub-workspace.py C <out>` (31 packages: the 23 crates with the nine
  languages, `idiomatic-sh-ryo-measure`, `idiomatic-sh-ryo-profile` and the probe; no describe). The trial (domain/operators,
  C/domain/operators/trial.md) built against these stubs: they compile.
- Done when every command under its brief's DONE WHEN passes (the listing diff with `C/checks/listing-diff.py` among them).
- All 24 builders can run at once, since each builds against stubs. WIP cap: **5 at a time** (the owner's pacing rule).
  Launch order: most-depended-on and riskiest first, then by layer:

  1 measure (.3, domain/measure), 2 profile (.28, outbound/profile), 3 table (.4), 4 tree (.5), 5 symbols (.6),
  6 relations (.7), 7 operators (.8), 8 ryoql (.9), 9 plan (.10), 10 programs (.11) (domain/); 11 language (.15),
  12 store (.16), 13 cache (.17), 14 corpus (.18), 15 scheduler (.19) (outbound/); 16 languages (.20, the nine crates);
  17 screen (.12), 18 execute (.13), 19 project (.14) (application/); 20 lint (.21), 21 validate (.22) (inbound/);
  22 sdk (.23), 23 cli (.24) (edges/); 24 benchmarks (.25). Five run at once; the next starts as one finishes.
  profile (.28) follows measure: only the command line package's second binary `ryo-profile`, the SDK's
  `Linter::instrumented` callers and the `*_metered` images' mains pass its adapters; no default build links it.

## 3. The integrator (bead .26)
Replaces stubs with the real crates in layer order: domain; outbound and languages; application; inbound; edges;
benchmarks. After each layer: the workspace compiles with `-D warnings`; every joined crate's listing diff prints nothing;
from the layer where an image can be built, findings on the 12 workloads of
`/workspaces/ryo-poc-evidence/next/build/ports/short-check.sh` are identical to build 139's. A failing layer is fixed
before the next joins. Nothing lands until the gate.

## 4. The gate (bead .27)
`C/gate-outcome.md` exactly: findings identical; the bar table against build 139 within each cell's measured floor;
G1 to G5, with G5 per binary (0 tool symbols in `ryo`, `tm`, `vec`, `vec_ts`, `vec_rust`) and G6 (the `ryo` binary links
no ryo_profile code). Then one squashed PR into `claude/tm-one-path` for the owner to merge.

## 5. Rules every builder obeys (PATTERN.md and the owner's standing rules)
- Move, don't redesign: build 139's mechanism moves behind the contract; a mechanism change is a later perf iteration.
- No `Option` in a public signature, no bare primitive, no exemption ever (no allowlist row, no `#[allow]` to pass a check).
- Dependencies go in through `new` (PATTERN.md section 7); a method takes only the entity it acts on.
- Every measured service takes `I: ryo_measure::Instruments` through `new`; default compositions pass `InstrumentsOff`.
- Behaviour is chosen by the adapter passed in, never a cargo feature, an environment read or a mode flag (FLAGS 29 Nov).
- Files are named by their primitive (`interface.rs`, `service.rs`, `types.rs`, `value.rs`, ..; PATTERN.md section 2).
- Add nothing that is not on the sheet; remove no contract; never touch `main`; never `rm` with a glob.

## 6. When a work order is wrong
Stop on that item only. Write the exact fix (file, line, the text to put there) in `C/<folder>/<crate>/build-notes.md`,
then carry on with the rest. The PM folds the fixes into the contracts; the builder never edits the contracts.
