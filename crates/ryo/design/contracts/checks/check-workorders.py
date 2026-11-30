#!/usr/bin/env python3
"""check-workorders.py [CONTRACTS_DIR]: review check I1 (REVIEW-CHECKLIST.md; bead ryo-fmx3.1.13.23.4.133). Owner: "when we
build we just follow instructions". Prints one line per open choice or non-command DONE WHEN line in any crate's work
order (`<namespace>/<crate>/brief.md`, `languages/brief.md`, `benchmarks/brief.md`; not the agent briefs in `briefs/`,
nor the blank form `templates/brief.md`), and nothing when every work order is clean (exit 1 on a failure, 0 when clean).

An open choice is a line holding, case-insensitively: `BLOCKED ON OWNER`, `builder decides`, `TBD` (as a word),
`to be decided`, `choose`/`chooses`/`choosing`, or `either ... or` within one sentence (outside the DO NOT item, where
"either A or B" forbids both; "either way" is not a choice).

A DONE WHEN line is each line of the `N. DONE WHEN:` item indented as an entry (continuation lines, indented deeper,
belong to the line above). It is a command when its first word runs something: a program in COMMANDS, a script by path
(`x/y.sh`, `./x`, `$VAR/x`), `(cd ...`, or `NAME=value` settings before one of those. Anything else ("at the gate: ...",
"the 45 frozen answers ...", "price-root-split.py by crate ...", "PRECONDITION: ...") is printed. A parenthetical
after the heading that names a path (`DONE WHEN (C = <dir>):`) is not a line. Only the first word is judged: prose in a
command's arguments is the reviewer's (checklist I1, Read part).

SCOPE-R1 29 Nov (scope review S9): the DONE WHEN item is two labelled halves, `BUILDER (..):` (run in the builder's
worktree against the generated stubs) and then `INTEGRATOR (..):` (run by bead .26 per layer); each label opens its own
list of command lines. Printed: a DONE WHEN without both labels, a BUILDER half with no command, and a BUILDER line that
needs what a stub worktree lacks (`tm check`, `cargo tree`, `cargo bench`, `nm`, `benchmark-collector`, a price, image,
window or landing-gate script).

TABLE FORM 30 Nov (templates/brief.md section 5; owner found the indented lists unreadable): under `9. DONE WHEN:` the
`### Builder checks` and `### Integrator checks` tables, `| ID | Proves | Command | Passes when |`, read by done_when.py.
Printed: a missing table, a Builder table with no row, a row without 4 cells, an ID (B1.. in Builder, I1.. in Integrator,
each once), a Proves or a Passes when; a Command that is neither a backticked command nor `see <ID> below`; a `see <ID>
below` with no fenced `# <ID>:` block; a command (the cell's, or its block's first line) whose first word runs nothing; a
Builder command a stub worktree cannot run; a block no row names. A brief with neither `### ... checks` heading is read in
the old form above, so briefs not yet converted stay green. `--plant` checks a known-good brief of each form (the template
filled by done_when.sample_brief, domain/table/brief.md) prints nothing, then plants one fault of each class in memory and
prints the classes it did not catch (exit 1 on a miss)."""
import glob, os, re, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import done_when
from done_when import is_command

ARGS = [a for a in sys.argv[1:] if not a.startswith("--")]
ROOT = ARGS[0] if ARGS else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OPEN = [
    (re.compile(r"blocked on owner", re.I), "BLOCKED ON OWNER"),
    (re.compile(r"builder decides", re.I), "\"builder decides\""),
    (re.compile(r"\bTBD\b"), "\"TBD\""),
    (re.compile(r"to be decided", re.I), "\"to be decided\""),
    (re.compile(r"\bchoos(e|es|ing)\b", re.I), "\"choose\""),
]
EITHER = re.compile(r"\beither\b(?!\s+way)[^.;]*?\bor\b", re.I)
ITEM = re.compile(r"^\s*(\d+)\.\s+([A-Z]{2,}(?:[ /][A-Z]{2,})*)\b")
HALF = re.compile(r"^(BUILDER|INTEGRATOR) \(")
STUBLESS = re.compile(r"\btm check\b|cargo (tree|bench)\b|\bnm --|benchmark-collector|price-|images\.sh|window-|landing-gate")


def close_done(rel, start, halves, out):
    """The split's checks once a DONE WHEN item ends (SCOPE-R1 29 Nov, S9)."""
    if start is None:
        return
    for half in ("BUILDER", "INTEGRATOR"):
        if half not in halves:
            out.append(f"{rel}:{start}: DONE WHEN has no `{half} (..):` half (scope review S9)")
    if "BUILDER" in halves and not halves["BUILDER"]:
        out.append(f"{rel}:{start}: the BUILDER half has no command")


