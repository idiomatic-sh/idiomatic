# Final checklist re-check, every crate (29 Nov)

Beads: the crate's profiling bead ryo-fmx3.1.13.23.4.166.N (number in profiling-beads/<N>-<crate>.md) and the parent epic
ryo-fmx3.1.13.23.4. You did not write these pages; judge them fresh.

1. Read `REVIEW-CHECKLIST.md` (sections A to N, every line), `PATTERN.md`, `profiling.md`, `profiling-beads/BRIEF.md`
   and your crate's locked spec `profiling-beads/<N>-<crate>.md`.
2. For each crate in your scope, read `api.txt`, `sheet.md`, `summary.md`, `brief.md`, `moves.tsv`, `tests.tsv`.
3. Answer EVERY checklist line PASS or FAIL for the crate, citing the file:line that decides it. Script lines: run the
   script from the contracts folder (`python3 checks/<script>.py`, `python3 checks/profiling.py static <folder>/<crate>`)
   and PASS when it prints nothing for the crate.
4. Fix every FAIL inside your crates' own folders (tag `[changed: RECHECK 29 Nov: <line id>: ..]`), then re-answer.
   A FAIL that needs a shared file (PATTERN.md, REVIEW-CHECKLIST.md, tm-entries.md, checks/*, another crate's folder)
   you do NOT edit: report it with the exact change.
5. Owner rules, no exceptions ever: no Option in public signatures; no bare primitives; no check exemptions; DI through
   `new`; profiling is the injected `I: Instruments` kit (owner's design B, one kit with every tool, each slot real or
   a no-op), never local timing; primitive file names; move, don't redesign.
6. Product repo is read only: `git -C /workspaces/idiomatic-public-benchmark show|grep|log` at 2a207464c or
   f4ae3bd802. No Cargo in the product repo, no commits, no pushes, no rm with globs.
7. Write your result to `recheck/<folder>-<crate>.md`: one table row per checklist line (id, PASS/FAIL, file:line),
   then fixes made, then shared-file changes needed. A crate is PASS only if every line is PASS.

Final message: at most 8 lines: per crate PASS or the FAIL lines left; shared-file changes needed.
