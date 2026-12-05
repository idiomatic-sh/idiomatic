#!/usr/bin/env python3
"""decisions.py [CONTRACTS_DIR]: one number per decision (bead ryo-fmx3.1.13.23.4.111 item a).

A decision's number is <crate>.<N>: <crate> is the crate's row in START.md, N its number in the crate's sheet.md
section 10 ("Decisions for the owner"). The crate's spec.md section "## 10. Decisions" (templates/spec.md: a table #,
Decision, Outcome, State, Why) says the same decisions, row N for sheet decision N. This script
- fails (prints) when a sheet's section 10 is not numbered 1..n, or the spec's rows do not match it entry for entry;
- reads each decision's state from its spec row's State cell (Accepted, Made, Settled, Measured or Precondition; Open for
  one still open; any other word fails);
- writes DECISIONS.md from the specs (its editorial header from index_pages.py), one section per crate, so each entry reads <crate>.<N> and
  starts with its state in brackets, after a generated "## State" section that counts the states and lists every open
  decision by number (PICKS 29 Nov, bead ryo-fmx3.1.13.23.4.118);
- writes the Decisions column of START.md's table (the count n and how many are open);
- fails when a `BLOCKED ON OWNER` line of a brief.md, moves.tsv or tests.tsv cites no `DECISIONS.md <crate>.<N>`, cites
  a number that does not exist, cites a decision that is no longer open, or cites another crate's decision without naming
  that crate's folder; a `DECIDED: DECISIONS.md <crate>.<N>` line must cite one that exists and is not open.
A dropped crate (its sheet.md starts `DROPPED`: inbound/describe, owner 29 Nov: "crate? delete both.") keeps its number,
so no later number moves; its DECISIONS.md section is one line, its decisions count in no state, its START.md row is gone,
and it has no brief.md, moves.tsv or tests.tsv to check (a citation of its number fails).
Prints nothing when all agree."""
import os, re, sys, textwrap
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from spec_sections import section as spec_section, table_rows

ROOT = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
from index_pages import DECISION_HEADER, START_HEADER, START_FOOTER, SUMMARIES, wrap_tables
from contract_folders import FOLDERS, ACTIVE
ITEM = re.compile(r"^(?:\*\*)?(\d+)\.\s")
DROPPED = set(FOLDERS) - set(ACTIVE)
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


SPEC_STATES = {"Accepted": "accepted", "Made": "made", "Settled": "settled", "Measured": "measured",
               "Precondition": "precondition", "Open": "open"}


def spec_entries(crate, text):
    """[(n, [line], state)] from spec.md section 10's table; a bad # or State cell is a failure."""
    out = []
    for cells in table_rows(spec_section(text, "## 10.")):
        if len(cells) != 5:
            fails.append(f"{crate}/spec.md section 10: row `{' | '.join(cells)[:80]}` has {len(cells)} cells, want 5")
            continue
        num, decision, outcome, word, why = cells[:5]
        if not num.isdigit():
            fails.append(f"{crate}/spec.md section 10: # `{num}` is not a number")
            continue
        if not decision or not outcome:
            fails.append(f"{crate}/spec.md section 10: decision {num} lacks a question or outcome")
        if word not in SPEC_STATES:
            fails.append(f"{crate}/spec.md section 10: decision {num} State `{word}` is not one of " + ", ".join(SPEC_STATES))
        decision = decision.rstrip(".")
        joint = " " if decision.endswith(("?", ":")) else ": "
        line = f"{num}. {decision}{joint}**{outcome.rstrip('.')}**." + (f" Why: {why}" if why else "")
        out.append((int(num), [line], SPEC_STATES.get(word, "open")))
    return out


counts, sections, states = {}, [], {}
for i, crate in enumerate(FOLDERS, 1):
    first = open(os.path.join(ROOT, crate, "sheet.md"), encoding="utf-8").readline()
    if first.startswith("DROPPED") != (crate in DROPPED):
        fails.append(f"{crate}/sheet.md: dropped marker disagrees with the canonical inventory")
    if crate in DROPPED:
        counts[crate] = 0
        sections.append((i, crate, None))
        continue
    sheet = open(os.path.join(ROOT, crate, "sheet.md"), encoding="utf-8").read().split("\n")
    nums = [int(ITEM.match(l).group(1)) for l in section(sheet, r"^## 10\.") if ITEM.match(l)]
    if not nums:
        fails.append(f"{crate}/sheet.md: empty or missing section 10")
    if nums != list(range(1, len(nums) + 1)):
        fails.append(f"{crate}/sheet.md section 10: decisions numbered {nums}, want 1..{len(nums)}")
    page, read = "spec.md", spec_entries(crate, open(os.path.join(ROOT, crate, "spec.md"), encoding="utf-8").read())
    snums = [n for n, _, _ in read]
    if snums != list(range(1, len(nums) + 1)):
        fails.append(f"{crate}/{page}: decisions numbered {snums}, want the sheet's 1..{len(nums)}")
    counts[crate] = len(nums)
    entries = [(n, ls) for n, ls, _ in read]
    sections.append((i, crate, entries))
    for n, _, st in read:
        states[(i, n)] = st

