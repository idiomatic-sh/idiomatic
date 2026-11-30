#!/usr/bin/env python3
"""facts.py [CONTRACTS_DIR] [--crate <folder/crate>]: no fact is lost when commentary is removed (owner, 30 Nov: "i didnt ask
you to throw away your scoping, i asked to you to scrub useless commentary").

For each crate folder, takes every FACT TOKEN from the folder's pages as they were before the rewrite (git commit
18caa5154: summary.md, sheet.md, brief.md, api.txt, trial/spike notes) and checks that each still appears somewhere in the
folder's current pages (spec.md, brief.md, sheet.md, api.txt, moves.tsv, tests.tsv, any other .md) or in the crate's ledger
`rewrite-ledger/<folder>__<crate>.tsv`, which lists tokens that were history only:  token<TAB>history<TAB>why.

A fact token is: a backticked span (an identifier, path, command, point name), a file path, a quoted dotted name
("programs.load"), a number with a unit (ms, s, MB, MiB, KB, %, lines, rows, tests, cases, calls, instructions), or a
named id such as M48 or REQ-X-1. Tokens that are themselves history markers (dates, pass names, bead ids) are skipped.
Prints one line per missing token (crate, token, the old file it came from); prints nothing when every fact survived.
"""
import glob, os, re, signal, subprocess, sys
signal.signal(signal.SIGPIPE, signal.SIG_DFL)

ROOT = next((a for a in sys.argv[1:] if not a.startswith("--") and not a.startswith("domain") and "/" not in a or os.path.isdir(a)), None) or os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REPO = "/workspaces/ryo-poc-evidence/next"
BASE = "18caa5154"
PREFIX = "build/ports/stage2/contracts/"
FOLDERS = ["domain/measure", "domain/table", "domain/tree", "domain/symbols", "domain/relations", "domain/operators",
           "domain/ryoql", "domain/plan", "domain/programs", "application/screen", "application/execute",
           "application/project", "outbound/language", "outbound/store", "outbound/cache", "outbound/corpus",
           "outbound/scheduler", "outbound/profile", "languages", "inbound/lint", "inbound/validate", "edges/sdk",
           "edges/cli", "benchmarks"]
only = sys.argv[sys.argv.index("--crate") + 1] if "--crate" in sys.argv else None
HISTORY = re.compile(r"(\b\d{1,2} (Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)\b|ryo-fmx[\w.]*|\bbead\b|\b(RECHECK|HANDOFF|PICKS|SCOPE-R\d|GAPS|FLAGS|SIMPLER|ADAPTERS|PRODUCT-ALLOFF|OPT-IN|PROFILING|RECONCILE|REVIEW|DOMAIN|TM|ADV|SPIKE|FACT|MOVE|DI|SURFACE|CONSIST|STUB|SYS|OWNER|PRECHECK|KIT-CELLS|VERIFY)\b \d)")
PAT = [re.compile(r"`([^`\n]{2,160})`"),
       re.compile(r"\b((?:[\w.-]+/)+[\w.-]+\.(?:rs|md|tsv|toml|py|sh|txt|json|lock|yml))\b"),
       re.compile(r"\"([a-z_]+(?:\.[a-z_<>]+)+)\""),
       re.compile(r"\b(\d[\d,]*(?:\.\d+)? ?(?:ms|s|MB|MiB|KB|KiB|GB|%|lines|rows|tests|cases|calls|instructions|files))\b"),
       re.compile(r"\b(M\d{1,2}|REQ-[A-Z]+-\d+)\b")]

def old_files(folder):
    out = subprocess.run(["git", "-C", REPO, "ls-tree", "-r", "--name-only", BASE, PREFIX + folder + "/"],
                         capture_output=True, text=True).stdout.split()
    return [f for f in out if f.endswith((".md", ".txt")) and "/scope-" not in f]

def tokens(text):
    found = set()
    for line in text.splitlines():
        for p in PAT:
            for m in p.finditer(line):
                t = m.group(1).strip()
                if len(t) < 3 or HISTORY.search(t):
                    continue
                found.add(t)
    return found

def norm(s):
    return re.sub(r"\s+", " ", s)

missing = 0
for folder in FOLDERS:
    if only and folder != only:
        continue
    cur = ""
    for f in glob.glob(os.path.join(ROOT, folder, "**", "*"), recursive=True):
        if os.path.isfile(f) and f.endswith((".md", ".txt", ".tsv")):
            cur += open(f, encoding="utf-8", errors="replace").read() + "\n"
    ledger = os.path.join(ROOT, "rewrite-ledger", folder.replace("/", "__") + ".tsv")
    if os.path.exists(ledger):
        cur += open(ledger, encoding="utf-8").read()
    cur = norm(cur)
    for path in old_files(folder):
        text = subprocess.run(["git", "-C", REPO, "show", f"{BASE}:{path}"], capture_output=True, text=True).stdout
        for t in sorted(tokens(text)):
            if norm(t) not in cur:
                print(f"{folder}\t{t}\t{path.removeprefix(PREFIX)}")
                missing += 1
sys.exit(1 if missing else 0)
