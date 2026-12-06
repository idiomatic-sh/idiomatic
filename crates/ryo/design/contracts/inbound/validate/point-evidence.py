"""Run the CLI validate verdict cases in the product and each profiler composition."""
import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = "validate.validate"
CASES = {
    "valid": 'let f = select * from "function"; emit f subject file key(file);',
    "refused": 'let = select',
    "uncompilable": ('let f = select id, file from "syntax-tree"; '
                     'let c = group-count(from=f, keys=["file"], count="count", zzz="id"); '
                     'emit c subject file key(file);'),
    "unknown_kind": ('let n = select id, file from "syntax-tree" where kind = "zzz"; '
                     'emit n subject file key(id);'),
}
FIELDS = {
    "clock": "calls cpu_ns self_cpu_ns wall_ns off_cpu_ns p50_ns p90_ns p99_ns max_ns",
    "counts": "calls",
    "hardware": "calls cycles instructions cache_misses branch_misses",
    "run_counters": "calls cpu_ns",
    "trace": "calls",
    "allocations": "calls allocs alloc_bytes",
    "heap": "calls peak_bytes peak_growth_bytes live_bytes live_blocks",
    "instructions": "calls",
    "samples": "calls",
}
COMBINED = ("clock", "counts", "hardware", "run_counters", "trace")


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def points(verdict):
    active = {ROOT, ROOT + ".kinds", ROOT + ".check"}
    if verdict != "refused":
        active.add(ROOT + ".judge")
    if verdict in ("valid", "unknown_kind"):
        active.add(ROOT + (".summary" if verdict == "valid" else ".locate"))
    return active


def check_meter(path, verdict, tools, pmu):
    active = points(verdict)
    seen = set()
    for line in path.read_text().splitlines():
        if not line.startswith("METER\t"):
            continue
        _, point, lib, tool, *fields = line.split("\t")
        if lib != "ryo_validate":
            continue
        pair = (point, tool)
        require(point in active and tool in tools and pair not in seen, f"{path}: unexpected {pair}")
        seen.add(pair)
        values = dict(field.split("=", 1) for field in fields)
        require(len(values) == len(fields) and values.get("calls") == "1", f"{path}: invalid fields or calls")
        for k in FIELDS[tool].split():
            value = values[k]
            if tool == "hardware" and value == "unsupported" and k != "calls":
                event = k.replace("_", "-")
                require(any((event in l and re.search(r'not supported|not counted|permission|denied', l, re.I))
                            for l in pmu.splitlines()) or re.search(r'permission|not permitted', pmu, re.I),
                        f"{path}: unsupported {event} without PMU refusal")
            else:
                require(re.fullmatch("[0-9]+", value), f"{path}: invalid {k}")
        if tool == "counts":
            require(all(key == "calls" or key.startswith("outcome.") for key in values),
                    f"{path}: query supplied unexpected counters")
            outcomes = {k: v for k, v in values.items() if k.startswith("outcome.")}
            require(outcomes == ({"outcome." + verdict: "1"} if point == ROOT else {}), f"{path}: outcomes")
        if tool == "clock":
            times = [int(values[k]) for k in ("p50_ns", "p90_ns", "p99_ns", "max_ns")]
            require(times == sorted(times), f"{path}: clock quantiles")
        require(values.get("collect") != "unsupported" and values.get("control") != "unsupported",
                f"{path}: controlled observer unavailable")
    require(seen == {(p, t) for p in active for t in tools}, f"{path}: missing point/tool")


