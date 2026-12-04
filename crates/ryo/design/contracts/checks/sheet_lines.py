"""sheet_lines.py: reads a sheet's keyed line (`IMPORTS:`, `CROSSED:`) for every check that reads one. The value is the
rest of the first line naming the key; it continues on the following lines indented by at least two spaces, until a
blank line or a line that is not indented, so a list longer than markdownlint's 120 columns wraps. The one-line form
reads as before. `plant()` runs both forms and returns the cases it did not read right."""
import re


def line_value(text, key):
    """The joined value of the first `KEY:` line of `text` with its wrapped lines, or "" when no line names the key."""
    lines = text.split("\n")
    name = re.escape(key)
    head = re.compile(rf"^\s*-?\s*(?:{name}:|\*\*{name}:\*\*|\*\*{name}\*\*:)\s*(.*)$")
    values = set()
    for i, line in enumerate(lines):
        m = head.match(line)
        if not m:
            continue
        parts = [m.group(1).strip()]
        for more in lines[i + 1:]:
            if not re.match(r"^ {2,}\S", more):
                break
            parts.append(more.strip())
        value = " ".join(p for p in parts if p)
        values.add(value)
    if len(values) > 1:
        raise ValueError(f"conflicting {key} declarations: {sorted(values)}")
    return next(iter(values), "")


def plant():
    cases = {
        "the one-line form": ("IMPORTS: a, b\n\nprose\n", "a, b"),
        "the wrapped form": ("IMPORTS: a,\n  b, c\n  d\n\nprose\n", "a, b, c d"),
        "the wrapped form ended by a non-indented line": ("IMPORTS: a,\n  b\nCROSSED: per x\n", "a, b"),
        "a one-space line, which does not continue": ("IMPORTS: a\n b\n", "a"),
        "CROSSED wrapped": ("CROSSED: per\n  request\n", "per request"),
    }
    missed = []
    for what, (text, want) in cases.items():
        key = "CROSSED" if text.startswith("CROSSED") else "IMPORTS"
        if line_value(text, key) != want:
            missed.append(what)
    return [f"plant not caught: sheet_lines reads {m} wrong" for m in missed]
