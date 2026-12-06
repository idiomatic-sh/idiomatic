"""Check the SDK observations from the retained SDK fixture's six process captures."""
import json
import re
import sys
from pathlib import Path

directory = Path(sys.argv[1])
root = directory / "tools"
points = {"sdk.linter.new", "sdk.linter.lint"}
fields = {
    "clock": "cpu_ns self_cpu_ns wall_ns off_cpu_ns p50_ns p90_ns p99_ns max_ns",
    "counts": "",
    "trace": "",
    "run_counters": "cpu_ns",
    "allocations": "allocs alloc_bytes",
    "heap": "live_bytes live_blocks peak_bytes peak_growth_bytes",
    "hardware": "cycles instructions cache_misses branch_misses",
    "instructions": "",
    "samples": "",
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def records(path, tools):
    rows = {}
    for line in path.read_text().splitlines():
        if not line.startswith("METER\t"):
            continue
        _, point, lib, tool, *items = line.split("\t")
        if lib != "ryo":
            continue
        key = point, tool
        require(point in points and tool in tools and key not in rows, f"{path}: unexpected {key}")
        values = dict(item.split("=", 1) for item in items)
        require(len(values) == len(items) and int(values["calls"]) > 0, f"{key}: duplicate field or empty point")
        for field in fields[tool].split():
            value = values[field]
            if tool == "hardware" and value == "unsupported":
                # The retained-cache fixture runs on a supported host for its shared acceptance gate.
                raise ValueError(f"{key}: supported PMU receipt required")
            require(re.fullmatch(r"\d+", value), f"{key}: invalid {field}")
        if tool == "clock":
            latency = [int(values[name]) for name in ("p50_ns", "p90_ns", "p99_ns", "max_ns")]
            require(latency == sorted(latency), f"{key}: unordered quantiles")
        if tool == "hardware":
            require(int(values["cycles"]) > 0, f"{key}: empty PMU receipt")
        if tool in {"samples", "instructions"}:
            require(values.get("control") != "unsupported" and values.get("collect") != "unsupported",
                    f"{key}: fixture requires working collection")
        rows[key] = values
    require(set(rows) == {(p, t) for p in points for t in tools}, f"{path}: missing SDK records")
    return rows


combined = {"clock", "counts", "trace", "run_counters", "hardware"}
rows = records(directory / "meter.txt", combined)
require(rows == records(root / "combined.meter", combined), "combined SDK meter differs from original")
for tool in set(fields) - combined:
    rows.update(records(root / f"{tool}.meter", {tool}))
for point in points:
    require(len({int(rows[point, t]["calls"]) for t in fields}) == 1, f"{point}: unequal fixture invocations")
expected = json.loads((directory / "by-crate.json").read_text())["expected_points"]["ryo"]
require(set(expected) == points, "wrong SDK fixture inventory")
for point, counts in expected.items():
    require(set(rows[point, "counts"]) == set(counts), f"{point}: counts differ from fixture")
    for field, count in counts.items():
        require(int(rows[point, "counts"][field]) == count, f"{point}: wrong {field}")

trace = json.loads((root / "trace.json").read_text())
events = trace if isinstance(trace, list) else trace["traceEvents"]
stacks, spans = {}, dict.fromkeys(points, 0)
for event in events:
    stack = stacks.setdefault((event.get("pid"), event.get("tid")), [])
    if event["ph"] == "B":
        stack.append((event["name"], event["ts"]))
    elif event["ph"] == "E":
        name, start = stack.pop()
        require(event.get("name", name) == name and event["ts"] >= start, f"broken span {name}")
        if name in spans:
            spans[name] += 1
require(not any(stacks.values()), "unclosed trace")
for name, count in spans.items():
    require(count == int(rows[name, "trace"]["calls"]), f"missing SDK spans for {name}")