# Keep the parenthesized section notes when rendering the editorial header and decision rows.
dp = os.path.join(ROOT, "DECISIONS.md")
old = open(dp, encoding="utf-8").read().split("\n")
notes = {}  # a crate section's closing paragraph (lines after its list), kept
cur = None
note_lines = []
for l in old:
    m = re.match(r"^## (\d+)\. (\S+)", l)
    if m:
        cur = m.group(2); notes[cur] = []; note_lines = []
        continue
    if cur and (l.startswith("(") or note_lines):
        if not l.strip():
            note_lines = []
            continue
        note_lines.append(l.strip())
        if l.rstrip().endswith(")"):
            notes[cur].extend(textwrap.wrap(" ".join(note_lines), width=120, break_long_words=False,
                                            break_on_hyphens=False))
            note_lines = []
out = DECISION_HEADER.rstrip().splitlines() + [""]
tally = dict.fromkeys(SPEC_STATES.values(), 0)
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
        out += ['Dropped. The folder retains its number, README and sheet accounting for the build 139 files and tests.', ""]
        continue
    for n, ls in entries:
        first = re.sub(r"^(\d+)\.\s", lambda m: f"{m.group(1)}. [{states[(i, n)]}] ", ls[0], count=1)
        indent = " " * (len(str(n)) + 2)
        out.extend(textwrap.wrap(first, width=120, subsequent_indent=indent, break_long_words=False,
                                 break_on_hyphens=False, replace_whitespace=False))
        out.extend(ls[1:])
    if notes.get(crate):
        out.append("")
        out += notes[crate]
    out.append("")
decision_text = "\n".join(out).rstrip("\n") + "\n"

number = {c: i for i, c in enumerate(FOLDERS, 1)}
# START.md: decision counts and the ownership summary from the profile sheet
sp = os.path.join(ROOT, "START.md")
start = open(sp, encoding="utf-8").read().split("\n")
pairs = [(int(m[1]), m[2]) for line in start if (m := re.match(r"^\| (\d+) \| `([a-z/]+)` \|", line))]
expected = [(number[c], c) for c in ACTIVE]
numeric_rows = [line for line in start if re.match(r"^\|\s*\d+", line)]
if "<table>" in spec_section("\n".join(start), "## 5."):
    import xml.etree.ElementTree as ET
    body = "\n".join(spec_section("\n".join(start), "## 5."))
    try:
        table = ET.fromstring(re.search(r"<table>.*?</table>", body, re.S)[0])
        html_rows = [r.findall("td") for r in table.findall("tr") if r.find("td") is not None]
        html_pairs = [(int(r[0].text), "".join(r[1].itertext()).strip()) for r in html_rows if len(r) == 5]
        if numeric_rows or html_pairs != expected or len(html_rows) != len(expected):
            fails.append("START.md: unexpected or reassigned contract folder")
    except (ET.ParseError, TypeError, ValueError, IndexError):
        fails.append("START.md: malformed contract folder table")
elif pairs != expected or len(numeric_rows) != len(expected) or any(len(row.split(" | ")) != 5 for row in numeric_rows):
    fails.append("START.md: active numbers and folders must match the canonical decision order (19 stays unused)")
rows = []
for folder in ACTIVE:
    crate_no = number[folder]
    if folder == "outbound/profile":
        with open(os.path.join(ROOT, folder, "sheet.md"), encoding="utf-8") as source:
            owns = spec_section(source.read(), "## 1. Owns")
        summary = " ".join("\n".join(owns).strip().partition("\n\n")[0].splitlines())
        if not summary:
            fails.append(f"{folder}/sheet.md: missing ownership summary in section 1")
    else:
        summary = SUMMARIES[folder]
    left = sum(1 for (a, _), state in states.items() if a == crate_no and state == "open")
    links = f"[spec]({folder}/spec.md) · [brief]({folder}/brief.md)"
    rows.append(f"| {crate_no} | `{folder}` | {summary} | {counts[folder]} ({left} open) | {links} |")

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
                        elif states.get((x, y)) != "open":
                            fails.append(f"{crate}/{fn}:{n}: BLOCKED ON OWNER cites {x}.{y}, which is {states[(x, y)]}")
                        elif x != number[crate] and FOLDERS[x - 1] not in text[:400] and FOLDERS[x - 1].split("/")[-1] not in text[:400]:
                            fails.append(f"{crate}/{fn}:{n}: cites {x}.{y}, another crate's decision ({FOLDERS[x - 1]}), without naming it")
            if "DECIDED:" in l and not re.search(r"DECIDED: DECISIONS\.md \d+\.\d+", l):
                fails.append(f"{crate}/{fn}:{n}: DECIDED cites no decision")
            for hit in re.finditer(r"DECIDED: DECISIONS\.md (\d+)\.(\d+)((?: and \d+\.\d+)*)", l):
                for x, y in [(hit.group(1), hit.group(2))] + re.findall(r"(\d+)\.(\d+)", hit.group(3)):
                    x, y = int(x), int(y)
                    if not 1 <= x <= len(FOLDERS) or not 1 <= y <= counts[FOLDERS[x - 1]]:
                        fails.append(f"{crate}/{fn}:{n}: DECIDED cites DECISIONS.md {x}.{y}, which does not exist")
                    elif states.get((x, y)) == "open":
                        fails.append(f"{crate}/{fn}:{n}: DECIDED cites DECISIONS.md {x}.{y}, which is still open")
for f in fails:
    print(f)
if fails:
    sys.exit(1)
with open(dp, "w", encoding="utf-8") as dest:
    dest.write(wrap_tables(decision_text))
with open(sp, "w", encoding="utf-8") as dest:
    dest.write(wrap_tables(START_HEADER + "| # | Folder | What it does | Decisions | Pages |\n|---|---|---|---|---|\n"
               + "\n".join(rows) + "\n\n" + START_FOOTER))
