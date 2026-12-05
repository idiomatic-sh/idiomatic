# Build <crate>

<!-- TEMPLATE: brief.md. One per active START.md folder, beside spec.md. How to build the crate.
     Rules:
     - The builder decides nothing: no "choose", "TBD", "builder decides", "to be decided", or "either ... or".
     - Number processes, tabulate enumerations and give the expected result for every done-when command.
     - Draw file lists as trees. Comment every entry with what it holds and why. Review judges the reason.
     - Keep every heading below, in this order. Item numbers in section 3 and the labels in 3.6 are read by
       checks/check-workorders.py and checks/profiling.py.
     - No history, change tags or dates. Bead ids go in the header lines and section 0.
     Match folders with a sheet.md and spec.md against the active START.md links, including outbound/profile,
     languages and benchmarks. Apply the heading and item check to every pair. Put local instructions below headings.
     Delete these comments when filling the template. -->

BEAD: <bead id>            WORKTREE: /workspaces/ryo-build/<crate>
BRANCH: claude/ryo-tree-<crate>            PR BASE: <the branch of the PR below>
CRATE: <each manifest, package, library and binary in this folder, including tools in their own workspaces>

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-<id> | this build (the BEAD line above) | open / closed |
| ryo-<id> | the spec this build follows (spec.md section 0) | state of cited spec bead |
| ryo-<id> or none yet | One per follow-up in build-notes.md | Recorded state or dash |

## 1. Inputs

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour |
| sheet.md and fit.rs | Import directions, decisions and compile probes for moved code |
| api.txt | The crate’s public contract listing |
| moves.tsv | Source revisions, ranges and destinations |
| tests.tsv | Reconcile each source row and its authorized fate in step 5 |
| $C/upgrades.md | Assigned sections and move/listing replacements, or “none of its own” |
| $C/BUILD.md and $C/PATTERN.md | Worktree and stub layout, lint settings and namespace roles |
| $C/REVIEW-CHECKLIST.md and $C/profiling.md | Checklist scope, measuring contracts and required evidence |
| $C/tm-entries.md | Path-bearing entries, versions, drafted rules and section 5.15 violation status |
| $C/gate-outcome.md and $C/gate-nocopy.md | Assigned cells, floors, images and gate procedures |

Before steps 1–3 and B2, apply every assigned upgrade move and listing replacement. Build the upgraded mechanism
from the first step. Follow upgrades.md on a conflict and record the precise affected row in build-notes.md.

## 2. Success criteria

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | package and joint fit probes | Zero errors or warnings | B1, I5 | Builder, integrator |
| S2 | normalized public items | No listing differences | B2 | Builder |
| S3 | crate tests | All applicable targets pass and every drop has owner words | B3, I1, I6 | Builder, integrator |
| S4 | instructions | All five splits pass G1 | I2 | Integrator |
| S5 | checklist | Evidence for every line within its stated scope | Section 4 and its section 5 IDs | Both |

## 3. Steps

1. CREATE THE CRATE
   Draw the actual PATTERN.md namespace tree for every target in the header. The domain example below uses
   `Cargo.toml` (exact contract dependencies and versions) and the `src` tree:

   ```text
   idiomatic-sh-ryo-<name>/                # the package that owns this concept
   ├── Cargo.toml                      # the crate's manifest: exact dependencies, why each is needed
   ├── benches/                        # benchmarks only; never built into the product
   │   └── performance.rs              # the crate's bench: every measured method at N and 4N
   └── src/                            # the crate's code, laid out by concept
       ├── lib.rs                      # re-exports the public items listed in api.txt
       └── <concept>/                  # one concept: why it is its own folder
           ├── interface.rs            # the trait the concept offers or needs
           ├── service.rs              # its one implementation, built through `new`
           └── types.rs                # the named types its signatures use
   ```

2. MOVE THE CODE (moves.tsv, N rows)

   | Source (rev:path:lines) | Destination | Change | What changes |
   |---|---|---|---|

   Left behind:

   | File or range | Why it stays behind |
   |---|---|

3. MATCH THE INTERFACE (api.txt, N lines)

   | Kind | Items | Count |
   |---|---|---|
   | Use cases | ... | n |
   | Ports | ... | n |
   | Factories | ... | n |
   | Must not be public | ... | n |

4. WIRE ITS DEPENDENCIES

   | Constructor | Takes | Composed by |
   |---|---|---|

   Never built by the crate itself: list. No flags: every behaviour is the adapter passed in.

