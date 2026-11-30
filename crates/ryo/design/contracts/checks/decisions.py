#!/usr/bin/env python3
"""decisions.py [CONTRACTS_DIR]: one number per decision (bead ryo-fmx3.1.13.23.4.111 item a).

A decision's number is <crate>.<N>: <crate> is the crate's row in START.md, N its number in the crate's sheet.md
section 10 ("Decisions for the owner"). The crate's spec.md section "## 10. Decisions" (templates/spec.md: a table #,
Decision, Outcome, State, Why) says the same decisions, row N for sheet decision N; a crate with no spec.md yet (the
rewrite to the templates, bead ryo-fmx3.1.13.23.4.171.2) is read from its summary.md "Your decisions" list instead. This script
- fails (prints) when a sheet's section 10 is not numbered 1..n, or the spec's rows (or the summary's list) do not match it
  entry for entry;
- reads each decision's state from its spec row's State cell (Accepted, Made, Settled, Measured or Precondition; Open for
  one still open; any other word fails), or from its summary entry: accepted (an "Accepted 29 Nov" line, the owner's
  "accept all picks for now"), made ("Made 28 Nov"), settled ("Settled"), measured (a gate check, not a choice),
  precondition, else open;
- writes DECISIONS.md from the specs and summaries (its header kept), one section per crate, so each entry reads <crate>.<N> and
  starts with its state in brackets, after a generated "## State" section that counts the states and lists every open
  decision by number (PICKS 29 Nov, bead ryo-fmx3.1.13.23.4.118);
- writes the Decisions column of START.md's table (the count n and how many are open);
- fails when a `BLOCKED ON OWNER` line of a brief.md, moves.tsv or tests.tsv cites no `DECISIONS.md <crate>.<N>`, cites
  a number that does not exist, cites a decision that is no longer open, or cites another crate's decision without naming
  that crate's folder; a `DECIDED: DECISIONS.md <crate>.<N>` line must cite one that exists and is not open.
A dropped crate (its sheet.md starts `DROPPED`: inbound/describe, owner 29 Nov: "crate? delete both.") keeps its number,
so no later number moves; its DECISIONS.md section is one line, its decisions count in no state, its START.md row is gone,
and its own BLOCKED/DECIDED lines are not checked (a citation of its number fails).
Prints nothing when all agree."""
import os, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from spec_sections import section as spec_section, table_rows

ROOT = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FOLDERS = ["domain/table", "domain/tree", "domain/symbols", "domain/relations", "domain/operators", "domain/ryoql",
           "domain/plan", "domain/programs", "application/screen", "application/execute", "application/project",
           "outbound/language", "outbound/store", "outbound/cache", "outbound/corpus", "outbound/scheduler",
           "inbound/lint", "inbound/validate", "inbound/describe", "edges/sdk", "edges/cli", "languages", "benchmarks",
           "domain/measure"]  # PROFILING 29 Nov: the new crate takes the next number (24), so no number moves
ITEM = re.compile(r"^(?:\*\*)?(\d+)\.\s")
DROPPED = {c for c in FOLDERS if open(os.path.join(ROOT, c, "sheet.md"), encoding="utf-8").readline().startswith("DROPPED")}
fails = []


def section(lines, start):
    on, out = False, []
    for l in lines:
        if re.match(start, l):
            on = True
            continue
        if on and l.startswith("## "):
            break
        if on:
            out.append(l)
    return out


def summary_entries(lines):
    entries, cur = [], None
    for l in section(lines, r"^## Your decisions"):
        m = re.match(r"^(\d+)\.\s", l)
        if m:
            cur = [int(m.group(1)), [l]]
            entries.append(cur)
        elif cur and l.startswith("   ") and l.strip():
            cur[1].append(l)
        else:
            cur = None
    return entries


STATES = [("accepted", r"Accepted 29 Nov"), ("applied", r"Applied 29 Nov"),  # PROFILING 29 Nov: my pick applied after the owner's silence
           ("made", r"Made 28 Nov"), ("settled", r"Settled"),
          ("precondition", r"not a pick"), ("measured", r"Measured at the gate")]


