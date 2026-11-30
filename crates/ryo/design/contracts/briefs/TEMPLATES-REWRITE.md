# Brief: rewrite every crate's docs to the two templates (30 Nov)

Owner, 30 Nov: "rewrite everything according to our tempaltes. NO SNOWFLAKES". Epic ryo-fmx3.1.13.23.4.171; your crate's
bead is listed in `bd show ryo-fmx3.1.13.23.4.171` (run from /workspaces/idiomatic).

C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts. History is in git (commit 2c3d32ccd); remove it from
the pages.

## For each crate in your scope

1. Write `C/<folder>/<crate>/spec.md` from `C/templates/spec.md`: every heading, in order, nothing added or renamed
   ("None." where a section is empty). Sources: the crate's summary.md, sheet.md, api.txt, tests.tsv, perf-gains.tsv,
   flags-audit.md, profiling-beads/<n>-<crate>.md, recheck/<crate>.md, DECISIONS.md.
   - Section 0 Beads: this crate's spec bead (its .171.N bead) and its build bead (ryo-fmx3.1.13.23.5.N, see BUILD.md).
   - Section 6 Requirements: REQ-<CRATE>-N, where N is the promise number that tests.tsv cites as `[promise N]` (keep the
     numbers; a promise that no test cites still gets its number).
   - Section 10 Decisions: one row per sheet section-10 decision, same numbering, the State column one of Accepted, Made,
     Settled, Measured, Precondition (no dates).
2. Rewrite `C/<folder>/<crate>/brief.md` from `C/templates/brief.md`: every heading in order; header lines BEAD (the build
   bead), WORKTREE, BRANCH, PR BASE, CRATE; section 0 Beads (build bead, spec bead, follow-ups). Keep every current fact of
   the current brief. Keep the item lines `6. PROFILE` (its seven labels plus LANDING GATE and MAY IMPORT, no code block
   inside it), `9. DONE WHEN:` with BUILDER and INTEGRATOR halves, and `10. DO NOT:` exactly as templates/brief.md places
   them (check-workorders.py and profiling.py read them).
3. Delete `summary.md` (spec.md replaces it) only after the script bead (.171.2) has moved decisions.py and
   tests-coverage.py to spec.md; until then leave summary.md in place.
4. `sheet.md` stays as the evidence file: remove history tags and dated notes only; keep its template headings, the
   IMPORTS/CROSSED lines, every `@rev:path:line` quote, section 10 numbering and the `### 5t.` **Files** paragraph exactly.
5. `api.txt`: remove history tags only (`[changed: ..]`, `[new: ..]`, `[main]`, `[perf]` etc.); keep `[derives: ..]`,
   `[FILE ..]`, `hand-written`, `  -- ` dropped markers, `-- SURFACE private:`, `@` quotes, the header line and the `#`
   section heads. The tool `/tmp/claude-1000/-workspaces-idiomatic/3d52d4bd-d543-48d6-87bb-d5a9b9b3e779/scratchpad/apitags.py`
   strips tags and verifies against git HEAD.
6. `moves.tsv` and `tests.tsv`: do not edit (a digest and several checks read them).

## Script-read constraints (from the writers who read the checks)
- `leaks.py` scans every fenced block in spec.md and sheet.md: no language name, linter name, rule code or benchmark path
  in any code block (prose may name them where the crate is benchmarks).
