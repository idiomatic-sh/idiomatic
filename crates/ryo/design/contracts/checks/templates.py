#!/usr/bin/env python3
"""templates.py [CONTRACTS_DIR] [--strict] [--plant] [--qa]: every crate's spec.md and brief.md follow the two permanent forms,
templates/spec.md and templates/brief.md (bead ryo-fmx3.1.13.23.4.171.2; owner: "NO SNOWFLAKES"). Prints one line per
deviation and nothing when clean (exit 1 on a deviation, 0 when clean).

`--qa` checks just the review obligations, rubric IDs and evidence links. The normal run also applies this check.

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
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from spec_sections import headings, section, visible
import done_when

ARGS = [a for a in sys.argv[1:] if not a.startswith("--")]
ROOT = ARGS[0] if ARGS else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
from contract_folders import ACTIVE as FOLDERS, FOLDERS as CATALOG, UNIFIED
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
        if k not in seen:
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


def spec_order(crate, form, page):
    """Apply the approved domain and execute pilot sections in their prescribed positions."""
    if not (crate.startswith("domain/") or crate == "application/execute"):
        return form
    subject = crate.rsplit("/", 1)[1].capitalize()
    layout = [f"## {subject} crate directory structure"]
    if crate == "application/execute":
        layout.append("### Execute test placement audit for review")
        form = form.replace("## 10. Decisions", "### 9.1 Component replays\n### 9.2 Whole-program proof\n## 10. Decisions")
    else:
        titles = {heading for _, heading in headings(page)}
        layout.extend(title for title in ("### Source role ownership", "### Package suites and migration")
                      if title in titles)
    return form.replace("## 0. Beads", "\n".join([*layout, "## 0. Beads"]))


def check(crate, spec_form, brief_form, spec, brief, out, strict_pending):
    if spec is None:
        out.append(f"{crate}: pending (no spec.md)")
        return strict_pending
    before = len(out)
    compare(f"{crate}/spec.md", spec_order(crate, spec_form, spec), spec, out)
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



CHECKLIST = "## QA checklist"
RUBRIC_HEADING = "## Accepted feedback review"
SHARED_SPECS = ("BUILD.md", "PATTERN.md", "tooling-ownership.md", "profiling.md", "mechanisms.md",
                "levers.md", "tm-entries.md", "dataflow.md", "gate-nocopy.md", "gate-outcome.md", "upgrades.md")


def review_questions(lines):
    return [match[1] for line in lines if (match := re.match(r"^- \[ \] ([^?]+\?) \[", line))]


def review_links(page, lines):
    """Resolve local review resources and heading anchors from the page a reviewer opens."""
    errors = []
    for href in re.findall(r"\]\(([^)]+)\)", "\n".join(lines)):
        if href.startswith("https://"):
            continue
        relative, _, anchor = href.partition("#")
        target = page.parent / relative
        if not target.is_file():
            errors.append(f"{page}: missing review resource {href}")
        elif anchor:
            titles = [re.sub(r"[^\w -]", "", title.lstrip("# ").lower()).replace(" ", "-")
                      for _, title in headings(target.read_text(encoding="utf-8"))]
            if anchor not in titles:
                errors.append(f"{page}: missing review heading {href}")
    return errors


def question_resources(page, lines):
    """Identify each question's destinations independent of page depth or link text."""
    def destination(href):
        if href.startswith("https://"):
            return href
        path, separator, anchor = href.partition("#")
        return str((page.parent / path).resolve()) + separator + anchor

    return [[destination(href) for href in re.findall(r"\]\(([^)]+)\)", line)]
            for line in lines if line.startswith("- [ ] ")]


