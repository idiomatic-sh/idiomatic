"""Acceptance checks run by the benchmark work order in the assembled checkout."""
import argparse
import json
import math
from pathlib import Path
import re
import subprocess
import tempfile

LANGUAGES = "css go html json markdown python rust toml typescript".split()
PROFILE = re.compile(r"ryo_profile|idiomatic_sh_ryo_profile|profile_tools|Instruments(?:On|Clock|RunCounters)Adapter")
PLAIN = re.compile(PROFILE.pattern + r"|RecordingInstruments|Crossings|CountingStore|dhat")
CLOCKS = "prep read_parse first second project assembly admission bound_proofs worker_cpu".split()


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def dependencies(root, *, sources=False):
    """Read Cargo's package names even for renamed dependency keys, including test dependencies."""
    manifests = {
        "tools/benchmark": ["sdk", *LANGUAGES],
        "tools/benchmark_contracts": ["sdk"],
        "tools/profile_tools": [],
        "crates/ryo/benchmarks/lint_images": ["sdk", "python", "rust", "typescript", "measure", "profile"],
        "crates/tastemaker/benchmarks/project/live": ["sdk", *LANGUAGES],
    }
    for language, linter in [("python", "ruff"), ("typescript", "oxlint"), ("rust", "clippy")]:
        manifests[f"crates/ryo/crates/languages/idiomatic-sh-ryo-{language}/benchmarks/linters/{linter}"] = [
            "sdk", language,
        ]
    for directory, allowed in manifests.items():
        manifest = (root / directory / "Cargo.toml").resolve()
        metadata = json.loads(subprocess.check_output([
            "cargo", "metadata", "--offline", "--no-deps", "--format-version", "1", "--manifest-path", manifest,
        ]))
        package = next(p for p in metadata["packages"] if Path(p["manifest_path"]) == manifest)
        for dep in ([] if sources else package["dependencies"]):
            name = dep["name"]
            if name == "idiomatic-sh-ryo" or name.startswith("idiomatic-sh-ryo-"):
                require(name in {"idiomatic-sh-ryo-" + item for item in allowed}, f"{manifest}: {name}")
        if not sources:
            continue
        paths = {"ryo_" + name for name in allowed}
        if directory.endswith("/lint_images"):
            paths.add("ryo_lint_images")
        paths.update((dep["rename"] or dep["name"]).replace("-", "_") for dep in package["dependencies"]
                     if dep["name"] in {"idiomatic-sh-benchmark", "idiomatic-sh-benchmark-contracts"})
        for source in manifest.parent.rglob("*.rs"):
            if "target" in source.relative_to(manifest.parent).parts:
                continue
            for number, line in enumerate(source.read_text().splitlines(), 1):
                for name in re.findall(r"\b(ryo_[a-z_]+)::", line):
                    require(name in paths, f"{source}:{number}: {name}")


def symbols(images, product):
    """Require readable nonempty symbol tables and use the metered twins as positive controls."""
    for binary in [product, *(images / n for n in ("tm", "vec", "vec_ts", "vec_rust"))]:
        table = subprocess.check_output(["nm", "-C", "--defined-only", binary], text=True)
        require(table.strip() and not PLAIN.search(table), f"{binary}: incomplete or contaminated symbols")
    for name in ("vec_metered", "vec_ts_metered", "vec_rust_metered"):
        table = subprocess.check_output(["nm", "-C", "--defined-only", images / name], text=True)
        require(PROFILE.search(table), f"{name}: missing positive profiling control")