- `check-workorders.py`: no "choose", "TBD", "builder decides", "to be decided", "either .. or" anywhere in a brief.
- `profiling.py`: the `6. PROFILE` item stops at any ``` line.

## Finish
Run from C: `for f in checks/check-*.py checks/leaks.py checks/dataflow.py checks/coverage.py checks/templates.py; do
python3 $f; done; python3 checks/profiling.py static` (templates.py arrives with bead .171.2; if it is not there yet, wait
for it). Every line clean for your crates. Do not run decisions.py (the shared writer runs it last). No commits, no rm with
globs. Close nothing.

Final message, at most 8 lines: per crate, spec.md and brief.md written, summary.md deleted or not, checks.


## PROSE CHECK (owner, 30 Nov: "can you install vale.sh to enforce our docs?")
Vale 3.28.1 is installed (`vale` on PATH). Rules in `C/.vale/styles/Ryo/`: NoHistory, NoDates, NoOpenChoice, NoExemption
(errors), Plain and NoPastState (warnings). Run `python3 C/checks/prose.py` before finishing: it must print no line for your
files. `python3 C/checks/prose.py --warnings` shows the warnings too; clear those where they are real.

## ONE COMMAND (owner, 30 Nov: "you can also add markdownlint" / "run both via asymptote runner")
markdownlint-cli2 0.24.1 is installed (config `C/.markdownlint-cli2.jsonc`: 120-character lines outside tables and code,
blank lines around lists and fences, a language on every fence, consistent table columns). Finish by running, from C:
`asymptote check --root . --groups docs,contracts`. Your crates must add no failure: vale (`checks/prose.py`), markdownlint,
templates (`checks/templates.py --strict`) and every contract check. `markdownlint-cli2 --fix <file>` fixes the mechanical
rules; fix the rest by hand.

## ITEM NUMBERS (fixed)
MD029 (ordered-list numbering) is off: `6. PROFILE`, `9. DONE WHEN:` and `10. DO NOT:` are fixed labels, written plainly as
in templates/brief.md (restored). `markdownlint-cli2 --fix` no longer renumbers them; if a brief was renumbered by an earlier
--fix, restore 9. and 10.

## LONG LINES (decided)
MD013 (120 characters) applies to briefs too: no exemption. Wrap long PROFILE label lines and DONE WHEN commands onto
continuation lines indented deeper than the line they continue; check-workorders.py and profiling.py already join those.
A shell command wraps with a trailing ` \` where it must stay one command when copied.

## NEVER RUN --fix GLOBALLY
A global `markdownlint-cli2 --fix` renumbered every brief and turned BUILD.md's tsv rows' tabs into spaces. Run `--fix` only
on the files in your own scope, by name (`markdownlint-cli2 --no-globs --fix <folder>/<crate>/spec.md`: without `--no-globs` the config's globs are added and --fix rewrites every page). Tab-separated rows live in
```tsv fences (MD010 ignores them).

## NO FACT LOST (owner, 30 Nov: "i didnt ask you to throw away your scoping, i asked to you to scrub useless commentary")
Removing commentary must never remove a fact. `python3 C/checks/facts.py --crate <folder/crate>` lists every fact token
(identifier, path, command, point name, number with a unit, mechanism id) that was on your crate's pages before the rewrite
(git 18caa5154) and is on none of them now. For each line it prints, either:
1. put the fact back where it belongs (spec.md, brief.md or sheet.md), stated as a current fact, or
2. if it truly was history only (an old name, a superseded figure, a review's finding that is no longer true), add a row to
   `C/rewrite-ledger/<folder>__<crate>.tsv`: `token<TAB>history<TAB>why it is no longer a fact`.
Your crate is not done until `facts.py --crate` prints nothing. A reviewer will audit every ledger row; a fact marked
history to make the check pass is a failure.

## WHAT TO KEEP, WHAT TO DROP (owner, 30 Nov: "some facts we do wwant to get rid of. like i dont need to know how many crates existed what day to the next. the purpose of these is to tell us what to do it's not a history lesson.")
The test for every token facts.py prints: **does a builder or reviewer need it to know what to do, what to hit, or why a
rule stands?**
| Keep (put it on the page) | Drop (one ledger row, `history`) |
|---|---|
| an interface, type, file path, command, point name | how many crates or items existed at some point |
| a number the build must hit or the gate compares (build 139 figures, floors, bars) | a figure from an earlier measurement the gate no longer uses |
| a mechanism that must not change, and the gain it carries | which review or pass found or changed something |
| the reason a decision or rule stands, in one line | an old name, an earlier draft's shape, a superseded plan |
| a test name, a source path and line a move reads | counts before/after a recount; dates; bead ids of drafting work |
Ledger rows may group: one row per kind of history with the tokens listed in the why column is fine.
