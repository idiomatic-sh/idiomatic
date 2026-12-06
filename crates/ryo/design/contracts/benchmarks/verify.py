"""Acceptance checks run by the benchmark work order in the assembled checkout."""
import argparse
import json
import math
import os
import shutil
import shlex
from pathlib import Path
import re
import runpy
import subprocess
import sys
import tempfile

LANGUAGES = "css go html json markdown python rust toml typescript".split()
PROFILE = re.compile(r"ryo_profile|idiomatic_sh_ryo_profile|profile_tools|Instruments(?:On|Clock|RunCounters)Adapter|RecordingInstruments")
PLAIN = re.compile(PROFILE.pattern + r"|RecordingInstruments|Crossings|CountingStore|dhat")
CLOCKS = "prep read_parse first second project assembly admission bound_proofs worker_cpu".split()


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def dependencies(root, *, sources=False):
    """Read Cargo's package names even for renamed dependency keys, including test dependencies."""
    manifests = {
        "tools/benchmark": ["sdk"],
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
        require(not package["features"], f"{manifest}: benchmark packages declare no features")
        for dep in ([] if sources else package["dependencies"]):
            name = dep["name"]
            ryo_package = name.startswith("idiomatic-sh-ryo") or name in {
                "idiomatic-sh-benchmark", "idiomatic-sh-benchmark-contracts", "idiomatic-sh-profile-tools"}
            if ryo_package:
                require(name != package["name"], f"{manifest}: self dependency")
                require("fixtures" not in dep["features"], f"{manifest}: {name}/fixtures")
            if name == "idiomatic-sh-ryo" or name.startswith("idiomatic-sh-ryo-"):
                require(name in {"idiomatic-sh-ryo-" + item for item in allowed}, f"{manifest}: {name}")
        if not sources:
            actual = {dep["name"] for dep in package["dependencies"] if dep["name"].startswith("idiomatic-sh-ryo")}
            require(actual == {"idiomatic-sh-ryo-" + item for item in allowed}, f"{manifest}: Ryo dependency inventory")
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


def symbols(images, product, tree=Path(".")):
    """Require readable nonempty symbol tables and use the metered twins as positive controls."""
    for binary in [product, *(images / n for n in ("tm", "vec", "vec_ts", "vec_rust"))]:
        table = subprocess.check_output(["nm", "-C", "--defined-only", binary], text=True)
        forbidden = PROFILE if binary == product else PLAIN
        require(table.strip() and not forbidden.search(table), f"{binary}: incomplete or contaminated symbols")
    clocks(images, tree)


def clocks(images, tree):
    """Exercise each plain/diagnostic pair on a frozen language fixture."""
    for args in [
        ("vec", "python", "ruff", "E722", "bad.py", "try:\n    pass\nexcept:\n    pass\n"),
        ("vec_ts", "typescript", "oxlint", "eslint.no-debugger", "case.ts", "debugger;\n"),
        ("vec_rust", "rust", "clippy", "empty_loop", "src/lib.rs", "pub fn f() -> ! {\n    loop {}\n}\n"),
    ]:
        check_pair(images.resolve(), tree.resolve(), *args)


def check_pair(images, tree, image, language, linter, rule, filename, contents):
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        source = root / filename
        source.parent.mkdir(parents=True, exist_ok=True)
        source.write_text(contents)
        request = root / "request.json"
        request.write_text(json.dumps({"root": str(root), "files": [filename], "selected_rules": [rule]}))
        pack = tree / f"crates/ryo/crates/languages/idiomatic-sh-ryo-{language}/benchmarks/linters/{linter}"
        manifest = tree / "crates/ryo/benchmarks/lint_images/Cargo.toml"
        deps = subprocess.check_output(["cargo", "tree", "--offline", "--manifest-path", manifest,
                                        "-e", "normal", "--prefix", "none"], text=True)
        require(re.search(r"^idiomatic-sh-ryo-profile v", deps, re.M), "missing normal profile dependency")
        entry = (manifest.parent / "bin" / (image + "_metered.rs"))
        if not entry.exists():
            entry = manifest.parent / "src/bin" / (image + "_metered.rs")
        require("ryo_profile" in entry.read_text(), f"{entry}: missing diagnostic composition")
        invalid = root / "invalid.json"
        invalid.write_text(json.dumps(dict(json.loads(request.read_bytes()), parser_configuration="unsupported-target")))
        for name in (image, image + "_metered"):
            absent = root / (name + "-refused.jsonl")
            refused = subprocess.run([images / name, pack, invalid, absent], cwd=root, capture_output=True, text=True)
            require(refused.returncode != 0 and "unsupported provider settings unsupported-target" in refused.stderr
                    and not absent.exists(), f"{name}: invalid provider did not refuse before output creation")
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
            if name == image:
                require(not real and not meters, name + ": unexpected diagnostic records")
            else:
                require(len(real) == 1 and meters, name + ": incomplete diagnostic output")
                values = dict(s.split("=", 1) for s in real[0].split()[2:])
                require(set(values) == set(CLOCKS), name + ": unexpected clock keys")
                require(all(math.isfinite(float(values[k])) for k in CLOCKS), name + ": invalid reading")
                require(any(float(values[k]) > 0 for k in CLOCKS[:6]), name + ": no measured work")
                trace = json.loads((root / "trace.json").read_bytes())
                events = trace if isinstance(trace, list) else trace["traceEvents"]
                require(any(e.get("name", "").startswith(language + ".walk.") for e in events),
                        name + ": missing language walk event")
                tools = {}
                for record in meters:
                    _, point, library, tool, *_ = record.split("\t")
                    tools.setdefault((library, point), set()).add(tool)
                five = {"clock", "counts", "trace", "hardware", "run_counters"}
                require(all(names == five for names in tools.values()), "incomplete metered point tool set")
                require(("ryo_" + language, language + ".walk.finished") in tools,
                        "missing exercised provider point")
                runpy.run_path(str(CHECK))["check_trace"](events, "\n".join(meters))
        require((root / (image + ".jsonl")).read_bytes() == (root / (image + "_metered.jsonl")).read_bytes(), "answers differ")
        require(any(json.loads(s)["rule"] == rule for s in (root / (image + ".jsonl")).read_text().splitlines()),
                f"fixture did not exercise {rule}")
        if language == "python":
            configured = dict(json.loads(request.read_bytes()), parser_configuration="python-target=3.10")
            request.write_text(json.dumps(configured))
            for name in (image, image + "_metered"):
                output = root / (name + "-py310.jsonl")
                subprocess.run([images / name, pack, request, output], cwd=root, check=True, capture_output=True)
                require(output.read_bytes() == (root / (name + ".jsonl")).read_bytes(),
                        f"{name}: configured Python lost the bare-except finding")



def meter(directory):
    """Read the combined kit's independent point, library and tool records from the diagnostic capture."""
    records = [line.split("\t") for line in (directory / "meter.txt").read_text().splitlines()
               if line.startswith("METER\t")]
    require(records and all(len(row) >= 5 for row in records), "missing or incomplete meter evidence")
    keys = {(row[1], row[2], row[3]) for row in records}
    require(len(keys) == len(records), "duplicate point/library/tool row")
    data = profile(directory)
    target = data["target"]
    language = {"image:vec_metered": "python", "image:vec_ts_metered": "typescript",
                "image:vec_rust_metered": "rust"}.get(target)
    require(language, f"unexpected metered image {target}")
    expected = {"clock", "counts", "trace", "hardware", "run_counters"}
    trace = json.loads((directory / "trace.json").read_bytes())
    events = trace if isinstance(trace, list) else trace["traceEvents"]
    checker = runpy.run_path(str(CHECK))
    checker["check_trace"](events, (directory / "meter.txt").read_text())
    expected_points = data["expected_points"]
    mandatory = {("ryo", "sdk.linter.new"), ("ryo", "sdk.linter.lint"),
                 ("ryo_" + language, language + ".walk.finished")}
    pairs = {(lib, point) for lib, group in expected_points.items() for point in group}
    require(mandatory <= pairs, "incomplete fixture point inventory")
    require({(lib, point, tool) for lib, point in pairs for tool in expected} ==
            {(lib, point, tool) for point, lib, tool in keys}, "point/library/tool inventory differs")
    for _, point, lib, tool, *fields in records:
        values = dict(field.split("=", 1) for field in fields)
        calls = int(values["calls"])
        require(calls > 0 and len(values) == len(fields), f"invalid {point}/{tool} record")
        if tool == "counts":
            for outcome, count in expected_points[lib][point].items():
                require(int(values[outcome]) == count, f"wrong {lib}/{point}/{outcome}")
    problems = []
    checker["check_outputs"](data, (directory / "meter.txt").read_text(), checker["matrix"](str(CHECK.parents[1])),
                             "instrumentation", problems)
    # Native-only point captures need not run the out-of-process profilers.
    point_errors = [msg for msg in problems if not re.match(r"^(MISSING P[0-9]+ |INVALID (UNIT|BREAKDOWN|COMPONENT) |NONZERO P[0-9]+ )", msg)]
    require(not point_errors, "\n".join(point_errors))


def profile(directory):
    return json.loads((directory / "by-crate.json").read_bytes())


CHECK = Path(__file__).resolve().parents[1] / "checks/profiling.py"
BUILD_KINDS = ("P39-binary-bytes", "P40-compile-s")
BENCH_ONLY = set("benchmark benchmark_contracts profile_tools ryo_replay ryo_profile ryo_profiler ryo_go ryo_html ryo_css "
                 "ryo_markdown ryo_json ryo_toml".split())


def raw(directory, row):
    path = (directory / row["artifact"]).resolve()
    require(path.is_relative_to(directory.resolve()), f"artifact outside capture {path}")
    require(path.is_file() and path.stat().st_size, f"missing raw evidence {path}")
    return path


def startup_ir(report, image):
    """Reconcile exclusive per-function Ir with the complete, identified plain or metered run."""
    command, = [line[4:].strip() for line in report.read_text().splitlines() if line.startswith("cmd:")]
    arguments = shlex.split(command)
    require(Path(arguments[0]).name == image, f"wrong Callgrind executable for {image}")
    annotated = subprocess.check_output(["callgrind_annotate", "--inclusive=no", "--show=Ir", "--threshold=100",
                                         "--show-percs=no", "--auto=no", str(report)], text=True)
    raw_total, = re.findall(r"(?m)^\s*([\d,]+)\s+PROGRAM TOTALS$", annotated)
    total = int(raw_total.replace(",", ""))
    body = annotated.split("file:function", 1)[1]
    entries = [(int(amount.replace(",", "")), symbol) for amount, symbol in
               re.findall(r"(?m)^\s*([\d,]+)\s+([^\n]+)$", body)]
    require(total > 0 and sum(amount for amount, _ in entries) == total, "incomplete startup instruction attribution")
    require(any(re.search(r"(?:/crates/ryo/|\bryo(?:_\w+)?::)", symbol) and count > 0 for count, symbol in entries),
            f"missing product debug attribution for {image}")
    shared = recorded = 0
    for count, entry in entries:
        source, _, function = entry.partition(":")
        # A product function generic over Off still belongs to the product.
        if "/tools/instrumentation/src/" in source or function.lstrip("<").startswith("instrumentation::"):
            shared += count
        if "/tools/instrumentation/src/recording.rs" in source or function.lstrip("<").startswith("instrumentation::recording::"):
            recorded += count
    return shared, recorded, arguments[1:]


def off_startup(directory, startup, control, row):
    """Require measured zero on the actual Off binary and sensitivity on its same-revision metered twin."""
    image = startup["target"].removeprefix("image:")
    require(startup["target"] == "image:" + image and startup["workload"] == "zero-file", "expected plain zero-file image")
    require(control["target"] == startup["target"] + "_metered" and control["revision"] == startup["revision"]
            and control["workload"] == startup["workload"],
            "wrong metered control for Off startup")
    plain, _, plain_args = startup_ir(raw(directory, row), image)
    _, recorded, metered_args = startup_ir(raw(directory, control), image + "_metered")
    require(plain_args == metered_args, "startup controls ran different arguments")
    require(type(row["value"]) is int and row["value"] == plain == 0,
            "plain startup executed attributable instrumentation instructions")
    require(recorded > 0, "metered control has no attributable recorder instructions")


def build_amount(build, receipt, measure, identity, library):
    artifact = raw(build, receipt)
    if measure == "P39":
        require(artifact.name == identity + ".nm", f"wrong image symbol table for {identity}")
        symbols = receipt["symbols"]
        require(symbols and all(re.search(r"(?<![\w:])" + re.escape(library) + r"::", name)
                                for name in symbols.values()), f"unattributed symbols in {identity}")
        matched = {}
        for line in artifact.read_text().splitlines():
            fields = line.split(None, 3)
            if len(fields) == 4 and fields[0] in symbols and fields[3] == symbols[fields[0]]:
                matched[fields[0]] = int(fields[1], 16)
        require(set(matched) == set(symbols), f"missing attributed symbol in {identity}")
        return sum(matched.values())
    # Cargo stores its original per-unit timing records in the HTML report's UNIT_DATA array.
    text = artifact.read_text()
    start = re.search(r"\b(?:const|var|let)\s+UNIT_DATA\s*=\s*", text)
    require(start, "missing Cargo timing records")
    units, _ = json.JSONDecoder().raw_decode(text[start.end():])
    index = receipt["unit_index"]
    package_id = receipt["package_id"]
    require(type(index) is int and index >= 0 and identity == f"{package_id}/{index}",
            "wrong Cargo compilation unit")
    metadata = json.loads(raw(build, {"artifact": receipt["metadata"]}).read_bytes())
    package = next(pkg for pkg in metadata["packages"] if pkg["id"] == package_id)
    require(any(t["name"] == library for t in package["targets"]), f"wrong Cargo library for {identity}")
    matches = [u for u in units if u["i"] == index]
    require(len(matches) == 1, "missing or ambiguous Cargo timing unit")
    unit = matches[0]
    require((unit["name"], unit["version"]) == (package["name"], package["version"])
            and unit["target"] == receipt["target"], f"wrong Cargo timing for {identity}")
    return unit["duration"]


def join(build, bench, work, zero, libraries, single=False):
    """Validate against the original captures. Every borrowed measure keeps its producer and raw artifacts."""
    require(libraries, "supply at least one library")
    checker = runpy.run_path(str(CHECK))
    cells = checker["matrix"](str(CHECK.parents[1]))
    built = profile(build)
    require(set(built["kinds"]) == set(BUILD_KINDS), "unexpected build measures")
    for arg in libraries:
        lib = str(arg)
        require(("P6", lib) in cells, f"unknown library {lib}")
        bench_dir = bench if (bench / "by-crate.json").is_file() else bench / lib
        own = profile(bench_dir)
        bench_only = lib in BENCH_ONLY
        current, startup = (own, own) if bench_only else (profile(work), profile(zero))
        if not single:
            require(own["target"] == "crate:" + lib, "wrong crate benchmark")
        if bench_only:
            require("P12-startup-ir" not in own["kinds"], "startup in a bench-only profile")
            cells["P12", lib] = "n"
        source = own if bench_only else current
        directory = bench_dir if bench_only else work
        if not single and not bench_only:
            require(current["target"].startswith("image:") and current["workload"] != "zero-file",
                    "wrong exercising workload")
            if lib == "instrumentation":
                require(current["target"].endswith("_metered"), "instrumentation sampling needs a recording-enabled image")
            if lib == "ryo_execute":
                workloads = {"image:vec": {"fastapi", "dagster"}, "image:vec_ts": {"hono"},
                             "image:vec_rust": {"ripgrep"}, "image:tm": {"root"}}
                require(current["workload"] in workloads.get(current["target"], set()),
                        "wrong execute image/workload pair")
            if lib == "ryo_cli":
                require((current["target"], current["workload"]) == ("image:ryo", "query-run"),
                        "CLI sampling requires the release query-run child")
                functions = b'let functions = select * from "function"; emit functions subject "file" key("span");'
                require((work / "query.ryoql").read_bytes() == (zero / "query.ryoql").read_bytes()
                        and (work / "query.ryoql").read_bytes().strip() == functions, "wrong CLI query fixture")
                sample = {"lib.rs": "17f5d0eb24b24c970e8b333ca7f7314e9c9057995c0238635067ffe4d50f3df5"}
                require(json.loads((work / "input-files.json").read_bytes()) == sample
                        and json.loads((zero / "input-files.json").read_bytes()) == {}, "wrong CLI root contents")
                subprocess.run([sys.executable, CHECK.parents[1] / "edges/cli/samples.py", work],
                               check=True, stdout=subprocess.PIPE)
            if lib == "ryo_cache":
                require(current["workload"] in {"retained-fastapi-warm", "retained-fastapi-edit"},
                        "cache needs retained work")
            if lib == "ryo_validate":
                require((current["target"], current["workload"]) == ("image:ryo", "query-validate"),
                        "validate needs the actual command child")
            require("P12-startup-ir" not in own["kinds"] and "P12-startup-ir" not in current["kinds"],
                    "startup in an ordinary profile")
            if not cells["P12", lib].startswith("n"):
                require(startup["workload"] == "zero-file" and
                        startup["target"] == current["target"].removesuffix("_metered"), "wrong startup workload")
        for capture in (own, current, startup):
            require(not set(BUILD_KINDS).intersection(capture["kinds"]), "build kind in run capture")
            require(capture["revision"] == built["revision"], "revision mismatch")
        joined = dict(source, kinds={})
        for measure in checker["PER_CRATE"]:
            kind = checker["KIND"][measure]
            if cells[measure, lib].startswith("n") or (measure == "P11" and lib != "ryo_scheduler"):
                continue
            producer, folder = own, bench_dir
            if kind in BUILD_KINDS:
                producer, folder = built, build
            elif measure == "P12":
                producer, folder = startup, zero
            elif measure in {"P1", "P2", "P6", "P11", "P13", "P18", "P19", "P20", "P29", "P30"}:
                producer, folder = source, directory
            row = producer["kinds"][kind][lib]
            checker["check_artifact"](folder, measure, lib, row)
            artifact = raw(folder, row)
            if measure == "P12":
                if lib == "instrumentation":
                    off_startup(folder, startup, row["recording_control"], row)
                else:
                    require(row["value"] > 0, f"no startup instructions for {lib}")
            if measure == "P6":
                require(type(row["value"]) is int and row["value"] > 0, f"no samples for {lib}")
                # The frame map names the decoded symbols, including inline frames, from this executable.
                symbols = json.loads((folder / "frame-map.json").read_bytes())[lib]
                stacks = checker["perf_stacks"](artifact).strip().split("\n\n")
                observed = sum(any(re.search(r"(?<![\w:])" + re.escape(symbol) + r"(?![\w:])", stack)
                                   for symbol in symbols) for stack in stacks)
                require(symbols and all(symbols) and observed >= row["value"], f"missing {lib} sampled stacks")
            if measure == "P11":
                threads = json.loads(artifact.read_bytes())
                for tid, counts in row["components"].items():
                    if not tid.isdigit():
                        continue
                    pair = threads[tid]
                    busy = pair["last_live_cpu_s"] - pair["start_cpu_s"]
                    require(pair["last_live_time_s"] >= pair["start_time_s"] and busy >= 0
                            and math.isclose(busy, counts["busy_cpu_s"], abs_tol=1e-9), f"bad live samples {tid}")
            if measure in ("P39", "P40"):
                parts = row["components"]
                require(parts and all(type(v) in (int, float) and math.isfinite(v) and v > 0
                                      for v in parts.values()), f"missing images or units for {lib}")
                require(math.isclose(sum(parts.values()), row["value"], rel_tol=1e-9),
                        f"{kind} components differ from total for {lib}")
                if measure == "P39":
                    if lib == "ryo_cli":
                        require("ryo" in parts, "missing linked release ryo size")
                    require(set(parts) == set(built["linked_images"][lib]) != set(), f"incomplete image inventory for {lib}")
                indexed = json.loads(artifact.read_bytes())
                for identity, amount in parts.items():
                    receipt = indexed[identity]
                    require(receipt["library"] == lib and receipt["value"] == amount and
                            receipt["unit"] == row["unit"], f"wrong {kind} attribution for {identity}")
                    measured = build_amount(build, receipt, measure, identity, lib)
                    require(math.isclose(measured, amount, rel_tol=1e-9), f"raw {kind} differs for {identity}")
            if measure == "P21" and lib in {"benchmark", "benchmark_contracts", "profile_tools"}:
                require(row["value"] > 0, f"no allocation evidence for {lib}")
            if measure == "P17" and "unsupported" in row.get("components", {}).values():
                pmu = artifact.read_text()
                require(row.get("refusal") and row["refusal"] in pmu and
                        re.search(r"not (supported|counted)|permission|denied|not permitted", pmu, re.I),
                        "missing observed PMU refusal")
            joined["kinds"][kind] = {lib: row}
        meter_path = directory / "meter.txt"
        if source["target"].endswith("_metered"):
            meter(directory)
        errors = []
        checker["check_outputs"](joined, meter_path.read_text() if meter_path.exists() else None, cells, lib, errors, source["kinds"].get("P17-hardware", {}))
        require(not errors, "\n".join(errors))


def matrix(run, build, *libraries):
    join(build, run, run, run, libraries, single=True)


def matrix_set(build, bench, work, zero, *libraries):
    join(build, bench, work, zero, libraries)


def plants(build, benches):
    """Change isolated copies of two valid captures and require each specific refusal."""
    libraries = ("benchmark", "benchmark_contracts")
    matrix_set(build, benches, benches, benches, *libraries)
    with tempfile.TemporaryDirectory(dir=benches.parent) as tmp:
        root = Path(tmp)
        for lib in libraries:
            shutil.copytree(benches / lib, root / lib, copy_function=os.link)
        missing_build = root / "absent-build"
        try:
            matrix_set(missing_build, root, root, root, *libraries)
        except FileNotFoundError as err:
            require(Path(err.filename) == missing_build / "by-crate.json", "wrong missing-build refusal")
        else:
            raise SystemExit("missing build accepted")
        second = libraries[1]
        path = root / second / "by-crate.json"
        original = path.read_bytes()
        path.unlink()  # Break the hard link before changing the profile copy.
        for change in ("missing second library", "zero samples", "misplaced startup"):
            data = json.loads(original)
            sampled = data["kinds"]["P6-samples"]
            if change == "missing second library":
                del sampled[second]
            elif change == "zero samples":
                sampled[second]["value"] = 0
            else:
                data["kinds"]["P12-startup-ir"] = {}
            path.write_text(json.dumps(data))
            try:
                matrix_set(build, root, root, root, *libraries)
            except (KeyError, SystemExit, ValueError) as err:
                expected = {"missing second library": second, "zero samples": "samples",
                            "misplaced startup": "startup"}[change]
                require(expected in str(err), f"wrong refusal for {change}: {err}")
            else:
                raise SystemExit(f"accepted {change}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("check", choices=["plants", "matrix-set", "matrix", "meter", "sources", "dependencies", "symbols", "clocks"])
    parser.add_argument("paths", nargs="+", type=Path)
    args = parser.parse_args()
    {"plants": plants, "matrix-set": matrix_set, "matrix": matrix, "meter": meter, "sources": lambda root: dependencies(root, sources=True), "dependencies": dependencies, "symbols": symbols, "clocks": clocks}[args.check](*args.paths)