def review_coverage(root):
    """Check visible obligations and local evidence links, never assign a review verdict."""
    root = root.resolve()
    rubric = root / "REVIEW-CHECKLIST.md"
    shared_qa = root / "QA-DOCS.md"
    errors = []
    rubric_lines = section(rubric.read_text(), RUBRIC_HEADING) if rubric.is_file() else []
    questions = review_questions(rubric_lines)
    if len(questions) != 8 or len(set(questions)) != len(questions):
        errors.append(f"{rubric}: expected eight distinct review questions")
    errors.extend(review_links(rubric, rubric_lines))
    expected = {root / name / "spec.md" for name in (*FOLDERS, *UNIFIED, "domain/measure", "templates")}
    discovered = set(root.rglob("spec.md"))
    for unknown in sorted(discovered - expected):
        errors.append(f"{unknown}: unassigned spec role")
    canonical_resources = question_resources(rubric, rubric_lines)
    pages = expected | discovered | {root / name for name in SHARED_SPECS}
    pages.update(root.parents[3] / "tools/perf/runners" / tool / "README.md" for tool in ("replay", "profiler"))
    for page in sorted(pages):
        if not page.is_file():
            errors.append(f"{page}: missing contract")
            continue
        text = page.read_text(encoding="utf-8")
        lines = section(text, CHECKLIST)
        if sum(title == CHECKLIST for _, title in headings(text)) != 1:
            errors.append(f"{page}: expected one visible QA checklist")
        if review_questions(lines) != questions:
            errors.append(f"{page}: missing, reordered or pre-checked review obligations")
        errors.extend(review_links(page, lines))
        dossier = str(page.parent.relative_to(root)) if page.is_relative_to(root) else ""
        evidence = (page.with_name("qa.md") if page.name == "spec.md" and dossier not in ("templates", "domain/measure")
                    else shared_qa)
        # Keep common resources per question. The ownership and layout links depend on the package role.
        resources = canonical_resources.copy()
        if len(resources) == 8:
            domain = dossier.startswith("domain/") and dossier != "domain/measure"
            if not domain:
                resources[0] = resources[2]
            if domain:
                resources[3] = [str(root / "PATTERN.md") + "#closed-domain-package-inventory",
                                str(root / "tm-entries.md") + "#58-domain-and-injection"]
            elif dossier.startswith(("inbound/", "application/", "outbound/")) or dossier in UNIFIED:
                resources[3] = [str(root / "PATTERN.md") + "#63-directories"]
            elif dossier.startswith("edges/") or dossier == "languages":
                resources[3] = [str(root / "PATTERN.md") + "#64-which-namespace-uses-which-crate-spec"]
            resources[7] = [str(evidence) + ("#current-review-evidence" if evidence == shared_qa else "")]
            if question_resources(page, lines) != resources:
                errors.append(f"{page}: review question links differ from their role's resources")
        for target, anchor in ((rubric, "accepted-feedback-review"),
                               (evidence, "" if evidence != shared_qa else "current-review-evidence")):
            href = os.path.relpath(target, page.parent) + ("#" + anchor if anchor else "")
            if not any(f"]({href})" in line for line in lines) or not target.is_file():
                errors.append(f"{page}: missing QA reference {href}")
    for page, heading in ((rubric, RUBRIC_HEADING), (shared_qa, "## Current review evidence")):
        if not page.is_file() or heading not in (title for _, title in headings(page.read_text())):
            errors.append(f"{page}: missing QA anchor {heading}")
    # The standalone package must be independently usable without a Ryo checkout or Ryo evidence links.
    utility = root.parents[3] / "tools/perf/instrumentation/interface/README.md"
    local = section(utility.read_text(), CHECKLIST) if utility.is_file() else []
    errors.extend(review_links(utility, local))
    for proof in ("checks/isolated.py", "checks/off.py"):
        if not any(f"]({proof})" in line for line in local) or not (utility.parent / proof).is_file():
            errors.append(f"{utility}: missing package-local proof {proof}")
    return errors


def main():
    spec_form = read(os.path.join(ROOT, "templates", "spec.md"))
    brief_form = read(os.path.join(ROOT, "templates", "brief.md"))
    if "--plant" in sys.argv:
        return plant(spec_form, brief_form)
    out = review_coverage(Path(ROOT).resolve())
    failed = bool(out)
    if "--qa" in sys.argv:
        for line in out:
            print(line)
        return int(failed)
    start = read(os.path.join(ROOT, "START.md")) or ""
    indexed = re.findall(r"<td><code>([\w/-]+)</code></td>", start)
    if indexed != [folder for folder in CATALOG if folder != "inbound/describe"]:
        out.append("START.md: contract folders differ from the active decision inventory")
        failed = True
    present = {str(path.parent.relative_to(ROOT)) for name in ("sheet.md", "spec.md")
               for path in Path(ROOT).rglob(name)} - {"templates", "inbound/describe", *UNIFIED}
    if present != set(FOLDERS) | {"domain/measure"}:
        out.append(f"active sheets/specs differ from inventory: {sorted(present ^ (set(FOLDERS) | {"domain/measure"}))}")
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