def check(text, rel, out):
    table = done_when.parse(text)
    if table is not None:  # the table form (templates/brief.md section 5)
        for n, what in done_when.problems(table, STUBLESS):
            out.append(f"{rel}:{n}: {what}")
    section, done_indent, half, halves, start = "", None, None, {}, None
    lines = text.split("\n")
    for n, line in enumerate(lines, 1):
        m = ITEM.match(line)
        if m:
            if section == "DONE WHEN" or start is not None:
                close_done(rel, start, halves, out)
                start = None
            section = m.group(2).strip()
            done_indent, half, halves = None, None, {}
            if section == "DONE WHEN" and table is not None:
                section = "DONE WHEN TABLE"  # read by done_when above; only the open-choice scan runs on it
            elif section == "DONE WHEN":
                start = n
                rest = line.split("DONE WHEN", 1)[1].strip()
                rest = re.sub(r"^\([^()]*\)\s*:?$", "", rest).lstrip(":").strip()  # "(C = <dir>):" names a path
                if rest and not is_command(rest):
                    out.append(f"{rel}:{n}: DONE WHEN line is not a command: {rest[:120]}")
        elif section == "DONE WHEN" and HALF.match(line.strip()):
            half = HALF.match(line.strip()).group(1)
            halves[half] = []
            done_indent = None
        elif section == "DONE WHEN" and line.strip():
            indent = len(line) - len(line.lstrip())
            if done_indent is None:
                done_indent = indent
            if indent == done_indent and not is_command(line.strip()):
                out.append(f"{rel}:{n}: DONE WHEN line is not a command: {line.strip()[:120]}")
            elif indent == done_indent and half:
                halves[half].append(line.strip())
                if half == "BUILDER" and STUBLESS.search(line.strip()):
                    out.append(f"{rel}:{n}: a BUILDER line needs what a stub worktree lacks: {line.strip()[:100]}")
            elif indent < done_indent:
                close_done(rel, start, halves, out)
                start = None
                section = ""
        for rx, what in OPEN:
            if rx.search(line):
                out.append(f"{rel}:{n}: open choice ({what}): {line.strip()[:120]}")
        joined = line + " " + (lines[n] if n < len(lines) else "")  # a sentence may wrap onto the next line
        if section != "DO NOT" and (EITHER.search(line) or re.search(r"\beither\b", line, re.I) and EITHER.search(joined)):
            out.append(f"{rel}:{n}: open choice (\"either ... or\"): {line.strip()[:120]}")
    close_done(rel, start, halves, out)


def plant():
    """A known-good brief of each form prints nothing; one fault of each class, planted in memory, prints a line."""
    with open(os.path.join(ROOT, "templates", "brief.md")) as fh:
        new = done_when.sample_brief(fh.read())
    with open(os.path.join(ROOT, "domain", "table", "brief.md")) as fh:
        old = fh.read()
    b2 = "# B2: list the built crate's public items and compare them with api.txt.\n"
    b3 = "`cargo test -p pkg --no-fail-fast`"
    faults = {
        "table form: no Integrator table": new.replace("### Integrator checks", "### Integrator steps"),
        "table form: no Builder table": new.replace("### Builder checks", "### Builder steps"),
        "table form: a Builder table with no row": "\n".join(
            l for l in new.split("\n") if not l.startswith(("| B1 ", "| B2 ", "| B3 "))),
        "table form: a row without an ID": new.replace("| B1 |", "|  |", 1),
        "table form: a row with an empty Proves": new.replace("| B3 | every test that touches no stub passes |", "| B3 |  |"),
        "table form: a row with an empty Passes when": new.replace("| none fail outside a stub |", "|  |"),
        "table form: `see B2 below` with no block": new.replace(b2, "# B9: another block.\n"),
        "table form: a block whose first line is not a command": new.replace(
            b2 + "cargo public-api", b2 + "at the gate: cargo public-api"),
        "table form: a Command cell that is prose": new.replace(b3, "run the tests"),
        "table form: a backticked command that is not a command": new.replace(b3, "`the tests -p pkg`"),
        "table form: a builder check a stub worktree cannot run": new.replace(b3, "`cargo bench -p pkg`"),
        "table form: an Integrator ID in the Builder table": new.replace("| B3 |", "| I9 |"),
        "table form: an ID twice": new.replace("| B3 |", "| B1 |"),
        "table form: an open choice in a row": new.replace("| none fail outside a stub |", "| choose a pass |"),
        "old form: no INTEGRATOR half": old.replace("INTEGRATOR (", "AFTERWARDS ("),
        "old form: a DONE WHEN line that is not a command": old.replace(
            "      RUSTFLAGS=-Dwarnings", "      at the gate: RUSTFLAGS=-Dwarnings", 1),
    }
    missed = []
    for what, text in (("table form (templates/brief.md filled)", new), ("old form (domain/table/brief.md)", old)):
        out = []
        check(text, "plant/good", out)
        print(f"plant: known-good {what}: {'clean' if not out else 'PRINTED'}")
        for line in out:
            print(f"    {line}")
            missed.append(f"known-good {what} printed: {line}")
    for what, text in faults.items():
        out = []
        check(text, "plant/bad", out)
        print(f"plant: {what}: {'CAUGHT' if out else 'MISSED'}")
        for line in out:
            print(f"    {line}")
        if not out:
            missed.append(what)
    for m in missed:
        print(f"plant not caught: {m}")
    return 1 if missed else 0


def main():
    if "--plant" in sys.argv:
        return plant()
    out = []
    briefs = sorted(glob.glob(os.path.join(ROOT, "*", "*", "brief.md")) + glob.glob(os.path.join(ROOT, "*", "brief.md")))
    for path in briefs:
        rel = os.path.relpath(path, ROOT)
        if rel.startswith(("briefs/", "di-prototype/", "templates/")):  # templates/brief.md is the blank form
            continue
        with open(path) as fh:
            text = fh.read()
        if text.startswith("DROPPED"):  # not built (inbound/describe: "crate? delete both.")
            continue
        check(text, rel, out)
    for line in out:
        print(line)
    return 1 if out else 0


if __name__ == "__main__":
    sys.exit(main())
