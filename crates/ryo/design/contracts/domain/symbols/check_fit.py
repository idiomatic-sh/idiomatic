"""Run the downstream symbols API tests against the library built from the locked Ryo workspace."""

import json
from pathlib import Path
import re
import subprocess
import tempfile

DOSSIER = Path(__file__).resolve().parent
RYO = DOSSIER.parents[3]
PACKAGE = "idiomatic-sh-ryo-symbols"
CASES = {"caller_uses_the_public_data_and_service_contracts", "compact_capacity", "generic_dictionary_contract"}


def check_fit(source):
    workspace = RYO / "tmp/Cargo.toml"
    records = subprocess.check_output(
        ["cargo", "build", "--manifest-path", workspace, "--locked", "--offline", "--all-features",
         "-p", PACKAGE, "--lib", "--message-format=json"], text=True, cwd=RYO,
    )
    manifest = RYO / "crates/domain" / PACKAGE / "Cargo.toml"
    libraries, dependencies = [], set()
    for line in records.splitlines():
        artifact = json.loads(line)
        if artifact["reason"] == "compiler-artifact":
            for path in map(Path, artifact["filenames"]):
                if path.suffix == ".rlib":
                    dependencies.add(path.parent)
                    if artifact["manifest_path"] == str(manifest) and artifact["target"]["name"] == "ryo_symbols":
                        libraries.append(path)
    if len(libraries) != 1:
        raise ValueError(f"expected one compiled symbols library for {manifest}, found {libraries}")

    with tempfile.TemporaryDirectory() as directory:
        binary = Path(directory) / "fit"
        rustc = ["rustc", "--edition=2024", "--test", "-Dwarnings", source, "--extern", f"ryo_symbols={libraries[0]}"]
        for path in sorted(dependencies):
            rustc.extend(["-L", f"dependency={path}"])
        subprocess.run([*rustc, "-o", binary], cwd=RYO, check=True)
        output = subprocess.check_output([binary, "--format", "pretty"], text=True)
        print(output, end="")
        passed = set(re.findall(r"^test (\w+) \.\.\. ok$", output, re.MULTILINE))
        if passed != CASES or "0 failed; 0 ignored;" not in output:
            raise ValueError(f"expected {sorted(CASES)} to pass, found {sorted(passed)}")


if __name__ == "__main__":
    check_fit(DOSSIER / "tests/fit.rs")
