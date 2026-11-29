#!/usr/bin/env python3
"""check-workorders.py [CONTRACTS_DIR]: review check I1 (REVIEW-CHECKLIST.md; bead ryo-fmx3.1.13.23.4.133). Owner: "when we
build we just follow instructions". Prints one line per open choice or non-command DONE WHEN line in any crate's work
order (`<namespace>/<crate>/brief.md`, `languages/brief.md`, `benchmarks/brief.md`; not the agent briefs in `briefs/`),
and nothing when every work order is clean (exit 1 on a failure, 0 when clean).

An open choice is a line holding, case-insensitively: `BLOCKED ON OWNER`, `builder decides`, `TBD` (as a word),
`to be decided`, `choose`/`chooses`/`choosing`, or `either ... or` within one sentence (outside the DO NOT item, where
"either A or B" forbids both; "either way" is not a choice).

A DONE WHEN line is each line of the `N. DONE WHEN:` item indented as an entry (continuation lines, indented deeper,
belong to the line above). It is a command when its first word runs something: a program in COMMANDS, a script by path
(`x/y.sh`, `./x`, `$VAR/x`), `(cd ...`, or `NAME=value` settings before one of those. Anything else ("at the gate: ...",
"the 45 frozen answers ...", "price-root-split.py by crate ...", "PRECONDITION: ...") is printed. A parenthetical
after the heading that names a path (`DONE WHEN (C = <dir>):`) is not a line. Only the first word is judged: prose in a
command's arguments is the reviewer's (checklist I1, Read part)."""
import glob, os, re, sys

ROOT = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
COMMANDS = {"cargo", "git", "tm", "bash", "sh", "python3", "python", "tail", "head", "grep", "rg", "find", "ls", "nm",
            "strace", "diff", "cmp", "test", "for", "while", "if", "!", "env", "wc", "jq", "awk", "sed", "uv", "npm",
            "hyperfine", "asymptote", "ryo", "benchmark-collector", "cd", "make", "cat", "sort", "comm", "xargs"}
OPEN = [
    (re.compile(r"blocked on owner", re.I), "BLOCKED ON OWNER"),
    (re.compile(r"builder decides", re.I), "\"builder decides\""),
    (re.compile(r"\bTBD\b"), "\"TBD\""),
    (re.compile(r"to be decided", re.I), "\"to be decided\""),
    (re.compile(r"\bchoos(e|es|ing)\b", re.I), "\"choose\""),
]
EITHER = re.compile(r"\beither\b(?!\s+way)[^.;]*?\bor\b", re.I)
ITEM = re.compile(r"^\s*(\d+)\.\s+([A-Z]{2,}(?:[ /][A-Z]{2,})*)\b")
SETTING = re.compile(r"^[A-Z_][A-Z0-9_]*=\S*$")


def is_command(text):
    words = text.split()
    while words and SETTING.match(words[0]):
        words = words[1:]
    if not words:
        return False
    w = words[0]
    if w in COMMANDS or w.startswith("(cd") or w.startswith("./") or w.startswith("$"):
        return True
    return "/" in w and re.search(r"\.(sh|py)$", w) is not None


def check(path, rel, out):
    section, done_indent = "", None
    with open(path) as fh:
        lines = fh.read().split("\n")
    for n, line in enumerate(lines, 1):
        m = ITEM.match(line)
        if m:
            section = m.group(2).strip()
            done_indent = None
            if section == "DONE WHEN":
                rest = line.split("DONE WHEN", 1)[1].strip()
                rest = re.sub(r"^\([^()]*\)\s*:?$", "", rest).lstrip(":").strip()  # "(C = <dir>):" names a path
                if rest and not is_command(rest):
                    out.append(f"{rel}:{n}: DONE WHEN line is not a command: {rest[:120]}")
        elif section == "DONE WHEN" and line.strip():
            indent = len(line) - len(line.lstrip())
            if done_indent is None:
                done_indent = indent
            if indent == done_indent and not is_command(line.strip()):
                out.append(f"{rel}:{n}: DONE WHEN line is not a command: {line.strip()[:120]}")
            elif indent < done_indent:
                section = ""
        for rx, what in OPEN:
            if rx.search(line):
                out.append(f"{rel}:{n}: open choice ({what}): {line.strip()[:120]}")
        joined = line + " " + (lines[n] if n < len(lines) else "")  # a sentence may wrap onto the next line
        if section != "DO NOT" and (EITHER.search(line) or re.search(r"\beither\b", line, re.I) and EITHER.search(joined)):
            out.append(f"{rel}:{n}: open choice (\"either ... or\"): {line.strip()[:120]}")


def main():
    out = []
    briefs = sorted(glob.glob(os.path.join(ROOT, "*", "*", "brief.md")) + glob.glob(os.path.join(ROOT, "*", "brief.md")))
    for path in briefs:
        rel = os.path.relpath(path, ROOT)
        if rel.startswith("briefs/") or rel.startswith("di-prototype/"):
            continue
        check(path, rel, out)
    for line in out:
        print(line)
    return 1 if out else 0


if __name__ == "__main__":
    sys.exit(main())
