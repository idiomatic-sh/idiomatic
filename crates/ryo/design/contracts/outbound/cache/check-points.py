"""Validate the original retained-edit captures used by cache brief I14."""

import json
import re
import sys
from pathlib import Path

POINTS = ("cache.read", "cache.read.io", "cache.read.decode", "cache.keep", "cache.keep.encode", "cache.keep.io")
FIELDS = {
    "clock": "calls cpu_ns self_cpu_ns wall_ns off_cpu_ns p50_ns p90_ns p99_ns max_ns",
    "counts": "calls",
    "trace": "calls",
    "hardware": "calls cycles instructions cache_misses branch_misses",
    "run_counters": "calls cpu_ns",
    "allocations": "calls allocs alloc_bytes",
    "heap": "calls live_bytes live_blocks peak_bytes peak_growth_bytes",
    "instructions": "calls",
    "samples": "calls",
}
COMBINED = ("counts", "clock", "hardware", "trace", "run_counters")


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def capture(path, expected):
    rows = {}
    for line in path.read_text().splitlines():
        if not line.startswith("METER\t"):
            continue
        _, point, library, tool, *fields = line.split("\t")
        if library != "ryo_cache":
            continue
        pair = point, tool
        require(point in POINTS and tool in expected and pair not in rows, f"{path}: unexpected {pair}")
        values = dict(field.split("=", 1) for field in fields)
        require(len(values) == len(fields), f"{pair}: duplicate field")
        if tool == "counts":
            counters = {k for k in values if k != 'calls' and not k.startswith('outcome.')}
            require(counters == ({"rows_in", "rows_out"} if point in {"cache.read", "cache.read.decode", "cache.keep", "cache.keep.encode"} else set()), f"{pair}: wrong named counters")
            require(all(values[k].isascii() and values[k].isdigit() for k in counters),
                    f"{pair}: invalid counter value")
        for key in FIELDS[tool].split():
            require(re.fullmatch("[0-9]+", values[key]), f"{pair}: invalid {key}")
        require(int(values["calls"]) > 0, f"{pair}: no calls")
        if tool == "clock":
            times = [int(values[key]) for key in ("p50_ns", "p90_ns", "p99_ns", "max_ns")]
            require(times == sorted(times), f"{point}: invalid quantiles")
        if tool == "hardware":
            require(int(values["cycles"]) > 0, f"{point}: supported PMU required for acceptance")
        require(values.get("control") != "unsupported" and values.get("collect") != "unsupported",
                f"{pair}: control unavailable")
        rows[pair] = values
    require(set(rows) == {(point, tool) for point in POINTS for tool in expected}, f"{path}: missing point/tool")
    return rows


def check_trace(path, rows):
    data = json.loads(path.read_bytes())
    stacks = {}
    spans = dict.fromkeys(POINTS, 0)
    for event in data if isinstance(data, list) else data["traceEvents"]:
        stack = stacks.setdefault((event.get("pid"), event.get("tid")), [])
        if event["ph"] == "B":
            stack.append((event["name"], event["ts"]))
        elif event["ph"] == "E":
            if not stack:
                require(event.get("name") not in spans, "cache end without a start")
                continue
            name, start = stack.pop()
            if name in spans or event.get("name") in spans:
                require(event.get("name", name) == name and event["ts"] >= start, f"{name}: unmatched end")
                spans[name] += 1
    require(not any(name in spans for stack in stacks.values() for name, _ in stack), "unclosed cache span")
    for point in POINTS:
        require(spans[point] == int(rows[point, "trace"]["calls"]), f"{point}: trace count")


def main(directory):
    root = directory / "tools"
    rows = capture(root / "combined.meter", COMBINED)
    require(rows == capture(directory / "meter.txt", COMBINED), "combined capture differs from original meter")
    for tool in ("allocations", "heap", "samples", "instructions"):
        rows.update(capture(root / f"{tool}.meter", [tool]))
    for point in POINTS:
        calls = {int(rows[point, tool]["calls"]) for tool in FIELDS}
        require(len(calls) == 1, f"{point}: fixture counts differ")
    require(int(rows["cache.keep", "counts"]["outcome.written"]) > 0, "edit did not publish")
    check_trace(root / "trace.json", rows)
    counters = (root / "callgrind").read_text()
    names = re.search(r"^events: (.+)$", counters, re.M)
    summary = re.search(r"^summary: ([0-9 ]+)$", counters, re.M)
    require(names and summary and int(summary[1].split()[names[1].split().index("Ir")]) > 0, "no collected Ir")
    writes = re.findall(r'write\(\d+<[^>]+>, "(enable|disable)\\n", (\d+)\)\s*= (\d+)',
                        (root / "transitions").read_text())
    require(writes and len(writes) % 2 == 0, "missing perf transitions")
    for i, (action, wanted, wrote) in enumerate(writes):
        require(action == ("enable", "disable")[i % 2] and wanted == wrote, "failed perf control")
    sample = r"^\s*[^#\s].*?\b\d+\.\d+:\s+(?:[\d,]+\s+)?(?:cpu-clock|cycles)(?::[ukh]+)?:"
    require(re.search(sample, (root / "perf-script").read_text(), re.M), "no controlled samples")
    capture(root / "off.meter", ())


if __name__ == "__main__":
    main(Path(sys.argv[1]))