5. WRITE THE TESTS (tests.tsv, N rows)

   Cover only this crate in its tests and fit.rs probe. Mock other crates' traits locally and create inputs locally.
   For each trait this crate implements, add the contract's checks crate as a dev-dependency and call its
   `<trait_snake>_cases!` as spec 5.5 names. If this crate is a contract crate, build its checks crate as spec 5.5
   gives (path, macro, promises table) and add the done-when line "every `_cases!` macro passes for every implementer
   named in 5.5". No crate exports test code, except a contract's `-test` checks crate, or has a Cargo feature for
   tests, including `fixtures`. No crate uses another crate's test code or test inputs, except that dev-dependency.

   Name the owning target for each carried, restated or new test. Quote the owner's authorization for each dropped
   row. For hot paths name the listing's borrowed accessor, allocation and zero-owned-cell tests, fixture sizes,
   expected allocation counts, cell-read totals and set crossings.

   | Source row and fate | Test and owning target or quoted drop | Proof and expected counts |
   |---|---|---|

6. PROFILE
   TAKES INSTRUMENTS: <constructors>
   POINTS: <point names and places>
   NOT MEASURED AT A POINT: <per cell / row / element / token places>
   SWAPPABLE PARTS: <every injected replaceable part in spec section 9 and its constructor>
   OWNS: <phase keys, named outcomes, node events and fields, stderr record and process-contract test>
   BENCH: <registered bench path for every public use case and service method via new, Off and local test data>
   Use the public constructor. Run at N and 4N. Expect ns-per-element, ns-per-element-4n and growth-percent.
   LANDING GATE: <step point> +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff
   DONE WHEN: I3, I4
   MAY IMPORT: <copy sheet IMPORTS including none; language crates use the language re-export of Instruments>

   Depend directly on measure only where the sheet consumes the kit directly. Verify enter/leave with a local recorder
   and named outcomes for every approved point. Cite G4–G6 symbol, dependency and install checks. For a phase owner,
   name its zero clock keys in CHECK_SESSION live and the metered readings for `CHECK_SESSION clocks`
   through RunClocksPort. For node counters name the ryo::node_counters run event, its runs and nodes fields,
   and the verifying test.

7. HOLD THE PERFORMANCE

   Copy each assigned gate-outcome.md 8.7 effect, or “none of its own”. Use same-window paired three-pass medians,
   each cell's noise floor and the additive store-byte floor. Include the applicable Root 7.3% gain and answer parity.
   For retained answers give the byte target, measuring command, done-when ID and responsible owner.

   | Upgrade, workload and metric | Baseline, target and floor | Owner, command and section 5 ID |
   |---|---|---|

   | Benchmark | What it proves | Check ID (section 5) | Who |
   |---|---|---|---|

8. TASTEMAKER

   | Crate/spec entry and target path | Rule/version, intent and glob | Old-path replacement, fixed violation ID |
   |---|---|---|

   Record section 5.15 status and check each entry and drafted rule against the installed tree (I7).

## 4. Checklist

| Line | This crate's pass condition | How to verify | Who |
|---|---|---|---|
| <one ID per row> | Scope, expected result and verdict | Command and ID or file:line | Builder / Integrator |

Expand every checklist ID. Use inapplicability only within the criterion's scope; cite its reason and profiling matrix.
For B3 name the sole listing owner and run `python3 checks/check-types.py` from $C (silent, exit 0). For G1 map
each benchmark to the listing item reached and the comparison. For G2 name the keys, events, fields and proving tests.

## 5. Done when

<!-- Each check is one table row: an ID, what it proves in plain words, the command, and what passing looks like.
     Paths are written with $C (the contracts folder) and $S (the evidence scripts folder), defined in BUILD.md, so
     commands stay short. Fill paths, targets and inputs before release. Place long commands below the table. -->

9. DONE WHEN:

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | Package and fit probe | see B1 below | Zero warnings and errors |
| B2 | Normalized public items | see B2 below | Silent comparison, exit 0 |
| B3 | Unit and integration tests | see B3 below | All pass in isolation, exit 0 |
| B4 | Workspace Clippy lints | see B4 below | Exit 0 |

