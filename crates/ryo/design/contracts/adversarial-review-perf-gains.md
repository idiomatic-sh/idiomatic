# Adversarial review: perf-gains.tsv (bead ryo-fmx3.1.13.23.4.74, 28 Nov)

Reviewer: a fresh agent; I wrote nothing in the inventory. Brief: `briefs/adversarial.md`. For this output, every live row
was checked four ways: its figure against the cited line, its files and commits on TIP 2a207464c (`git ls-tree`,
`merge-base --is-ancestor`), its crate against the revised sheets' section 7 and review.md lines 121-126, and its
`depends_on_in_the_interface` against every drafted api.txt above `# NO LONGER PUBLIC`. Every changed cell ends `[ADV]`.

Counts after the fix: 57 rows (54 + 3 added): 48 live, 2 parked, 7 lost. Every cited `file:line` (117 before, 131 after) was
re-read; each holds its figure, except row 54's, fixed below. All 114 distinct files the live rows name exist at TIP.
The parked rows' files exist at their commits (89d13a19e: 5 of 5; ba657e79b: 3 of 3).

## Blocking (fixed in the TSV)

1. **Row 54 measured the wrong change.** "dagster peak 1,257.5 -> 480.1 MiB" (WINDOW-RESULT.md:38) is builds 73 -> 79,
   and its drop is the cross-file branch: build 77 -> 78 alone is 1,245.4 -> 477.0 (`engine/STATE.md:9300`, row 7).
   The budget's own figure is on record: "peak at ten workers down 7 to 10% (fastapi 997 -> 933 MiB; dagster 3,140 ->
   2,829 ..." (`engine/STATE.md:9319`, `:9320`), commit 2bb45169a. Fixed: measured, source, commit. Sheets that repeat
   the old figure: see "Needs other sheets".
2. **depends_on named almost nothing a listing offers.** 46 of the 47 live or parked cells were prose ("one crossing per
   file", "columns lent without a copy"); no builder could check them against an api.txt. Rewritten to name items:
   `ryo_plan::LowerUseCase::lower(LowerRequest { packs, .. })`, `Programs::cut`, `ryo_execute::ScanFile.observe`,
   `ryo_store::Stores::worker(WorkerCount)` and so on. Checked by script: every `ryo_*::Item`, `Type::member` and
   `Type.field` in the column is on a listing (0 unknown).
3. **Row 4: wrong crate and wrong commit.** The crate said `application/project`; the project sheet says "this crate
   never builds an environment" (sheet section 7). The draft keeps the gain through `WalkEngine::uses_project()` (language
   api) and `ScanFile.observe: Option<&dyn FileProject>` (execute api.txt:51), set by lint, with the environment on the
   corpus side. 4d46c2f80 is not a tip ancestor; the fix landed as 28d727a1c (build 112, f8280bd2f; bead notes 05:58).
   `takes_environment` is also called from `sdk/.../session/entry.rs` at TIP: added to the files.
4. **Rows 17 and 19 cited commits the tip does not contain.** db28b15d9 (row 17) is a prototype "in the benchmark's
   linked copy" (`engine/STATE.md:7056`-`:7057`); the product's rounds are 567805accc (11-26), never measured on their own, and
   the prototype's 29.013 -> 25.541 had one of three pairs slower (+5.729). da4a3a9dc (row 19) is a "(trial)"; the tip
   carries 9647854620 and the 11-24 commits on `check_session/pairs.rs`. Both rows now say so.
