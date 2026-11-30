# Build <crate>

<!-- TEMPLATE: brief.md. One per crate, at <folder>/<crate>/brief.md. How to build the crate.
     Agreed with the owner, 30 Nov 2026: "we will just use these forever".
     Rules:
     - The builder decides nothing: no "choose", "TBD", "builder decides", "to be decided", or "either ... or".
     - Processes are numbered lists; enumerations are tables; every done-when line is a command with its expected result.
     - File lists are written as `tree` prints them, every entry with a `# what and why` comment (vale enforces it).
     - Keep every heading below, in this order. Item numbers in section 3 and the labels in 3.6 are read by
       checks/check-workorders.py and checks/profiling.py.
     - No history, change tags or dates. Bead ids go in the header lines and section 0.
     Delete these comments when filling the template. -->

BEAD: <bead id>            WORKTREE: /workspaces/ryo-build/<crate>
BRANCH: claude/ryo-tree-<crate>            PR BASE: <the branch of the PR below>
CRATE: crates/ryo/crates/<layer>/idiomatic-sh-ryo-<name>  (library ryo_<name>)

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-<id> | this build (the BEAD line above) | open / closed |
| ryo-<id> | the spec this build follows (spec.md section 0) | closed |
| ryo-<id> | any follow-up found while building (one per item in build-notes.md) | open |

## 1. Inputs

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour |
| api.txt | the exact public interface (N lines) your built crate must equal |
| moves.tsv | every file or range to move, from where, and how it changes (N rows) |
| tests.tsv | every test that must pass (N rows) |
| ../../BUILD.md | the shared rules, the stubs, the lint settings, the PR stack |

## 2. Success criteria

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | compiles | 0 errors, 0 warnings | `RUSTFLAGS=-Dwarnings cargo check -p <pkg> --all-targets --offline` | Builder |
| S2 | interface | listing equals api.txt | `cargo public-api ... && python3 checks/listing-diff.py ...` | Builder |
| S3 | tests | every tests.tsv row passes | `cargo nextest run -p <pkg>` | Integrator |
| S4 | instructions | +0.2% or less vs build 139 | `price.py ...` | Integrator |
| S5 | checklist | A to N all PASS | section 4 | Builder, Integrator |

## 3. Steps

1. CREATE THE CRATE
   `Cargo.toml` (exact dependencies and versions; features: only the test-only `fixtures` if listed) and the `src` tree:

   ```text
   idiomatic-sh-ryo-<name>/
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

   | Test | Proves | Carried, restated or new |
   |---|---|---|

6. PROFILE
   TAKES INSTRUMENTS: <constructors>
   POINTS: <point names and places>
   NOT MEASURED AT A POINT: <per cell / row / element / token places>
   SWAPPABLE PARTS: <parts handed in>
   OWNS: <what the crate owns>
   BENCH: `benches/performance.rs`, every measured method at N and 4N
   LANDING GATE: <one line per per-step point: +0.2% instructions or less vs build 139, InstrumentsOff>
   DONE WHEN: <the check IDs in section 5 that prove the profiling, e.g. B4, I7, I8>
   MAY IMPORT: <Ryo crates, measure included>

7. HOLD THE PERFORMANCE

   | Perf gain | Where it lives | What it depends on |
   |---|---|---|

   | Benchmark | What it proves | Check ID (section 5) | Who |
   |---|---|---|---|

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|

## 4. Checklist

| Line | This crate's pass condition | How to verify | Who |
|---|---|---|---|
| A1 ... N59 | specific to this crate, or `n/a: <reason>` | command or file | Builder / Integrator |

## 5. Done when

<!-- Each check is one table row: an ID, what it proves in plain words, the command, and what passing looks like.
     Paths are written with $C (the contracts folder) and $S (the evidence scripts folder), defined in BUILD.md, so
     commands stay short. A command too long for one cell goes in the fenced block under the table, keyed by its ID. -->

9. DONE WHEN:

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check -p <pkg> --all-targets --offline` | exits 0 |
| B2 | the public interface equals api.txt | see B2 below | prints nothing |
| B3 | every test that touches no stub passes | `cargo test -p <pkg> --no-fail-fast` | none fail outside a stub |

```bash
# B2: list the built crate's public items and compare them with api.txt.
cargo public-api -p <pkg> -sss > /tmp/<lib>.api && python3 $C/checks/listing-diff.py <lib> /tmp/<lib>.api
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | every tests.tsv test passes against the real crates | `cargo test -p <pkg>` | exits 0 |
| I2 | instructions within +0.2% of build 139 (gate G1) | see I2 below | prints the crate within +0.2% |

```bash
# I2: instruction counts by crate on each gate workload, compared with build 139.
for p in fastapi dagster hono ripgrep root; do
  PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $S/price-root-split.py <crate>-gate
done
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
| use `Option` in a public signature, a bare primitive, or any suppression (`#[allow]`, `#[expect]`, allowlist) |
| read a clock, an environment variable or a cargo feature to change behaviour |
| touch another crate, the workspace manifest or lock, `main`, CI, or the contracts |
