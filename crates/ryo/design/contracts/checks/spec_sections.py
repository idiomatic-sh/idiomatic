"""spec_sections.py: reading a crate's spec.md and brief.md (templates/spec.md, templates/brief.md; bead
ryo-fmx3.1.13.23.4.171.2), kept once and read by decisions.py, tests-coverage.py and templates.py.

- headings(text): every `#` heading line outside fenced code and HTML comments, with its line number;
- section(text, prefix): the lines under the `## ` heading that starts with prefix, up to the next `## `;
- table_rows(lines): the body rows of the first table in lines, each a list of stripped cells (`\\|` is a literal bar)."""
import re

HEADING = re.compile(r"^(#{1,6})\s+\S")
CELL_BAR = re.compile(r"(?<!\\)\|")


def visible(text):
    """(line number, line) of every line outside fenced code and HTML comments."""
    fenced = comment = False
    for n, line in enumerate(text.split("\n"), 1):
        if comment:
            if "-->" in line:
                comment = False
            continue
        if line.lstrip().startswith("```"):
            fenced = not fenced
            continue
        if fenced:
            continue
        if line.lstrip().startswith("<!--"):
            comment = "-->" not in line
            continue
        yield n, line


def headings(text):
    return [(n, line.rstrip()) for n, line in visible(text) if HEADING.match(line)]


def section(text, prefix):
    on, out = False, []
    for _, line in visible(text):
        if line.startswith("## "):
            if on:
                break
            on = line.startswith(prefix)
            continue
        if on:
            out.append(line)
    return out


def table_rows(lines):
    rows, seen_rule = [], False
    for line in lines:
        s = line.strip()
        if not s.startswith("|"):
            if rows or seen_rule:
                break
            continue
        cells = [c.strip().replace("\\|", "|") for c in CELL_BAR.split(s.strip("|"))]
        if all(re.fullmatch(r":?-{3,}:?", c) for c in cells if c):
            seen_rule = True
            continue
        if seen_rule:
            rows.append(cells)
    return rows