5. **Row 37's crate named `edges/sdk`**, which names no allocator (SDK sheet section 7, `git grep` at TIP); the
   allocator is in the command line, the benchmark and Tastemaker's main. Replaced with `outbound/store; domain/operators;
   edges/cli` (the pools are the store's, the per-file buffers operators' `FileBuffers`).
6. **27 crate cells narrower than the sheets that carry the row** (review.md 121-126 lists the multi-crate rows). Aligned:
   3, 6, 7, 8, 9, 10, 12, 13, 14, 19, 20, 22, 23, 24, 25, 31, 32, 35, 38, 39, 41, 50, 52, 53, 54 and 4, 37 above. Rows 38
   and 41 now lead with `domain/operators`: the screen sheet disowns 38 ("execute's, not this crate's") and both the
   execute and operators sheets put the `Gate` and flat per-node data in `PhysicalPlan`/`RunUseCase::run`.

## Gains the draft loses or cannot yet keep (recorded in depends_on; not fixable in this file)

- **Row 18** (peak 1,845 -> 1,510 MiB): the memory half is the packed, sendable answer table. No listing has it
  (store sheet decision 4 (d); the table sheet says "has no line here yet"). As drafted the gain is not carried.
- **Row 23** (project 29.306 -> 3.565): the subject restriction needs plan's subject column and operators' node
  restriction (project sheet R7, R9); neither is on a listing.
- **Row 35**: the screen needs each node's call and inputs from `PhysicalPlan`; `summary` and `gate` are listed, the
  call and inputs are not (screen sheet section 7).
- **Row 12**: blocked by execute decision 8 (the fill writes into the store `FileBuffers` holds).
- **Rows 5, 25, 33**: carried only through table lines marked UNPROVEN (the spike failed: +0.49% against +0.2%).
- **Row 3**: the room is `Demand` on `FactSource::fill`; "a filler may leave an undemanded field at its default" is on
  the language sheet, not on a listing line.
- **Row 20**: the plan sheet records a loss, not measured: the tip's per-reader merge of `Base` steps bound to one
  host table.

## Not blocking (fixed)

- Row 1: the build 139 gate was quiet only for start-up and ten workers (`gates.tsv:3`, last column); the tm
  one-worker pair is loaded. Said so.
- Row 9: VISIT.md:42 is visit-v4 against build 59, adjacent runs at load 6.5-8. Said so.
- Row 10: the blake3 call counts are on `engine/STATE.md:8866`, not 8865. Source added.
- Row 13: "3.619 -> 1.380" read as a gain over time; it is tip against prototype at ten cores (`:9815`-`:9816`, "the
  prototype ... in brackets"). Reworded.
- Row 35: TABLE.md 537 -> 544 is round 44 -> 49 quiet; rounds 45-48 also carry onepass, keyed reads and column
  kernels. The django figure is not this change alone. Said so.
- Row 46: `ProjectUseCase` is on no listing; it is `ryo_project::CrossFileUseCase` now.

## Gains missing from the inventory (added as rows 55-57)

- **55** literal include lists probe the sorted inventory; prefix ranges (2fd0b6d686, then the admission batch
  7e93d8be1; in the SDK's `call_cache.rs:55`, `:161` at TIP): rule checks and path selection 1.879 -> 0.976 CPU-s
  (`engine/STATE.md:6746`-`:6747`), live admission 2.600 -> 1.812 for the batch (`:7134`). The corpus sheet had flagged
  it. Kept by `PathGlobsUseCase::select` over a sorted listing.
- **56** pack c57 -> c62: heavy rules start from a cheap decisive provider-fact test; suppression once per file. Dagster
  15.17 -> 13.21 (`:4902`), UP034 0.250 -> 0.000 (`:4907`), suppression 2.651 -> 0.680 (`:4905`); c62 itself was
  slower than c61 (`:4911`). Named by MECHANICS.md ("FOUR WINS"). The texts changed since (26c8e7d61d).
- **57** linter images end without dropping the session (5bbe8db81): -141.4 M instructions, -0.74% on fastapi
  (`build/one-engine/WORKERS-PRICE.md:57`). `Linter::retire` is gone; `exit_process` stays (`lint_image/main.rs:209`).

Considered and not added: the plan sheet's literal interning (ec4081a6bf and three more) and the ryoql sheet's
bdd9c5fc54 (neither has a figure); 5b0721ebc, only viable certificate witnesses (not re-measured since build 73,
KEEP-REJECT good part 6); round 56's five commits (dagster 13.68 -> 12.77, TABLE.md:561: one figure for five changes);
the pair-decision follow-up cca973a9f (real check 63.823 -> 35.542, `:6486`, against a base before row 21, so it
mixes rows 19 and 21); the admission batch's other six cuts (host-table identity, delivery, 23 MB of duplicate bytes:
they belong to rows 10, 18 and 50, and the figure is the batch's). TRUNK-HISTORY.tsv and gates.tsv record no other
gain: builds 120-139 are moves and deletions (tm one worker 20.640 -> 20.668 at build 138).

## Needs other sheets (not edited here)

- Row 54's figure is repeated as "dagster peak 1,257.5 -> 480.1 MiB" in `outbound/scheduler`, `outbound/store`,
  `edges/sdk` and `domain/table` section 7: replace with the ten-worker 7-10% figure (`engine/STATE.md:9319`).
- Every sheet that says "54 rows" (execute, programs, plan, describe, validate, the table sheet) and INDEX.md ("54
  changes"): now 57.
- `outbound/corpus` section 7: its "not in perf-gains.tsv" row is now row 55.
- `outbound/store`: a listing line for the packed, sendable table (row 18), or the sheet says the gain is dropped.
- `application/project`, `domain/plan`, `domain/operators`: the subject column and node restriction (row 23).
- `domain/operators`: lend each node's call and inputs (row 35).
- `outbound/language`: a listing doc line that a filler may skip undemanded fields (row 3).
- `languages`, `domain/relations`: carry row 56 (rule text over provider facts, as rows 31 and 45).
- `benchmarks`: rows 55-57 have no tool row in its measurement table (55: the Tastemaker check's admission counter;
  56: the Python CPU cell; 57: Callgrind).

## Checks

`check-quotes.py`: 1,609 quotes, 0 failures. `check-types.py`: 578 types, 0 defined twice. `check-graph.py`: 21 sheets,
0 failures. This file and the TSV hold no `@REV` quotes, so the checks are unchanged by this review.
