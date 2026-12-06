"""Verify scheduler receipts from the integration work order."""

import json
import math
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

LIB = "ryo_scheduler"
POINTS = {"scheduler." + name for name in ("job", "off_owner_job", "run", "spread", "on_owner", "workers_to_start")}
FIELDS = {
    "clock": "calls cpu_ns self_cpu_ns wall_ns off_cpu_ns p50_ns p90_ns p99_ns max_ns",
    "allocations": "calls allocs alloc_bytes",
    "counts": "calls",
    "trace": "calls",
    "samples": "calls",
    "instructions": "calls",
    "heap": "calls live_bytes live_blocks peak_bytes peak_growth_bytes",
    "hardware": "calls cycles instructions cache_misses branch_misses",
    "run_counters": "calls cpu_ns",
}


def require(condition, detail):
    if not condition:
        raise SystemExit(str(detail))


COUNTERS = {
    "scheduler.run": {"rows_in", "rows_out"},
    "scheduler.off_owner_job": {"rows_in", "rows_out"},
    "scheduler.workers_to_start": {"rows_out"},
}


def rows(path, tools, pmu=None):
    seen = {}
    for line in path.read_text().splitlines():
        if not line.startswith("METER\t"):
            continue
        _, point, library, tool, *fields = line.split("\t")
        if library != LIB:
            continue
        key = point, tool
        require(point in POINTS and tool in tools and key not in seen, key)
        data = dict(field.split("=", 1) for field in fields)
        if tool == "counts":
            counters = {k for k in data if k != 'calls' and not k.startswith('outcome.')}
            require(counters == COUNTERS.get(point, set()), f"{key}: wrong named counters")
            require(all(data[k].isascii() and data[k].isdigit() for k in counters),
                    f"{key}: invalid counter value")
        for field in FIELDS[tool].split():
            value = data[field]
            if tool == "hardware" and value == "unsupported":
                require(field != "calls" and pmu and pmu.get("refusal"), (key, field, "missing PMU refusal"))
                require(pmu["components"].get(field) == "unsupported", (key, field, "event available"))
                continue
            require(math.isfinite(float(value)) and float(value) >= 0, (key, field, value))
        require(int(data["calls"]) > 0, key)
        if tool == "clock":
            latency = [float(data[k]) for k in ("p50_ns", "p90_ns", "p99_ns", "max_ns")]
            require(latency == sorted(latency), key)
        if tool == "counts" and point.rsplit(".", 1)[1] in {"run", "spread", "on_owner"}:
            require(int(data["outcome.ran"]) > 0, key)
        if tool in {"samples", "instructions"}:
            require("unsupported" not in data.values(), key)
        seen[key] = int(data["calls"])
    require(set(seen) == {(p, t) for p in POINTS for t in tools}, f"incomplete point/tool set in {path}")
    return seen


def verify_trace(path, calls):
    trace = json.loads(path.read_text())
    events = trace["traceEvents"] if isinstance(trace, dict) else trace
    stacks = defaultdict(list)
    enters = Counter()
    for event in events:
        name = event.get("name")
        phase = event.get("ph")
        if name not in POINTS or phase not in {"B", "E"}:
            continue
        stack = stacks[event["pid"], event["tid"]]
        if phase == "B":
            stack.append(name)
            enters[name] += 1
        else:
            require(stack and stack.pop() == name, event)
    require(not any(stacks.values()) and all(enters[p] == calls[p, "trace"] for p in POINTS), path)


def verify(cap):
    def kind(role, name):
        return json.loads((cap / role / "by-crate.json").read_text())["kinds"][name][LIB]
    samples = kind("work", "P6-samples")["value"]
    require(type(samples) in (int, float) and math.isfinite(samples) and samples > 0, "missing workload samples")
    for role in ("work", "bench"):
        io = kind(role, "P30-io-bytes")
        require(io["value"] == io["components"]["read"] == io["components"]["written"] == 0, (role, io))
    utilisation = kind("work", "P11-utilisation")
    parts = utilisation["components"]
    workers = [v for k, v in parts.items() if k.isdigit()]
    require(len(workers) == parts["actual_workers"] > 1, parts)
    walls = {w["elapsed_wall_s"] for w in workers}
    wall = parts.get("elapsed_wall_s", next(iter(walls)) if len(walls) == 1 else 0)
    require(wall > 0 and all(w["elapsed_wall_s"] > 0 and w["busy_cpu_s"] >= 0 for w in workers), parts)
    ratio = sum(w["busy_cpu_s"] for w in workers) / (wall * len(workers))
    require(0 < ratio <= 1 and math.isclose(ratio, utilisation["value"], rel_tol=1e-6), utilisation)
    tools = {"clock", "counts", "hardware", "trace", "run_counters"}
    pmu = kind("work", "P17-hardware")
    twin = rows(cap / "work/meter.txt", tools, pmu)
    combined = rows(cap / "combined.stderr", tools, pmu)
    verify_trace(next((cap / "combined").glob("ryo-trace-*.json")), combined)
    for p in POINTS:
        require(len({n for (point, _), n in twin.items() if point == p}) == 1, p)
    for tool in ("instructions", "samples", "heap", "allocations"):
        rows(cap / (tool + ".stderr"), {tool})
    require((cap / "plain.stderr").is_file(), "missing plain query stderr")
    require(json.loads((cap / "off/by-crate.json").read_text())["target"] == "image:vec", "missing Off profile")
    for path in (cap / "plain.stderr", cap / "off/meter.txt"):
        if path.exists():
            require(not re.search(r"^(METER\t|CHECK_SESSION clocks\b)", path.read_text(), re.M), path)
    calls = rows(cap / "trace.stderr", {"trace"})
    verify_trace(next((cap / "trace").glob("ryo-trace-*.json")), calls)
    require(any(int(n) > 0 for n in re.findall(r"^summary: (\d+)", (cap / "jobs.cg").read_text(), re.M)), "no Ir")
    require("ryo_scheduler" in (cap / "jobs.ir").read_text(), "no scheduler frames in scoped Ir")
    require("ryo_scheduler" in (cap / "perf.stacks").read_text(), "no scheduler frame in controlled samples")
    control = re.escape(str(cap / "control"))
    writes = re.findall(r"write\(\d+<" + control + r'[^>]*>, "(enable|disable)\\n", (\d+)\)\s+= (\d+)',
                        (cap / "fifo.writes").read_text())
    require(writes and len(writes) % 2 == 0, "missing paired FIFO transitions")
    for index, (command, requested, written) in enumerate(writes):
        require(command == ("enable", "disable")[index % 2], "unbalanced FIFO control")
        require(int(requested) == int(written) == len(command) + 1, "incomplete FIFO command")


if __name__ == "__main__":
    verify(Path(sys.argv[1]))
