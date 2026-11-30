# Brief: rewrite every document so it reads clearly (30 Nov)

Owner, 30 Nov, quoting START.md's opening paragraph: "this reads like a insane person wrote this" / "go through all
of the docs and write them in an articulate, readable way. dont include idiot details like how many crates were added on
what date" / "every. single. doc. fix them".

C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts. The full history is kept in git (evidence repository
commit 18caa5154), so nothing is lost by removing it from the pages.

## What every page must become

- **Say what is true now, once, plainly.** A reader with no context understands each paragraph on first reading.
- **Remove all history:** `[changed: ..]`, `[new: ..]`, `[was: ..]`, `[superseded: ..]`, `REVIEW 29 Nov: A6`, `PICKS`,
  `RECHECK`, `HANDOFF`, `FLAGS`, `SIMPLER`, `ADAPTERS`, round numbers, bead ids of the drafting work, "since 28 Nov", how
  many crates there were on which date, what a thing used to be called, which review found what. None of it.
- **Keep every current fact:** every rule, interface line, decision and its outcome, number, file path, command, perf
  figure, test name and prohibition. Shorten the words, never the content.
- **Owner quotes:** keep a quote only where it is the reason for a current rule, and keep it short (one line). Drop quotes
  about past rounds.
- **Structure:** a one-paragraph purpose at the top; headings; tables for anything repeated; short sentences; plain words
  (no internal jargon such as "PG 13", "K", "M48", "nf139" without saying what it is the first time, or better, in words).
- **Dates and ids:** only where they are data (build 139 = commit 2a207464c; a bead a builder must cite in BUILD.md and
  the briefs; a measurement window's time where the gate needs it).

## What scripts read: keep these exactly (run the checks; they must stay clean)

- `sheet.md`: the headings and order the template fixes (`## 1. Owns` .. `## 11. Not checked`), the `IMPORTS:` and
  `CROSSED:` lines, every quoted signature line ending `@<rev>:<path>:<line>` (check-quotes.py verifies each), section 10
  numbered 1..n.
- `summary.md`: the "Your decisions" list, entry N matching sheet section 10 decision N, each entry's state word that
  checks/decisions.py reads (`Accepted`, `Made`, `Settled`, measured, precondition). Keep those words; drop the dates
  around them where decisions.py allows (read its regexes first; if it needs "Accepted 29 Nov", keep exactly that).
- `api.txt`: one public item per line; keep machine tags `[derives: ..]` and `hand-written` (stub-workspace.py and
  listing-diff.py read them) and the origin tag each line must carry if a check requires it (read check-types.py,
  listing-diff.py, stub-workspace.py first); remove every history tag.
- `brief.md`: already clean; keep item numbers and labels that check-workorders.py and profiling.py read; just fix any
  prose that is still unclear.
- Anything a script in `checks/` parses: read the script before changing the file.

## Do not
- Do not run `checks/decisions.py` (it rewrites DECISIONS.md and START.md); only the shared-docs writer runs it, last.
- Do not move or rename files. Do not edit files outside your scope. No commits, no product-repo writes, no rm with globs.

## Check before finishing
From C: `for f in checks/check-*.py checks/leaks.py checks/dataflow.py checks/coverage.py; do python3 $f; done;
python3 checks/profiling.py static` must print no failure for your files. For crates: the cold stub compile is not
needed unless you changed api.txt beyond removing tags; if you did, run it per checks/stub-workspace.py (0/0, fresh target
dir, deleted after).

Final message, at most 6 lines: files rewritten, lines before and after, anything you could not simplify and why.

## STYLE (owner, 30 Nov: "write them in formal TRD style. use gherkin to explain cases. include code snippets for the contracts. for prcess, use numbered lists. use tables when enumerating things or concepts")

Every page is a formal technical requirements document (TRD):
1. **Header block:** title; one-paragraph Purpose; Scope (what is in, what is out); a Definitions table for every term the
   page uses that a newcomer would not know.
2. **Requirements:** numbered (`REQ-<area>-<n>`), each one sentence with MUST / MUST NOT / SHOULD, testable, with how it
   is verified.
3. **Contracts as code:** every interface the page describes is shown as a Rust snippet (the trait, its methods, the key
   types, the constructor), taken from api.txt, in fenced ```rust blocks. Prose explains only what the code cannot.
4. **Behaviour as Gherkin:** every case, rule or decision with observable behaviour is a `Feature` / `Scenario`
   (`Given` / `When` / `Then`) in fenced ```gherkin blocks, e.g. what a call returns, what a check rejects, what the
   gate passes or fails.
5. **Process as numbered lists:** every procedure (build steps, how to verify, how to integrate) is a numbered list.
6. **Tables** for every enumeration of things or concepts (crates, files, tests, metrics, decisions, rules, flags).
7. Script-read structure still wins where it applies (READABLE.md "What scripts read"): keep the sheet template headings,
   the IMPORTS/CROSSED lines, quote lines, the summary decision list and state words, brief item numbers and labels; put
   the TRD structure inside and around them.


## PROSE CHECK (owner, 30 Nov: "can you install vale.sh to enforce our docs?")
Vale 3.28.1 is installed (`vale` on PATH). Rules in `C/.vale/styles/Ryo/`: NoHistory, NoDates, NoOpenChoice, NoExemption
(errors), Plain and NoPastState (warnings). Run `python3 C/checks/prose.py` before finishing: it must print no line for your
files. `python3 C/checks/prose.py --warnings` shows the warnings too; clear those where they are real.
