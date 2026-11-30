"""done_when.py: reading a work order's done-when checks (templates/brief.md section 5), kept once and read by
check-workorders.py and profiling.py.

The table form (templates/brief.md, 30 Nov): under `9. DONE WHEN:` come `### Builder checks ...` and then
`### Integrator checks ...`, each a table `| ID | Proves | Command | Passes when |` (IDs B1.. and I1..). The Command cell is
a backticked command or `see <ID> below`, naming a block in a fence under the table that opens with the comment line
`# <ID>: ...` (one fence may hold several blocks, each opened by its own `# <ID>:` line).
The old form (indented `BUILDER (..):` and `INTEGRATOR (..):` lists) is read by check-workorders.py itself.

- is_command(text): its first word runs something (a program in COMMANDS, a script by path, `(cd`, `$VAR/x`, after
  `NAME=value` settings);
- parse(text): None when the brief has neither `### ... checks` heading (the old form); else a Table;
- problems(table, stubless): (line, message) for every row or block that breaks the table form;
- command_text(table, row): the row's command, its fenced block's lines when it says `see <ID> below`;
- sample_brief(form): templates/brief.md filled with a sample crate, its comments removed (the plants' known-good brief)."""
import re

COMMANDS = {"cargo", "git", "tm", "bash", "sh", "python3", "python", "tail", "head", "grep", "rg", "find", "ls", "nm",
            "strace", "diff", "cmp", "test", "for", "while", "if", "!", "env", "wc", "jq", "awk", "sed", "uv", "npm",
            "hyperfine", "asymptote", "ryo", "benchmark-collector", "cd", "make", "cat", "sort", "comm", "xargs"}
SETTING = re.compile(r"^[A-Z_][A-Z0-9_]*=\S*$")
HALF = re.compile(r"^### (Builder|Integrator) checks\b")
SEE = re.compile(r"^see ([BI]\d+) below$")
BLOCK_ID = re.compile(r"^#\s*([BI]\d+):")
ID = re.compile(r"^[BI]\d+$")
HALVES = ("Builder", "Integrator")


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


def cells(line):
    """A table row's cells, split on bars outside backtick spans (`\\|` is a literal bar)."""
    out, cur, code, i = [], [], False, 0
    body = line.strip()
    body = body[1:] if body.startswith("|") else body
    while i < len(body):
        ch = body[i]
        if ch == "\\" and body[i + 1:i + 2] == "|":
            cur.append("|"); i += 2; continue
        if ch == "`":
            code = not code
        if ch == "|" and not code:
            out.append("".join(cur).strip()); cur = []
        else:
            cur.append(ch)
        i += 1
    if "".join(cur).strip():
        out.append("".join(cur).strip())
    return out


class Table:
    def __init__(self):
        self.start = None          # the line of `9. DONE WHEN:` (or of the first half heading)
        self.halves = {}           # "Builder" / "Integrator" -> (heading line, [(line, cells)])
        self.blocks = {}           # ID -> (line, [command lines, comment line left out])
        self.loose = []            # (line, text): a fenced block with no `# <ID>:` first line


def parse(text):
    lines = text.split("\n")
    if not any(HALF.match(l) for l in lines):
        return None
    t, half, i = Table(), None, 0
    while i < len(lines):
        line, n = lines[i], i + 1
        if re.match(r"^\s*\d+\.\s+DONE WHEN:", line) and t.start is None:
            t.start = n
        m = HALF.match(line)
        if m:
            half = m.group(1)
            t.halves[half] = (n, [])
            t.start = t.start or n
        elif half and line.startswith("## "):
            break
        elif half and line.lstrip().startswith("```"):
            body, j = [], i + 1
            while j < len(lines) and not lines[j].lstrip().startswith("```"):
                body.append(lines[j]); j += 1
            cur = None  # one fence may hold several blocks, each opened by its `# <ID>:` line
            for k, b in enumerate(body, n + 1):
                bm = BLOCK_ID.match(b.strip())
                if bm:
                    cur = bm.group(1)
                    t.blocks[cur] = (k, [])
                elif b.strip() and cur:
                    t.blocks[cur][1].append(b)
                elif b.strip() and not b.strip().startswith("#"):
                    t.loose.append((k, b.strip()))
                    break
            i = j
        elif half and line.lstrip().startswith("|"):
            row = cells(line)
            if row and row[0] != "ID" and not all(re.fullmatch(r":?-{3,}:?", c) for c in row):
                t.halves[half][1].append((n, row))
        i += 1
    return t