SPEC_STATES = {"Accepted": "accepted", "Made": "made", "Settled": "settled", "Measured": "measured",
               "Precondition": "precondition", "Open": "open"}


def spec_entries(crate, text):
    """[(n, [line], state)] from spec.md section 10's table; a bad # or State cell is a failure."""
    out = []
    for cells in table_rows(spec_section(text, "## 10.")):
        if len(cells) < 5:
            fails.append(f"{crate}/spec.md section 10: row `{' | '.join(cells)[:80]}` has {len(cells)} cells, want 5")
            continue
        num, decision, outcome, word, why = cells[:5]
        if not num.isdigit():
            fails.append(f"{crate}/spec.md section 10: # `{num}` is not a number")
            continue
        if word not in SPEC_STATES:
            fails.append(f"{crate}/spec.md section 10: decision {num} State `{word}` is not one of " + ", ".join(SPEC_STATES))
        decision = decision.rstrip(".")
        joint = " " if decision.endswith(("?", ":")) else ": "
        line = f"{num}. {decision}{joint}**{outcome.rstrip('.')}**." + (f" Why: {why}" if why else "")
        out.append((int(num), [line], SPEC_STATES.get(word, "open")))
    return out


def state(ls):
    text = " ".join(l.strip() for l in ls)
    return next((s for s, p in STATES if re.search(p, text)), "open")


counts, sections, states = {}, [], {}
for i, crate in enumerate(FOLDERS, 1):
    if crate in DROPPED:
        counts[crate] = 0
        sections.append((i, crate, None))
        continue
    sheet = open(os.path.join(ROOT, crate, "sheet.md"), encoding="utf-8").read().split("\n")
    nums = [int(ITEM.match(l).group(1)) for l in section(sheet, r"^## 10\.") if ITEM.match(l)]
    if nums != list(range(1, len(nums) + 1)):
        fails.append(f"{crate}/sheet.md section 10: decisions numbered {nums}, want 1..{len(nums)}")
    spec = os.path.join(ROOT, crate, "spec.md")
    if os.path.exists(spec):
        page, read = "spec.md", spec_entries(crate, open(spec, encoding="utf-8").read())
    else:
        page = "summary.md"
        read = [(n, ls, state(ls)) for n, ls in
                summary_entries(open(os.path.join(ROOT, crate, "summary.md"), encoding="utf-8").read().split("\n"))]
    snums = [n for n, _, _ in read]
    if snums != list(range(1, len(nums) + 1)):
        fails.append(f"{crate}/{page}: decisions numbered {snums}, want the sheet's 1..{len(nums)}")
    counts[crate] = len(nums)
    entries = [(n, ls) for n, ls, _ in read]
    sections.append((i, crate, entries))
    for n, _, st in read:
        states[(i, n)] = st

# DECISIONS.md: keep the header (everything before the first "## "), regenerate the rest
dp = os.path.join(ROOT, "DECISIONS.md")
old = open(dp, encoding="utf-8").read().split("\n")
head = old[:next(k for k, l in enumerate(old) if l.startswith("## "))]
notes = {}  # a crate section's closing paragraph (lines after its list), kept
cur = None
for l in old:
    m = re.match(r"^## (\d+)\. (\S+)", l)
    if m:
        cur = m.group(2); notes[cur] = []; listing = True
        continue
    if cur and l.startswith("(") and l.rstrip().endswith(")"):
        notes[cur].append(l)
out = list(head)
tally = {s: 0 for s, _ in STATES}
tally["open"] = 0
for s in states.values():
    tally[s] += 1
opened = [f"{i}.{n}" for (i, n), s in sorted(states.items()) if s == "open"]
out += ["## State", "", f"{len(states)} decisions: " + ", ".join(f"{tally[s]} {s}" for s in tally) + ".",
        "Open: " + (", ".join(opened) if opened else "none") + ".", ""]