def check_trace(folder, meter, verdict):
    match = re.search(r'(/[^\n]*?ryo-trace-\d+\.json)', meter.read_text())
    require(match, f"{meter}: missing trace path")
    trace = folder / "trace.json"
    shutil.copyfile(match[1], trace)
    data = json.loads(trace.read_bytes())
    active = points(verdict)
    stacks, calls = {}, {}
    for e in data if isinstance(data, list) else data["traceEvents"]:
        if e.get("ph") not in {"B", "E"}:
            continue
        stack = stacks.setdefault((e["pid"], e["tid"]), [])
        if e["ph"] == "B":
            stack.append((e["name"], e["ts"]))
        else:
            name, start = stack.pop() if stack else (None, 0)
            if name in active or e.get("name") in active:
                require(e.get("name", name) == name and e["ts"] >= start, "mismatched validate trace span")
                calls[name] = calls.get(name, 0) + 1
    require(not any(name in active for stack in stacks.values() for name, _ in stack), "open validate span")
    require(calls == dict.fromkeys(active, 1), "validate trace counts differ")


def run(root, ryo, profiler, allocator):
    root.mkdir()
    pmu = subprocess.run(["perf", "stat", "-e", "cycles,instructions,cache-misses,branch-misses", "true"],
                         capture_output=True, text=True).stderr
    (root / "pmu-check").write_text(pmu)
    # Give the controlled sampler a nontrivial query while keeping one verdict and one call to each active port.
    prefix = "".join(f'let sample{i} = select id, file from "syntax-tree";\n' for i in range(512))
    for verdict, suffix in CASES.items():
        text = prefix + suffix
        folder = root / verdict
        folder.mkdir()
        fifo = folder / "control"
        subprocess.run(["mkfifo", fifo], check=True)
        commands = {
            "off": [ryo],
            "combined": [profiler],
            "allocations": [allocator, "--tool", "allocations"],
            "heap": [allocator, "--tool", "heap"],
            "instructions": ["valgrind", "--tool=callgrind", "--collect-atstart=no",
                             "--callgrind-out-file=" + str(folder / "callgrind"), profiler, "--tool", "instructions"],
            "samples": ["perf", "record", "-D", "-1", "--control=fifo:" + str(fifo), "-e", "cpu-clock:u",
                        "-F", "999", "-g", "-o", folder / "perf.data", "--", "strace", "-f", "-yy", "-e", "write",
                        "-o", folder / "transitions", profiler, "--tool", "samples", "--perf-control", fifo],
        }
        for tool, command in commands.items():
            result = subprocess.run(["taskset", "-c", "4", *command, "query", "validate", "--text", text],
                                    capture_output=True, timeout=120)
            (folder / (tool + ".answer")).write_bytes(result.stdout)
            meter = folder / (tool + ".stderr")
            meter.write_bytes(result.stderr)
            require(result.returncode == (0 if verdict == "valid" else 2), f"{meter}: wrong exit {result.returncode}")
            if tool == "off":
                require(not re.search(rb"^METER\t[^\t]+\tryo_validate\t", result.stderr, re.M), f"{meter}: Off measured")
                require((result.stdout if verdict == "valid" else result.stderr).strip(), f"{meter}: empty answer")
                continue
            require(result.stdout == (folder / "off.answer").read_bytes(), f"{meter}: changed stdout")
            check_meter(meter, verdict, COMBINED if tool == "combined" else (tool,), pmu)
            if tool == "combined":
                check_trace(folder, meter, verdict)
        require(re.search(r"^summary: [1-9]\d*", (folder / "callgrind").read_text(), re.M), "empty Callgrind region")
        writes = re.findall(r'write\(\d+<[^>]*?/control>, "(enable|disable)\\n", (\d+)\)\s*= (\d+)',
                            (folder / "transitions").read_text())
        require(writes and all(a == b for _, a, b in writes), "missing control writes")
        require([op for op, _, _ in writes] == ["enable", "disable"] * (len(writes) // 2), "unbalanced controls")
        stacks = subprocess.check_output(["perf", "script", "-i", folder / "perf.data"])
        (folder / "perf-script").write_bytes(stacks)
        require(b"cpu-clock" in stacks, f"{folder}: no controlled samples")


if __name__ == "__main__":
    run(*(Path(arg).resolve() for arg in sys.argv[1:]))
