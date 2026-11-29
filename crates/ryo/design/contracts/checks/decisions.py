#!/usr/bin/env python3
"""decisions.py [CONTRACTS_DIR]: one number per decision (bead ryo-fmx3.1.13.23.4.111 item a).

A decision's number is <crate>.<N>: <crate> is the crate's row in START.md, N its number in the crate's sheet.md
section 10 ("Decisions for the owner"). The crate's summary.md "Your decisions" list says the same decisions in plain
words, entry N for sheet decision N. This script
- fails (prints) when a sheet's section 10 is not numbered 1..n, or the summary's list does not match it entry for entry;
- writes DECISIONS.md from the summaries (its header kept), one section per crate, so each entry reads <crate>.<N>;
- writes the Decisions column of START.md's table (the count n);
- fails when a `BLOCKED ON OWNER` line of a brief.md, moves.tsv or tests.tsv cites no `DECISIONS.md <crate>.<N>`, cites
  a number that does not exist, or cites another crate's decision without naming that crate's folder.
Prints nothing when all agree."""
import os, re, sys

ROOT = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FOLDERS = ["domain/table", "domain/tree", "domain/symbols", "domain/relations", "domain/operators", "domain/ryoql",
           "domain/plan", "domain/programs", "application/screen", "application/execute", "application/project",
           "outbound/language", "outbound/store", "outbound/cache", "outbound/corpus", "outbound/scheduler",
           "inbound/lint", "inbound/validate", "inbound/describe", "edges/sdk", "edges/cli", "languages", "benchmarks"]
ITEM = re.compile(r"^(?:\*\*)?(\d+)\.\s")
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


counts, sections = {}, []
for i, crate in enumerate(FOLDERS, 1):
    sheet = open(os.path.join(ROOT, crate, "sheet.md"), encoding="utf-8").read().split("\n")
    nums = [int(ITEM.match(l).group(1)) for l in section(sheet, r"^## 10\.") if ITEM.match(l)]
    if nums != list(range(1, len(nums) + 1)):
        fails.append(f"{crate}/sheet.md section 10: decisions numbered {nums}, want 1..{len(nums)}")
    entries = summary_entries(open(os.path.join(ROOT, crate, "summary.md"), encoding="utf-8").read().split("\n"))
    snums = [n for n, _ in entries]
    if snums != list(range(1, len(nums) + 1)):
        fails.append(f"{crate}/summary.md: decisions numbered {snums}, want the sheet's 1..{len(nums)}")
    counts[crate] = len(nums)
    sections.append((i, crate, entries))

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
for i, crate, entries in sections:
    out.append(f"## {i}. {crate}")
    out.append("")
    for _, ls in entries:
        out += ls
    if notes.get(crate):
        out.append("")
        out += notes[crate]
    out.append("")
open(dp, "w", encoding="utf-8").write("\n".join(out).rstrip("\n") + "\n")

# START.md: the Decisions column
sp = os.path.join(ROOT, "START.md")
start = open(sp, encoding="utf-8").read().split("\n")
for k, l in enumerate(start):
    m = re.match(r"^\| (\d+) \| `([a-z/]+)` \|", l)
    if m and m.group(2) in counts:
        cells = l.split(" | ")
        cells[3] = str(counts[m.group(2)])
        start[k] = " | ".join(cells)
open(sp, "w", encoding="utf-8").write("\n".join(start))

# BLOCKED ON OWNER lines
number = {c: i for i, c in enumerate(FOLDERS, 1)}
for crate in FOLDERS:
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
                        elif x != number[crate] and FOLDERS[x - 1] not in text[:400] and FOLDERS[x - 1].split("/")[-1] not in text[:400]:
                            fails.append(f"{crate}/{fn}:{n}: cites {x}.{y}, another crate's decision ({FOLDERS[x - 1]}), without naming it")
for f in fails:
    print(f)
sys.exit(1 if fails else 0)
