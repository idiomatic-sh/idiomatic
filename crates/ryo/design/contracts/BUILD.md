# BUILD: the one page a builder or the integrator needs

Epic ryo-fmx3.1.13.23.5 (beads .1 to .29; `bd show ryo-fmx3.1.13.23.5` from /workspaces/idiomatic). C =
/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts. Scope report: C/scope-build.md. Launch briefs: C/builds/.
[new: HANDOFF 29 Nov] [changed: SCOPE-R1 29 Nov: the scope review's round 1 (C/scope-review-build.json): sections 1 to 4
rewritten for S2, S4, S9 and the notes; the owner, 29 Nov: "huh? tm needs to be on old ryo no?"] [changed: SCOPE-R2 29 Nov:
round 2's S9: the scaffold test is .2's (section 1), the Tastemaker product suite is in .26's per-layer check and the gate,
`crates/tastemaker/asymptote.toml`'s inputs are .26's (section 3)]

## 1. The branch (beads .1, .29 and .2)
`claude/ryo-tree`, cut from 2a207464c (build 139's tree). Never touch `main`.

Bead .1 (launch brief builds/1-prep-branch.txt), in order:
1. Cut `claude/ryo-tree` from 2a207464c; merge main's 5 newer commits (`git log 2a207464c..main`).
2. **Pin Tastemaker to build 139's Ryo (bead .29, folded into .1: one manifest table, and it must land before .26 deletes
   build 139's crates; the .1 agent closes .29).** In `crates/tastemaker/Cargo.toml`, every line of the `[patch.crates-io]`
   table (lines 249-262 at 2a207464c: the SDK, core, language, query_language, values and the nine languages) becomes
   `{ git = "https://github.com/idiomatic-sh/idiomatic", rev = "2a207464cebad3f30235abc5c9276de4bc6a1e9e" }` under the same
   package name; its comment says why ("the Tastemaker product stays on build 139's Ryo while crates/ryo is replaced; it moves
   onto the new SDK after the gate"). `crates/tastemaker/Cargo.lock` is re-resolved for the git source only (every other
   version unchanged). No other Tastemaker file changes in .1; bead .2 changes the scaffold test (below) and bead .26 the
   input paths of `crates/tastemaker/asymptote.toml` (section 3). [changed: SCOPE-R2 29 Nov: was "No other Tastemaker file
   changes."] The product then builds and runs unchanged while `crates/ryo` is
   replaced; moving it onto the new SDK is a later step, after the gate. (The benchmark project
   `crates/tastemaker/benchmarks/project/live` is the replay image, the benchmarks work order's: it links the new SDK, not this
   pin.)
3. **Copy the Tastemaker assets in**: `C/tm-assets/tastemaker/` into the repository's `tastemaker/`, and
   `C/tm-assets/crates/ryo/tastemaker/` into `crates/ryo/tastemaker/`, each version beside the versions it follows (new
   folders only; a frozen version is never edited; tm-entries.md section 7).
4. **Land the rewritten `crates/ryo/tastemaker.toml`** (tm-entries.md sections 1 to 3, 9 and 10: every crate's entry set, the
   re-pointed lines, the workspace members `crates/<layer>/*`) and re-resolve `crates/ryo/tastemaker.lock`. These two rows
   were edges/cli's (moves.tsv:272-273); landing them here puts the entries on every builder's branch.

.1 done when: the branch exists; `git log --oneline 2a207464c..claude/ryo-tree` lists main's 5; the crates/ryo workspace
builds as before; `cargo tree --manifest-path crates/tastemaker/Cargo.toml -i idiomatic-sh-ryo-sdk` names the git source at
2a207464c; `cargo build --release --manifest-path crates/tastemaker/Cargo.toml -p idiomatic-sh-tastemaker` exits 0 (this is
the tree-built `tm` every later `tm check` line uses: Tastemaker on build 139's Ryo, which only reads files); the copied assets
validate as tm-assets/proof/validate.txt records (220 versions hold, 0 do not).

Bead .2 (builds/2-prep-tests.txt), after .1: fix the 4 tests failing at build 139: `measure_corpus` (benchmark), Ruff
`engine_test::succeeds` and `schemas_test::succeeds`, and the Tastemaker scaffold test
`a_fresh_language_compiles_and_lacks_no_part` (`crates/tastemaker/cli/tests/replay/scaffold.rs:135`: a generated language crate
does not compile, PLAN.md section 9 and :851). Done when the four pass by name; no other change.
[changed: SCOPE-R2 29 Nov: .2 owns the scaffold test] The scaffold test reads the live tree: at 2a207464c
`crates/tastemaker/cli/tests/replay/scaffold.rs:143` copies `root()/crates/ryo` into its scratch and scaffolds `languages/zz`
there, and :189-204 run `cargo check -p idiomatic-sh-ryo-zz` in that copy. After .26 the live `crates/ryo` is the new tree
(members `crates/<layer>/*`, a different language contract), so the test would fail. Bead .2 makes it copy build 139's
`crates/ryo` instead: `git archive 2a207464c crates/ryo` (the same rev as the pin, section 1 step 2) unpacked into the scratch
in place of the `copy(&root().join("crates/ryo"), ..)` of :143, so the scaffolded crate is built against build 139's Ryo, as
the product is. Done when, besides the four names, `a_fresh_language_compiles_and_lacks_no_part` passes reading no file under
the live `crates/ryo` (a `grep -n 'join("crates/ryo")' crates/tastemaker/cli/tests/replay/scaffold.rs` prints nothing).

## 2. Each crate builder (beads .3 to .25, .28)
- Worktree `/workspaces/ryo-build/<crate>` on branch `claude/ryo-tree-<crate>`, off `claude/ryo-tree` after .1 and .2.
- Builds its crate from `C/<folder>/<crate>/{brief.md, moves.tsv, tests.tsv, api.txt}` alone (`sheet.md` explains them).
- **How its crate finds its dependencies** (as the trial did, C/domain/operators/trial.md:880-881): every other crate is a stub
  of its agreed listing, generated, never hand-written:
  `git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock`, then
  `STUB_LOCK=<scratch>/Cargo.lock python3 C/checks/stub-workspace.py C <out>` (31 crates plus the probe, 32 packages: the 23
  crates with the nine languages, `idiomatic-sh-ryo-measure`, `idiomatic-sh-ryo-profile`, and `idiomatic-sh-ryo-probe`; no
  describe). The builder's crate is its own `[workspace]` root: its `Cargo.toml` holds an empty `[workspace]` table, names each
  Ryo dependency by absolute path into `<out>` (`{ path = "<out>/idiomatic-sh-ryo-table" }`), names outside crates at build
  139's lock versions, and uses build 139's `Cargo.lock` copied beside it, resolved offline. A stub has no `fixtures` feature,
  so a dev-dependency's `features = ["fixtures"]` on a stub is left out in the builder's manifest. `crates/ryo/Cargo.toml` and
  its lock are not edited by a builder. Bead .26 rewrites each of these manifests to the tree's form when the crate joins.
- **Done when the BUILDER half of its brief's DONE WHEN passes.** Each brief's DONE WHEN has two halves:
  - BUILDER, run in the worktree against the stubs: `RUSTFLAGS=-Dwarnings cargo check -p <package> --all-targets
    --all-features --offline`; `cargo public-api` and `C/checks/listing-diff.py <lib> <built>`; clippy where the brief has
    it; the source checks scoped to the crate's own folder; and the tests with `--no-fail-fast`, where every test that reaches
    no stub body passes and each failing test panics at a stub's `todo!()`, listed by name as STUB-GAP in build-notes.md.
  - INTEGRATOR, run by bead .26 in its per-layer check: the full tests (every tests.tsv row green), `tm check`, `cargo tree`,
    the benches, the allocation tests, nm, the price lines, the images and the windows; the PROFILE item's lines (its
    `benchmark-collector profile --by-crate` is built by benchmarks, bead .25) once benchmarks has joined. They need real
    dependencies, the tree-built `tm` or images (trial.md:885), so a builder never runs them.
  `checks/check-workorders.py` holds the split: a brief without both halves, or a BUILDER line that needs what a stub worktree
  lacks, is printed.
- **What a builder may touch:** its own crate folder under `crates/ryo/crates/<layer>/<package>` (benchmarks: the paths its
  moves.tsv names, the replay image's package `crates/tastemaker/benchmarks/project/live` among them), the files its moves.tsv
  names (it moves its rows' sources with `git mv` and removes its left-behind rows' files from its own source crate), and its
  `C/<folder>/<crate>/build-notes.md`. Never another crate, `main`, the contracts folder (except its build-notes.md), the
  Tastemaker product, the stub generator, the workspace manifest or lock, or any CI or hook. **This scope is held by the
  reviewers and the integrator only**: every builder works in a worktree of the whole repository, and no hook can tell one
  crate folder from another inside it (a hook sees the paths of an edit, not the bead's folder list); the leak review of each
  branch head compares the diff's paths with the brief's moves.tsv before .26 merges it.
- All 24 builders can run at once, since each builds against stubs. WIP cap: **5 at a time** (the owner's pacing rule).
  Launch order: most-depended-on and riskiest first, then by layer:

  1 measure (.3, domain/measure), 2 profile (.28, outbound/profile), 3 table (.4), 4 tree (.5), 5 symbols (.6),
  6 relations (.7), 7 operators (.8), 8 ryoql (.9), 9 plan (.10), 10 programs (.11) (domain/); 11 language (.15),
  12 store (.16), 13 cache (.17), 14 corpus (.18), 15 scheduler (.19) (outbound/); 16 languages (.20, the nine crates);
  17 screen (.12), 18 execute (.13), 19 project (.14) (application/); 20 lint (.21), 21 validate (.22) (inbound/);
  22 sdk (.23), 23 cli (.24) (edges/); 24 benchmarks (.25). Five run at once; the next starts as one finishes.
  profile (.28) follows measure: only the command line package's second binary `ryo-profile`, the SDK's
  `Linter::instrumented` callers and the `*_metered` images' mains pass its adapters; no default build links it.
  (.29, the Tastemaker pin, is not a crate builder: it is done inside .1, section 1.)

## 3. The integrator (bead .26)
Launch brief builds/26-integrate.txt. Replaces the build-139 crates with the new ones in layer order: domain; outbound and
languages; application; inbound; edges; benchmarks. It touches: the workspace manifest and lock on `claude/ryo-tree`, the
merges of the crate branches, each joined crate's `Cargo.toml` (below), the three `.github` files, the deletions below, and
fixes inside a crate only as that crate's build-notes.md records them.
- **Each joined crate's manifest** is rewritten from the builder's harness (own `[workspace]`, absolute stub paths, stub
  features left out) to the tree's: no `[workspace]` table, every Ryo dependency a path inside `crates/ryo/crates/`, the
  outside crates as the workspace's (`.workspace = true` where build 139's manifests do so), features as the crate's
  moves.tsv writes them; and the crate's package joins the workspace's `members`.
- **Deleted, by .26 as the domain layer joins** (nothing old kept, no second engine): build 139's
  `crates/ryo/crates/{core, execution, execution_domain, executor, matching, query_language, values}` and their workspace
  members, and `crates/ryo/crates/engine` (one stray lock, no member; benchmarks moves.tsv leaves it behind) (no builder owns them: every file of theirs is a moves.tsv row of some crate, moved or left behind); every build-139
  member leaves `members` at that join, so no old package is compiled beside a new one. `describe` is never built. The other
  build-139 folders (`cli`, `crates/{benchmark, benchmark_contracts, language, relations, sdk}`, `languages/*`) leave the tree
  in their builders' branches (`git mv` of their moves.tsv rows) and are gone when the last layer joins:
  `git ls-files crates/ryo/cli crates/ryo/languages crates/ryo/crates/{benchmark,benchmark_contracts,core,engine,executor,execution,execution_domain,language,matching,query_language,relations,sdk,values} | wc -l`
  prints 0 before the gate. The Tastemaker product's code and its scaffold test need none of them: the code resolves build
  139's Ryo from git (section 1 step 2) and the scaffold test copies build 139's `crates/ryo` from `git archive 2a207464c`
  (bead .2). [changed: SCOPE-R2 29 Nov: the scaffold test named]
- **`crates/tastemaker/asymptote.toml`** [new: SCOPE-R2 29 Nov]: the `inputs` of lines 178, 187, 196 and 213 (at 2a207464c)
  name `../ryo/crates` and `../ryo/languages`; .26 re-points them to the new tree's paths: `../ryo/crates` stays (it now holds
  every layer, `crates/languages/*` among them) and `../ryo/languages`, which no longer exists, is removed. Line 205's
  `../ryo` stays.
- **`.github`**: `release.yml`'s `working-directory: crates/ryo/cli` (line 232 on main) becomes
  `crates/ryo/crates/edges/idiomatic-sh-ryo`; `benchmarks.yml:83` and `check.yml:510, 519` name `crates/ryo/.asymptote/..`,
  which stays where it is, and are checked unchanged.
- **After each layer**: `RUSTFLAGS='-D warnings' cargo check` of the joined packages passes;
  `python3 C/checks/listing-diff.py <lib> <built>` prints nothing for each joined crate; every joined crate's INTEGRATOR half
  passes (the PROFILE items' lines once benchmarks has joined, which builds `benchmark-collector profile --by-crate`); from
  the first layer where an image can be built, findings on the 12 workloads of
  `/workspaces/ryo-poc-evidence/next/build/ports/short-check.sh` are identical to build 139's; the Tastemaker product's test
  suite passes, `cargo test --manifest-path crates/tastemaker/Cargo.toml --workspace` with
  `a_fresh_language_compiles_and_lacks_no_part` among them [new: SCOPE-R2 29 Nov]. A failing layer is fixed before
  the next joins. Nothing lands until the gate.

## 4. The gate (bead .27)
Launch brief builds/27-gate.txt; it changes nothing, it measures. `C/gate-outcome.md` exactly: findings identical; the bar
table against build 139 within each cell's measured floor; G1 to G5, with G5 per binary (0 tool symbols in `ryo`, `tm`, `vec`,
`vec_ts`, `vec_rust`) and G6 (the `ryo` binary links no ryo_profile code). The `tm` of the gate is the benchmark's replay image
(`crates/tastemaker/benchmarks/project/live`, benchmarks DECISIONS.md 23.1): Tastemaker's captured calls replayed as SDK
`lint` calls through the NEW SDK, with no Tastemaker product code; the gate's Tastemaker cells and G5 on `tm` come from it.
Not run in this build: the Tastemaker product's own `tm check` cells (keeper-live at one and ten workers, its warm rerun, one
edit and store size), because the product is on build 139's Ryo (section 1), so both arms would measure the old SDK, and its
kept-cache cells need the product (gate-outcome.md, "The Tastemaker check row"). The gate also runs the Tastemaker product's
test suite on the final tree, `cargo test --manifest-path crates/tastemaker/Cargo.toml --workspace` with
`a_fresh_language_compiles_and_lacks_no_part` among them, and it passes [new: SCOPE-R2 29 Nov]. Then one squashed PR into
`claude/tm-one-path` for the owner to merge.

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


## Keep build 139 reachable [new: SCOPE-R3 29 Nov: review note 3]
The Tastemaker pin and the scaffold test fetch 2a207464c, which is not an ancestor of main. Before claude/tm-one-path is squashed into main, push the branch `claude/keep/build-139` at 2a207464c so the commit stays fetchable.
