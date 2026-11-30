#!/usr/bin/env python3
"""prose.py [CONTRACTS_DIR]: the contract docs pass vale (rules in .vale/styles/Ryo; owner: "can you install vale.sh to
enforce our docs?"). Checks every crate's spec.md and brief.md, the templates, and the shared pages a reader uses.
Prints vale's error lines and exits 1 on any error; prints nothing when clean. Warnings are shown with --warnings.
Needs vale 3.28.1 on PATH (`uv tool install vale==3.28.1.0`)."""
import glob, os, subprocess, sys

ROOT = next((a for a in sys.argv[1:] if not a.startswith("--")), os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SHARED = ["BUILD.md", "START.md", "PATTERN.md", "REVIEW-CHECKLIST.md", "profiling.md", "flags-audit.md", "gate-outcome.md",
          "gate-nocopy.md", "levers.md", "mechanisms.md", "tm-entries.md", "shared-vocabulary.md", "domain-interfaces.md",
          "semantic.md", "templates/spec.md", "templates/brief.md"]
files = sorted(glob.glob(os.path.join(ROOT, "*/*/spec.md")) + glob.glob(os.path.join(ROOT, "*/spec.md"))
               + glob.glob(os.path.join(ROOT, "*/*/brief.md")) + glob.glob(os.path.join(ROOT, "languages/brief.md"))
               + glob.glob(os.path.join(ROOT, "benchmarks/brief.md"))
               + glob.glob(os.path.join(ROOT, "*/*/sheet.md")) + glob.glob(os.path.join(ROOT, "languages/sheet.md"))
               + glob.glob(os.path.join(ROOT, "benchmarks/sheet.md")))
files = [f for f in files if "/inbound/describe/" not in f] + [os.path.join(ROOT, s) for s in SHARED if os.path.exists(os.path.join(ROOT, s))]
level = "warning" if "--warnings" in sys.argv else "error"
out = subprocess.run(["vale", "--output=line", f"--minAlertLevel={level}", *files], cwd=ROOT, capture_output=True, text=True)
lines = [l for l in out.stdout.splitlines() if l.strip()]
for l in lines:
    print(os.path.relpath(l, ROOT) if l.startswith(ROOT) else l)
sys.exit(1 if lines else 0)
