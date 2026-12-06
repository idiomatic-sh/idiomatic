#!/usr/bin/env python3
"""prose.py [CONTRACTS_DIR]: the contract docs pass vale (the repository's Idiomatic style, .vale/styles/Idiomatic at the
repository root; owner: "can you install vale.sh to enforce our docs?"). In the tree, .vale.ini's StylesPath reaches the root's
styles; outside it (the evidence folder), the root's styles do not exist and the folder's own copy in .vale/styles is used. Checks every crate's spec.md and brief.md, the templates, and the shared pages a reader uses.
Prints vale's error lines and exits 1 on any error; prints nothing when clean. Warnings are shown with --warnings.
Needs vale 3.28.1 on PATH (`uv tool install vale==3.28.1.0`)."""
import glob, os, subprocess, sys, tempfile

ROOT = next((a for a in sys.argv[1:] if not a.startswith("--")), os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SHARED = ["BUILD.md", "START.md", "PATTERN.md", "REVIEW-CHECKLIST.md", "profiling.md", "gate-outcome.md",
          "gate-nocopy.md", "levers.md", "mechanisms.md", "tm-entries.md", "scope-build.md", "upgrades.md",
          "templates/spec.md",
          "templates/brief.md"]
files = sorted(glob.glob(os.path.join(ROOT, "*/*/spec.md")) + glob.glob(os.path.join(ROOT, "*/spec.md"))
               + glob.glob(os.path.join(ROOT, "*/*/brief.md")) + glob.glob(os.path.join(ROOT, "languages/brief.md"))
               + glob.glob(os.path.join(ROOT, "benchmarks/brief.md"))
               + glob.glob(os.path.join(ROOT, "*/*/sheet.md")) + glob.glob(os.path.join(ROOT, "languages/sheet.md"))
               + glob.glob(os.path.join(ROOT, "benchmarks/sheet.md")))
files = [f for f in files if "/inbound/describe/" not in f] + [os.path.join(ROOT, s) for s in SHARED if os.path.exists(os.path.join(ROOT, s))]
level = "warning" if "--warnings" in sys.argv else "error"
config = os.path.join(ROOT, ".vale.ini")
text = open(config, encoding="utf-8").read()
styles = next(l.split("=", 1)[1].strip() for l in text.splitlines() if l.startswith("StylesPath"))
if not os.path.isdir(os.path.join(ROOT, styles)):
    own = tempfile.NamedTemporaryFile("w", suffix=".ini", delete=False, encoding="utf-8")
    own.write(text.replace(f"StylesPath = {styles}", f"StylesPath = {os.path.join(ROOT, '.vale', 'styles')}"))
    own.close()
    config = own.name
try:
    out = subprocess.run(["vale", f"--config={config}", "--output=line", f"--minAlertLevel={level}", *files],
                         cwd=ROOT, capture_output=True, text=True)
finally:
    if config != os.path.join(ROOT, ".vale.ini"):
        os.unlink(config)
if out.stderr:
    print(out.stderr, file=sys.stderr, end="")
lines = [l for l in out.stdout.splitlines() if l.strip()]
for l in lines:
    print(os.path.relpath(l, ROOT) if l.startswith(ROOT) else l)
sys.exit(out.returncode or int(bool(lines)))
