#!/usr/bin/env python3
"""templates.py [CONTRACTS_DIR] [--strict] [--plant]: every crate's spec.md and brief.md follow the two permanent forms,
templates/spec.md and templates/brief.md (bead ryo-fmx3.1.13.23.4.171.2; owner: "NO SNOWFLAKES"). Prints one line per
deviation and nothing when clean (exit 1 on a deviation, 0 when clean).

For every crate folder (decisions.py's FOLDERS, less the dropped inbound/describe):
- no spec.md yet (the rewrite is in progress): one diagnostic and a failing status;
- spec.md: its headings (outside fenced code and HTML comments) are exactly the template's, in order: the title
  (`<crate>` in the template matches any name), `## 0.` to `## 11.` and `### 5.1` to `### 5.4`;
- brief.md: its headings are exactly the template's, in order; the lines above its first `## ` carry the header labels
  BEAD, WORKTREE, BRANCH, PR BASE and CRATE, each with a value; it holds the item lines `6. PROFILE`, `9. DONE WHEN:` and
  `10. DO NOT:` once each, each under the same heading as in the template. Its section 5 headings `### Builder checks
  ...` and `### Integrator checks ...` come from the template like every other heading (TABLE FORM 30 Nov); a brief still
  in the old form (indented `BUILDER (..):` and `INTEGRATOR (..):` lists, no `### ... checks` heading) prints one line
  `<crate>/brief.md: old done-when form ...` in place of the two missing headings.
`--plant` checks a known-good pair (the templates themselves, filled with a name) prints nothing, then plants one fault of
each class in memory and prints the classes it did not catch (exit 1 on a miss)."""
import os, re, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from spec_sections import headings, visible
import done_when

ARGS = [a for a in sys.argv[1:] if not a.startswith("--")]
ROOT = ARGS[0] if ARGS else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
from contract_folders import ACTIVE as FOLDERS
LABELS = ["BEAD", "WORKTREE", "BRANCH", "PR BASE", "CRATE"]
ITEMS = ["6. PROFILE", "9. DONE WHEN:", "10. DO NOT:"]
CHECKS_HEADING = re.compile(r"^`### (Builder|Integrator) checks\b.*` is missing$")
OLD_HALF = re.compile(r"^\s*(BUILDER|INTEGRATOR) \(", re.M)


def pattern(heading):
    """A template heading as a regex: `<...>` placeholders match any text."""
    parts = re.split(r"<[^<>]+>", heading)
    return re.compile(r".+".join(re.escape(p) for p in parts) + r"\Z")


def compare(where, form, page, out):
    """Headings of page against the form's, in order."""
    want = [h for _, h in headings(form)]
    regs = [pattern(h) for h in want]
    got = headings(page)
    seen, top = set(), -1
    for n, h in got:
        k = next((i for i, r in enumerate(regs) if r.match(h)), None)
        if k is None:
            out.append(f"{where}:{n}: heading `{h}` is not in the template")
        elif k in seen:
            out.append(f"{where}:{n}: heading `{h}` appears twice")
        else:
            if k < top:
                out.append(f"{where}:{n}: heading `{h}` is out of order (the template has it before `{want[top]}`)")
            seen.add(k)
            top = max(top, k)
    for k, h in enumerate(want):
        if k not in seen and h != "### 5.5 Contract checks":  # the template marks 5.5 optional
            out.append(f"{where}: heading `{h}` is missing")


def item_places(text):
    """{item: [(line number, the `## ` heading above it)]}."""
    places, under = {i: [] for i in ITEMS}, ""
    for n, line in visible(text):
        if line.startswith("## "):
            under = line.rstrip()
        for item in ITEMS:
            if re.match(re.escape(item) + r"(\s|$)", line):
                places[item].append((n, under))
    return places


def check_brief(where, form, page, out):
    found = []
    compare(where, form, page, found)
    if done_when.parse(page) is None and OLD_HALF.search(page):
        missing = f"{where}: heading "
        found = [l for l in found if not (l.startswith(missing) and CHECKS_HEADING.match(l[len(missing):]))]
        found.append(f"{where}: old done-when form (indented BUILDER/INTEGRATOR lists); section 5 wants the "
                     "`### Builder checks` and `### Integrator checks` tables of templates/brief.md")
    out.extend(found)
    head = page.split("\n## ", 1)[0]
    for label in LABELS:
        if not re.search(r"(^|\s)" + re.escape(label) + r":[ \t]*\S", head, re.M):
            out.append(f"{where}: header line {label}: is missing or has no value")
    want, got = item_places(form), item_places(page)
    for item in ITEMS:
        if len(got[item]) != 1:
            out.append(f"{where}: item line `{item}` appears {len(got[item])} times, want once")
        elif want[item] and got[item][0][1] != want[item][0][1]:
            n, under = got[item][0]
            out.append(f"{where}:{n}: item line `{item}` is under `{under}`, want `{want[item][0][1]}`")