Fill each command with the header's real manifest, package and listing library. Repeat per target. These examples
use table from its manifest directory.
B1 compiles tests/fit.rs with local mocks to check that this crate's listing composes, including bounds and lifetimes
erased by B2. The probe makes no assertions about another crate's behaviour.
A test that reaches a dependency stub fails B3. Inject a local mock and rerun before closing the builder bead.

```bash
# B1: compile all targets and features, including the fit probe.
RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-table --all-targets --all-features --offline
# B2: compare the public contract with the listing.
cargo public-api -p idiomatic-sh-ryo-table -sss > /tmp/ryo_table.api &&
  python3 "$C/checks/listing-diff.py" ryo_table /tmp/ryo_table.api
# B3: run all crate-owned tests in isolation, including doctests.
cargo nextest run -p idiomatic-sh-ryo-table --no-fail-fast &&
  cargo test -p idiomatic-sh-ryo-table --doc --offline
# B4: enforce the workspace lint settings.
cargo clippy -p idiomatic-sh-ryo-table --all-targets --all-features --locked -- -D warnings
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | Rerun carried, restated and new tests in the integrated tree | see I1 below | All pass, exit 0 |
| I2 | Paired G1 instructions | see I2 below | All five splits exit 0 |
| I3 | Per-crate profile | see I3 below | Writes by-crate.json, exit 0 |
| I4 | Every required measure | see I4 below | Silent, exit 0 |
| I5 | Joint stub workspace and all fit probes | see I5 below | Zero errors and warnings |
| I6 | Doctests | see I6 below | Exit 0 |
| I7 | Installed-tree Tastemaker entries | see I7 below | Exit 0, zero findings for target |

Fill package rows from the manifest in the integrated workspace. Give each other owning target its own row.
Run I2 in the gate environment with BUILD.md's C and S, the build-139 REFERENCE_IMAGES, candidate REV and IMAGES,
and a fresh TAG identifying that pair. The gate configuration pins the same CPUs for both arms. Compare the median
of three passes per arm. TOTAL and every non-std crate at or above 1% of baseline TOTAL must be within +0.2% Ir;
smaller crates and std count inside TOTAL. I5 uses the joint stub workspace generated from current listings and probes
by BUILD.md section 3; set STUB_MANIFEST to its workspace Cargo.toml. I7 starts at the integrated repository root.

```bash
# I1: run all owning unit and integration targets against the real crates.
cargo nextest run -p idiomatic-sh-ryo-table --no-fail-fast
# I2: create paired traces, regenerate the move map, then split and validate every workload with the same tag.
env PRICE_BASE_IMAGES="$REFERENCE_IMAGES" PRICE_PASSES=3 PRICE_ARMS=old,entry PRICE_COMPARE_TAG="$TAG" \
  python3 "$S/price-line-run.py" "$REV" "$IMAGES" cg fastapi dagster hono ripgrep root || exit 1
python3 "$C/checks/crate-map-from-moves.py" || exit 1
for project in fastapi dagster hono ripgrep root; do
  PRICE_BY_CRATE=1 MECH_PROJECT="$project" python3 "$S/price-root-split.py" "$TAG" || exit 1
done
# I3: collect the listed library's profile before checking outputs.
benchmark-collector profile crate:ryo_table --by-crate --observers all --out /tmp/ryo_table-profile
# I4: verify the same library in the collected profile.
python3 "$C"/checks/profiling.py outputs /tmp/ryo_table-profile --crate ryo_table
# I5: type-check the joint workspace with every compiled fit probe.
RUSTFLAGS=-Dwarnings cargo check --manifest-path "$STUB_MANIFEST" --workspace --all-targets --all-features --offline
# I6: run documentation tests in the package's real workspace.
cargo test -p idiomatic-sh-ryo-table --doc --offline
# I7: check the tree with the installed tree-built tm.
(cd crates/ryo && tm check)
```

Use the named profiles for each library in a grouped order. Replace ryo_table and its output folder together in I3/I4.
For each assigned gate and retention cell, add its concrete measuring row and expected figure from step 7.
For G4–G6 include the actual image symbol and installation checks from gate-nocopy.md section 8.

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `build-notes.md` beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| add work outside the agreed sheet and assigned upgrades, or remove a required contract |
| use `Option` in a public signature, a bare primitive, or any suppression (`#[allow]`, `#[expect]`, allowlist) |
| measure directly in engine code, or select behaviour by environment, boolean, mode or Cargo feature |
| touch another crate, the workspace manifest or lock, `main`, CI, or the contracts |