def rows(t):
    """{ID: (half, line, cells)} over both halves."""
    return {r[0]: (h, n, r) for h, (_, rs) in t.halves.items() for n, r in rs if r}


def command_text(t, row):
    """The row's command: the backticked cell's text, or its fenced block's lines joined."""
    cmd = row[2] if len(row) > 2 else ""
    m = SEE.match(cmd)
    if m:
        return " ".join(l.strip() for l in t.blocks.get(m.group(1), (0, []))[1])
    return " ".join(re.findall(r"`([^`]*)`", cmd)) or cmd


def first_command(t, row):
    """The command line whose first word is judged: the cell's first backtick span or the block's first line."""
    cmd = row[2] if len(row) > 2 else ""
    m = SEE.match(cmd)
    if m:
        body = [b.strip() for b in t.blocks.get(m.group(1), (0, []))[1] if not b.strip().startswith("#")]
        return body[0] if body else ""
    span = re.match(r"^`([^`]+)`", cmd)
    return span.group(1) if span else ""


def problems(t, stubless):
    out, seen, cited = [], set(), set()
    for h in HALVES:
        if h not in t.halves:
            out.append((t.start, f"DONE WHEN has no `### {h} checks` table"))
    for h, (hn, rs) in t.halves.items():
        if not rs:
            out.append((hn, f"the {h} checks table has no row"))
        for n, r in rs:
            if len(r) != 4:
                out.append((n, f"a check row has {len(r)} cells, want 4 (ID, Proves, Command, Passes when)"))
                continue
            rid, proves, cmd, passes = r
            if not ID.match(rid):
                out.append((n, f"a check row has no ID (B1.. or I1..): `{rid[:40]}`"))
            elif rid[0] != h[0]:
                out.append((n, f"check {rid} is in the {h} table; its ID must start with {h[0]}"))
            elif rid in seen:
                out.append((n, f"check {rid} appears twice"))
            seen.add(rid)
            if not proves:
                out.append((n, f"check {rid} has no Proves"))
            if not passes:
                out.append((n, f"check {rid} has no Passes when"))
            m = SEE.match(cmd)
            if m:
                cited.add(m.group(1))
                if m.group(1) not in t.blocks:
                    out.append((n, f"check {rid} says `see {m.group(1)} below` but no fenced block starts `# {m.group(1)}:`"))
                    continue
            elif not cmd.startswith("`"):
                out.append((n, f"check {rid}'s Command is neither a backticked command nor `see <ID> below`: {cmd[:80]}"))
                continue
            first = first_command(t, r)
            if not is_command(first):
                out.append((n, f"check {rid}'s command is not a command: {first[:100]}"))
            if h == "Builder" and stubless.search(command_text(t, r)):
                out.append((n, f"builder check {rid} needs what a stub worktree lacks: {command_text(t, r)[:100]}"))
    for bid, (n, _) in t.blocks.items():
        if bid not in cited:
            out.append((n, f"fenced block `# {bid}:` is named by no row's `see {bid} below`"))
    for n, first in t.loose:
        out.append((n, f"a fenced block in section 5 does not start `# <ID>:`: {first[:80]}"))
    return out


def sample_brief(form):
    """The blank form filled for a sample crate `table`, comments removed, its PROFILE naming I3 and I4."""
    text = re.sub(r"<!--.*?-->\n*", "", form, flags=re.S)
    text = re.sub(r"(DONE WHEN: )<[^\n]*>", r"\1I3, I4", text)
    profile_rows = ("| I3 | the crate's profile is written | `benchmark-collector profile crate:ryo_table --by-crate "
                    "--observers all --out /tmp/ryo_table-profile` | exits 0 and writes by-crate.json |\n"
                    "| I4 | the crate is in every per-crate measure | see I4 below | prints nothing |\n")
    text = text.replace("prints the crate within +0.2% |\n", "prints the crate within +0.2% |\n" + profile_rows, 1)
    text = text.replace("done\n```\n", "done\n```\n\n```bash\n# I4: every per-crate measure has the crate.\n"
                        "python3 $C/checks/profiling.py outputs /tmp/ryo_table-profile --crate ryo_table\n```\n", 1)
    return re.sub(r"<([^<>\n]+)>", lambda m: re.sub(r"\W+", "_", m.group(1)).strip("_") or "x", text)