def check(crate, spec_form, brief_form, spec, brief, out, strict_pending):
    if spec is None:
        out.append(f"{crate}: pending (no spec.md)")
        return strict_pending
    before = len(out)
    compare(f"{crate}/spec.md", spec_form, spec, out)
    if brief is None:
        out.append(f"{crate}: no brief.md")
    else:
        check_brief(f"{crate}/brief.md", brief_form, brief, out)
    return len(out) > before


def read(path):
    return open(path, encoding="utf-8").read() if os.path.exists(path) else None


def plant(spec_form, brief_form):
    spec = spec_form.replace("<crate>", "table")
    brief = brief_form.replace("<crate>", "table")
    out = []
    check("plant/good", spec_form, brief_form, spec, brief, out, False)
    missed = [f"known-good pair printed: {line}" for line in out]
    faults = {
        "a missing spec heading": (spec.replace("### 5.3 Factories (how an edge builds it)\n", ""), brief, False),
        "spec headings out of order": (spec.replace("## 7. Behaviour", "## 7. Behaviour~").replace(
            "## 8. Performance", "## 7. Behaviour").replace("## 7. Behaviour~", "## 8. Performance"), brief, False),
        "an extra spec heading": (spec.replace("## 1. Purpose", "## 1. Purpose\n\n### 1.1 History"), brief, False),
        "a renamed spec heading": (spec.replace("## 10. Decisions", "## 10. Decisions for the owner"), brief, False),
        "a missing brief heading": (spec, brief.replace("## 6. If the work order is wrong\n", ""), False),
        "a missing header line": (spec, re.sub(r"\s+PR BASE: [^\n]*", "", brief, count=1), False),
        "a missing item line": (spec, brief.replace("9. DONE WHEN:", "DONE WHEN:"), False),
        "an item line under the wrong heading": (spec, brief.replace("\n6. PROFILE", "\n6. PROFILING").replace(
            "## 4. Checklist", "## 4. Checklist\n\n6. PROFILE"), False),
        "no brief.md": (spec, None, False),
        "a brief without its Integrator checks heading": (spec, brief.replace("### Integrator checks", "Integrator checks"),
                                                          False),
        "a brief in the old done-when form": (spec, re.sub(
            r"### Builder checks.*?(?=\n## 6\.)", "   BUILDER (in your worktree):\n      cargo check   exits 0\n"
            "   INTEGRATOR (bead .26):\n      cargo bench   exits 0\n", brief, flags=re.S), False),
        "pending under --strict": (None, brief, True),
    }
    for what, (s, b, strict) in faults.items():
        out = []
        failed = check("plant/bad", spec_form, brief_form, s, b, out, strict)
        caught = failed and out and (what != "a brief in the old done-when form" or
                                     any("old done-when form" in line for line in out))
        print(f"plant: {what}: {'CAUGHT' if caught else 'MISSED'}")
        for line in out:
            print(f"    {line}")
        if not caught:
            missed.append(what)
    for m in missed:
        print(f"plant not caught: {m}")
    return 1 if missed else 0


def main():
    spec_form = read(os.path.join(ROOT, "templates", "spec.md"))
    brief_form = read(os.path.join(ROOT, "templates", "brief.md"))
    if "--plant" in sys.argv:
        return plant(spec_form, brief_form)
    out, failed = [], False
    from pathlib import Path
    start = read(os.path.join(ROOT, "START.md")) or ""
    indexed = re.findall(r"<td><code>([\w/-]+)</code></td>", start)
    if indexed != list(FOLDERS):
        out.append("START.md: contract folders differ from the active decision inventory")
        failed = True
    present = {str(path.parent.relative_to(ROOT)) for name in ("sheet.md", "spec.md")
               for path in Path(ROOT).rglob(name)} - {"templates", "inbound/describe"}
    if present != set(FOLDERS):
        out.append(f"active sheets/specs differ from inventory: {sorted(present ^ set(FOLDERS))}")
        failed = True
    for folder in FOLDERS:
        if not Path(ROOT, folder, "sheet.md").is_file():
            out.append(f"{folder}: no sheet.md")
            failed = True
    for crate in FOLDERS:
        d = os.path.join(ROOT, crate)
        failed |= check(crate, spec_form, brief_form, read(os.path.join(d, "spec.md")), read(os.path.join(d, "brief.md")),
                        out, True)
    for line in out:
        print(line)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
