# Brief: rewrite each crate's brief.md into a clean, step-by-step build page with its checklist (29 Nov)

Owner, 29 Nov: "you need to have crystal clear instructions for each crate we implement. where is thr checklist?" / "we did
all of this heavy lifting up front to ensure that the build would be easy and yuou've just glossed voer that".

C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts. The current `brief.md` files are correct but unreadable:
every line carries `[changed: ..]` history tags, items run together, and the checklist the crate was reviewed against is
not on the page. The history is kept in git (commit d35663aa4 of the evidence repository); do not carry it into the new page.

## For each crate in your scope, rewrite `C/<folder>/<crate>/brief.md` as exactly this page

```
# Build <folder>/<crate>

BEAD: ryo-fmx3.1.13.23.5.<n>            WORKTREE: /workspaces/ryo-build/<crate>
CRATE: crates/ryo/crates/<layer>/idiomatic-sh-ryo-<name>      (package idiomatic-sh-ryo-<name>, library ryo_<name>)

## What you are building
3 to 6 plain sentences from summary.md: what the crate owns, who calls it, what it is handed through `new`.

## Success: the crate passes when every row holds
| Criterion | Measure | Pass | Checked by | When |
|---|---|---|---|---|
One row each for: compiles clean; public interface equals api.txt; every tests.tsv test passes; checklist A-N all PASS;
findings identical to build 139 (where the crate affects findings); and EVERY PERFORMANCE CRITERION this crate answers for,
with the number: instructions in this crate and the program total against build 139 (+0.2% or less, G1, with the
workloads); allocator calls (G3); each bar-table cell it carries (cell name, build 139's value, the noise floor, the pass
rule from gate-outcome.md); per-step seams' landing-gate lines; expected improvements with their figure, or "none of its
own". Every figure from gate-outcome.md, gate-nocopy.md and the old brief's PERF TO HOLD, cited (file:line or row).

## Before you start
- Read: api.txt (the interface you must produce, N public lines), sheet.md sections you need (name them), BUILD.md step 3.
- Your dependencies are the generated stubs (BUILD.md step 3); list the Ryo crates you import and the outside crates with
  versions.

1. CREATE THE CRATE
   Cargo.toml: dependencies exactly (Ryo crates, outside crates and versions, dev-dependencies, features: none except the
   test-only `fixtures` where the work order has it). The src tree to create, as a tree, every file named by its primitive.
2. MOVE THE CODE (moves.tsv, N rows)
   A table grouped by destination concept: source (rev:path:lines) -> destination, kind (path-only / signature / rewritten /
   restored-main / from-branch / new), and in plain words what changes. Then LEFT BEHIND: each file or range and why.
   Every moves.tsv row must be accounted for (state the count per kind; it must sum to the row count).
3. MATCH THE PUBLIC INTERFACE (api.txt, N lines)
   What is public, grouped (use cases, ports, factories, types), the counts, and the items that must NOT be public.
4. DEPENDENCY INJECTION AND NO FLAGS
   a) A table: | Constructor / factory | What it is handed (each collaborator, its trait, the `I: Instruments` adapter) | Who
      calls it (the edge that composes it) |. Generic, never `dyn` on hot paths.
   b) What this crate must NEVER build or reach for itself (a store, a scheduler, a clock, another crate's service, a
      global/static, a singleton): each is handed in through `new` (PATTERN.md section 7; DI checks check-di.py, no-exemptions).
   c) NO CONFIG FLAGS: behaviour is chosen only by which adapter is passed in. State for this crate: no cargo feature (only
      the test-only `fixtures` where listed), no environment read, no mode/boolean argument that picks an algorithm, no
      cfg switch. List every flag build 139 had in this code and what replaced it (flags-audit.md rows F1-F17 that touch
      this crate, the VEC_*/RYO_* switches left behind) and the swappable parts it takes instead.
   d) Measuring: the measuring points by name, where each sits, and where there is deliberately no point
      (per cell/row/element/token). Default compositions pass `InstrumentsOff`.
5. WRITE THE TESTS (tests.tsv, N rows)
   carried / restated / new counts, then each test by name grouped by what it proves.
6. HOLD THE PERFORMANCE
   A table: | Perf gain it carries (perf row, what it is) | Where it lives in this crate | What in the interface it depends on |
   (from sheet.md section 7 / perf-gains.tsv), then the mechanisms it must not change (mechanisms.md ids), then how each
   perf criterion of the Success table is measured (the exact command and workload, Builder or Integrator).
6b. THE BENCHMARKS THAT PROVE IT
   A table: | Benchmark | What it proves for this crate | Command | Pass | Builder or Integrator |. Include every one that
   covers the crate (sheet.md section 8 "Benchmarks that cover it", benchmarks/sheet.md, perf-gains.tsv): the crate's own
   `benches/performance.rs` (divan, every metered method at N and 4N, its Asymptote lock); a language's provider bench;
   the linter parity benches (Ruff 12,770 cases / Oxlint / Clippy scores via `benchmark-collector bench ...` and
   three-scores.py) where the crate affects findings; the 12-workload findings check (short-check.sh); the bar-table
   windows (window-nine.sh, quiet-nine, startup-nine, window-warm) for the cells the crate answers for; price-line
   instruction counts by crate; the allocation tests. Each with its exact command and pass rule, cited.
7. TASTEMAKER ENTRIES
   The entries that hold this crate (from tm-entries.md), one line each.
8. CHECKLIST: verify every line before you say done
   A table: | # | Check (REVIEW-CHECKLIST.md wording, shortened) | How you verify it for this crate (the command, or the exact
   file and thing to look at) | Builder or Integrator |. Every line A1..N* of REVIEW-CHECKLIST.md appears: applicable lines
   with their verification, others as `n/a: <reason>`. Take the reason and the verification from this crate's
   recheck/<folder>-<crate>.md where it exists.
9. DONE WHEN
   BUILDER (in your worktree, against the stubs; these and only these finish the bead):
      <command>   <expected result>
   INTEGRATOR (bead .26 runs these when the crate joins; not yours):
      <command>   <expected result>
10. DO NOT
   One line each.
```

## Rules for the rewrite

- **Lose no instruction.** Every command, row count, file, path, perf figure, Tastemaker entry, decision and prohibition in the
  old brief must be in the new page (the old brief is the source; moves.tsv, tests.tsv, api.txt, sheet.md and recheck/ fill
  gaps). Compare before you finish: every command of the old DONE WHEN appears in the new one; the move and test counts
  equal the tsv row counts.
- **No history.** No `[changed: ..]`, `[new: ..]`, `REVIEW 29 Nov`, bead ids of the drafting work, owner quotes about past
  rounds. The current instruction only.
- **Plain words, short lines, tables for anything repeated.**
- **No open choice** (checks/check-workorders.py fails on "choose", "TBD", "either .. or", "builder decides"). Keep item 9's
  form `9. DONE WHEN:` with BUILDER and INTEGRATOR halves exactly as check-workorders.py reads them (read its header first).
- Write only your crates' `brief.md`. No commits, no product-repo writes, no rm with globs.

After your crates: run `python3 C/checks/check-workorders.py C` and `python3 C/checks/check-files.py C`; both must print no
line for your crates.

Final message, at most 6 lines: per crate, written, moves and tests counts, checklist lines applicable / n/a, anything you
could not place.