def clocks(images, tree):
    """Run a real Ruff fixture twice, verify records independently, and compare the emitted findings."""
    images, tree = images.resolve(), tree.resolve()
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        (root / "bad.py").write_text("try:\n    pass\nexcept:\n    pass\n")
        data = {"root": str(root), "files": ["bad.py"], "selected_rules": ["E722"]}
        request = root / "request.json"
        request.write_text(json.dumps(data))
        pack = tree / "crates/ryo/crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff"
        for name in ("vec", "vec_metered"):
            output = root / (name + ".jsonl")
            child = subprocess.run([images / name, pack, request, output], cwd=root, check=True,
                                   capture_output=True, text=True)
            lines = child.stderr.splitlines()
            live = [s for s in lines if s.startswith("CHECK_SESSION live ")]
            real = [s for s in lines if s.startswith("CHECK_SESSION clocks ")]
            meters = [s for s in lines if s.startswith("METER\t")]
            require(len(live) == 1, name + ": missing or duplicate live record")
            counts = dict(s.split("=", 1) for s in live[0].split()[2:])
            require(all(float(counts[k]) == 0 for k in CLOCKS[:7]), name + ": expected live placeholders")
            if name == "vec":
                require(not real and not meters, name + ": unexpected diagnostic records")
            else:
                require(len(real) == 1 and meters, name + ": incomplete diagnostic output")
                values = dict(s.split("=", 1) for s in real[0].split()[2:])
                require(set(values) == set(CLOCKS), name + ": unexpected clock keys")
                require(all(math.isfinite(float(values[k])) for k in CLOCKS), name + ": invalid reading")
                require(any(float(values[k]) > 0 for k in CLOCKS[:6]), name + ": no measured work")
                trace = json.loads((root / "trace.json").read_bytes())
                events = trace if isinstance(trace, list) else trace["traceEvents"]
                require(any(e.get("name", "").startswith("python.walk.") for e in events),
                        name + ": missing Python walk event")
                tools = {}
                for record in meters:
                    _, point, library, tool, *_ = record.split("\t")
                    tools.setdefault((library, point), set()).add(tool)
                require(any(len(names) > 1 for names in tools.values()), "missing independent tool rows")
        require((root / "vec.jsonl").read_bytes() == (root / "vec_metered.jsonl").read_bytes(), "answers differ")
        require(any(json.loads(s)["rule"] == "E722" for s in (root / "vec.jsonl").read_text().splitlines()),
                "fixture did not exercise E722")


def meter(directory):
    """Read the combined kit's independent point, library and tool records from the diagnostic capture."""
    records = [line.split("\t") for line in (directory / "meter.txt").read_text().splitlines()
               if line.startswith("METER\t")]
    require(records and all(len(row) >= 5 for row in records), "missing or incomplete meter evidence")
    keys = {(row[1], row[2], row[3]) for row in records}
    require(len(keys) == len(records), "duplicate point/library/tool row")
    require(any(point.startswith("sdk.linter.") for point, _, _ in keys), "missing SDK linter evidence")
    require(any(point.startswith("python.walk.") for point, _, _ in keys), "missing Python evidence")
    require({tool for _, _, tool in keys} == {"hardware", "trace", "counts", "run_counters", "clock"},
            "incomplete combined kit")


def matrix(run, build, *libraries):
    """Join the run and build kinds for comparison with the per-library profile matrix."""
    data = json.loads((run / "by-crate.json").read_bytes())
    built = json.loads((build / "by-crate.json").read_bytes())["kinds"]
    for kind in ("P39-binary-bytes", "P40-compile-s"):
        require(kind in built and kind not in data["kinds"], "missing or duplicate " + kind)
        data["kinds"][kind] = built[kind]
    with tempfile.TemporaryDirectory() as combined:
        (Path(combined) / "by-crate.json").write_text(json.dumps(data))
        command = ["python3", Path(__file__).resolve().parents[1] / "checks/profiling.py", "outputs", combined]
        if libraries:
            command.extend(["--crate", str(libraries[0])])
        subprocess.run(command, check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("check", choices=["matrix", "meter", "sources", "dependencies", "symbols", "clocks"])
    parser.add_argument("paths", nargs="+", type=Path)
    args = parser.parse_args()
    {"matrix": matrix, "meter": meter, "sources": lambda root: dependencies(root, sources=True), "dependencies": dependencies, "symbols": symbols, "clocks": clocks}[args.check](*args.paths)
