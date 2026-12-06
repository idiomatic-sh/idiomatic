"""Check declaration locations on measure's resolved placement in a disposable proof snapshot."""
import argparse
import json
from pathlib import Path
import subprocess

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("snapshot", type=Path)
args = parser.parse_args()
root = args.snapshot.resolve() / "crates/ryo"
manifest = Path("crates/domain/idiomatic-sh-ryo-measure/Cargo.toml")
path = root / manifest
tm = "/workspaces/ryo-reference-images/2a207464c/tm"

def findings():
    result = subprocess.run([tm, "check", "--format", "json", manifest], cwd=root, capture_output=True)
    if result.returncode not in (0, 1) or not result.stdout:
        raise SystemExit(result.stderr.decode())
    return [finding for finding in json.loads(result.stdout)["findings"]
            if finding["rule"] == "idiomatic.ryo/no-normal-dependencies"]

original = path.read_text()
try:
    plant = original.rstrip() + "\n"
    lines = []
    for cfg, alias in (("unix", "first"), ("windows", "second")):
        plant += f"\n[target.'cfg({cfg})'.dependencies]\n"
        lines.append(len(plant.splitlines()) + 1)
        plant += f'{alias} = {{ package = "idiomatic-sh-ryo-table", path = "../idiomatic-sh-ryo-table" }}\n'
    path.write_text(plant)
    actual = findings()
    starts = sorted(row["line"] for row in actual)
    if starts != lines:
        raise SystemExit(f"Expected declaration lines {lines}, got {actual}")
    print(f"Two target-specific declarations reported at lines {starts}.")
finally:
    path.write_text(original)
if findings():
    raise SystemExit("Measure still reports a normal dependency after restoration.")
print("Restored measure manifest: zero normal dependencies.")