for i, crate, entries in sections:
    out.append(f"## {i}. {crate}")
    out.append("")
    if entries is None:
        out += ['Dropped 29 Nov (owner: "crate? delete both."; bead ryo-fmx3.1.13.23.4.131): the crate and the describe capability are gone, and its decisions with them; its number stays unused so no later number moves (the record is the folder, each file headed DROPPED).', ""]
        continue
    for n, ls in entries:
        first = re.sub(r"^(\d+)\.\s", lambda m: f"{m.group(1)}. [{states[(i, n)]}] ", ls[0], count=1)
        out += [first] + ls[1:]
    if notes.get(crate):
        out.append("")
        out += notes[crate]
    out.append("")
open(dp, "w", encoding="utf-8").write("\n".join(out).rstrip("\n") + "\n")

number = {c: i for i, c in enumerate(FOLDERS, 1)}
# START.md: the Decisions column
sp = os.path.join(ROOT, "START.md")
start = open(sp, encoding="utf-8").read().split("\n")
start = [l for l in start if not (re.match(r"^\| \d+ \| `([a-z/]+)` \|", l) and re.match(r"^\| \d+ \| `([a-z/]+)` \|", l).group(1) in DROPPED)]
for k, l in enumerate(start):
    m = re.match(r"^\| (\d+) \| `([a-z/]+)` \|", l)
    if m and m.group(2) in counts:
        cells = l.split(" | ")
        crate_no = number[m.group(2)]
        left = sum(1 for (a, _), s in states.items() if a == crate_no and s == "open")
        cells[3] = f"{counts[m.group(2)]} ({left} open)"
        start[k] = " | ".join(cells)
open(sp, "w", encoding="utf-8").write("\n".join(start))

# BLOCKED ON OWNER and DECIDED lines
for crate in FOLDERS:
    if crate in DROPPED:
        continue
    for fn in ("brief.md", "moves.tsv", "tests.tsv"):
        p = os.path.join(ROOT, crate, fn)
        for n, l in enumerate(open(p, encoding="utf-8"), 1):
            for hit in re.finditer(r"BLOCKED ON OWNER[^.;]*", l):
                text = l[hit.start():]
                if re.match(r"BLOCKED ON OWNER: none\b", text):
                    continue
                cites = re.findall(r"DECISIONS\.md (\d+)\.(\d+)((?: and \d+\.\d+)*)", text[:400])
                if not cites:
                    fails.append(f"{crate}/{fn}:{n}: BLOCKED ON OWNER cites no `DECISIONS.md <crate>.<N>`")
                    continue
                for a, b, more in cites:
                    for x, y in [(a, b)] + re.findall(r"(\d+)\.(\d+)", more):
                        x, y = int(x), int(y)
                        if not 1 <= x <= len(FOLDERS) or not 1 <= y <= counts[FOLDERS[x - 1]]:
                            fails.append(f"{crate}/{fn}:{n}: DECISIONS.md {x}.{y} does not exist")
                        elif states[(x, y)] != "open":
                            fails.append(f"{crate}/{fn}:{n}: BLOCKED ON OWNER cites {x}.{y}, which is {states[(x, y)]}")
                        elif x != number[crate] and FOLDERS[x - 1] not in text[:400] and FOLDERS[x - 1].split("/")[-1] not in text[:400]:
                            fails.append(f"{crate}/{fn}:{n}: cites {x}.{y}, another crate's decision ({FOLDERS[x - 1]}), without naming it")
            for hit in re.finditer(r"DECIDED: DECISIONS\.md (\d+)\.(\d+)((?: and \d+\.\d+)*)", l):
                for x, y in [(hit.group(1), hit.group(2))] + re.findall(r"(\d+)\.(\d+)", hit.group(3)):
                    x, y = int(x), int(y)
                    if not 1 <= x <= len(FOLDERS) or not 1 <= y <= counts[FOLDERS[x - 1]]:
                        fails.append(f"{crate}/{fn}:{n}: DECIDED cites DECISIONS.md {x}.{y}, which does not exist")
                    elif states[(x, y)] == "open":
                        fails.append(f"{crate}/{fn}:{n}: DECIDED cites DECISIONS.md {x}.{y}, which is still open")
for f in fails:
    print(f)
sys.exit(1 if fails else 0)
