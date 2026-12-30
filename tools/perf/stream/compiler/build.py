"""Use the workspace's real query planner to produce the event benchmark input."""

import argparse
import json
import os
import shutil
import subprocess
import tempfile
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
RYO = ROOT / "projects/ryo"
ADAPTERS = RYO / "crates/languages/providers/adapters"
PACK = ADAPTERS / "json/benchmarks/linters/eslint-json"
LIBRARIES = {
    "instrumentation": ("idiomatic-instrumentation", ROOT / "tools/perf/instrumentation/interface"),
    "ryo_language": ("idiomatic-sh-ryo-language", ADAPTERS.parent / "interface"),
    "ryo_json": ("idiomatic-sh-ryo-json", ADAPTERS / "json"),
    "ryo_plan": ("idiomatic-sh-ryo-plan", RYO / "crates/kernel/plan"),
    "ryo_relations": ("idiomatic-sh-ryo-relations", RYO / "crates/kernel/relations"),
    "ryo_ryoql": ("idiomatic-sh-ryo-ryoql", RYO / "crates/kernel/ryoql"),
}


def inputs(pack: Path) -> str:
    metadata = tomllib.loads((pack / "benchmark.toml").read_text())
    if metadata["language"] != "json" or metadata["ruleset"] not in {"all", "recommended"}:
        raise ValueError("this binding requires a complete JSON pack")
    modules = metadata.get("query-modules", {})
    rows = [f"{name}\t{pack / path}" for name, path in sorted(modules.items())]
    rows.append("-")
    for rule in sorted((pack / "rules").iterdir()):
        if rule.is_dir():
            path = rule / "query.ryoql"
            if not path.is_file():
                raise FileNotFoundError(path)
            rows.append(f"{rule.name}\t{path}")
    return "\n".join(rows) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--pack", type=Path, default=PACK)
    parser.add_argument("--check", action="store_true", help="run Clippy on the offline compiler")
    args = parser.parse_args()
    output = args.output.resolve()
    output.parent.mkdir(exist_ok=True, parents=True)
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
    target.mkdir(exist_ok=True, parents=True)
    manifest = [
        "[workspace]",
        "[package]",
        'name = "standalone-pack-lower"',
        'version = "0.0.0"',
        'edition = "2024"',
        "publish = false",
        "[[bin]]",
        'name = "stream-lower"',
        "path = " + json.dumps(str(HERE / "lower.rs")),
        "[dependencies]",
        'serde_json = "1"',
    ]
    for key, (package, path) in LIBRARIES.items():
        manifest.append(f'{key} = {{ package = "{package}", path = {json.dumps(str(path))} }}')
    with tempfile.TemporaryDirectory(dir=target) as tmp:
        folder = Path(tmp)
        cargo = folder / "Cargo.toml"
        cargo.write_text("\n".join(manifest) + "\n")
        shutil.copyfile(RYO / "Cargo.lock", folder / "Cargo.lock")
        request = folder / "request"
        request.write_text(inputs(args.pack.resolve()))
        command = ["--offline", "--manifest-path", cargo, "--target-dir", target]
        subprocess.run(["cargo", "build", *command], check=True, cwd=ROOT)
        if args.check:
            subprocess.run(["cargo", "clippy", "--locked", *command, "--", "-D", "warnings"], check=True, cwd=ROOT)
        data = subprocess.check_output([target / "debug/stream-lower", request])
        rules = json.loads(data)
        output.write_bytes(data)
        clauses = sum(len(rule["clauses"]) for rule in rules)
        print(f"Compiled {len(rules)} rules and {clauses} clauses into {output}")


if __name__ == "__main__":
    main()
