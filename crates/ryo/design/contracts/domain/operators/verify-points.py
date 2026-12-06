"""Verify operator point/tool pairs against original profiler captures from the work order."""
import json
import re
import sys
from pathlib import Path


KEYS = {
    "clock": "calls cpu_ns self_cpu_ns wall_ns off_cpu_ns p50_ns p90_ns p99_ns max_ns",
    "allocations": "calls allocs alloc_bytes",
    "counts": "calls",
    "trace": "calls",
    "instructions": "calls",
    "samples": "calls",
    "heap": "calls live_bytes live_blocks peak_bytes peak_growth_bytes",
    "hardware": "calls cycles instructions cache_misses branch_misses",
    "run_counters": "calls cpu_ns",
}
COMBINED = ("clock", "counts", "trace", "hardware", "run_counters")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def counter_names(point):
    if point in {"operators.run", "operators.fill"}:
        return {"rows_out"}
    if point == "operators.prepare" or (point.startswith("operators.kernel.") and point.count(".") == 2):
        return {"rows_in", "rows_out"}
    return set()


def read_capture(path, tools, points):
    rows = {}
    for line in path.read_text().splitlines():
        if not line.startswith("METER\t"):
            continue
        _, point, lib, tool, *fields = line.split("\t")
        if lib != "ryo_operators":
            continue
        key = (point, tool)
        require(point in points and tool in tools and key not in rows, f"{path}: unexpected or duplicate {key}")
        values = dict(field.split("=", 1) for field in fields)
        require(len(values) == len(fields), f"{key}: duplicate fields")
        if tool == "counts":
            counters = {k for k in values if k != 'calls' and not k.startswith('outcome.')}
            require(counters == counter_names(point), f"{key}: wrong named counters")
            require(all(values[k].isascii() and values[k].isdigit() for k in counters),
                    f"{key}: invalid counter value")
        for name in KEYS[tool].split():
            raw = values[name]
            if tool == "hardware" and raw == "unsupported" and name != "calls":
                continue
            require(raw.isascii() and raw.isdigit(), f"{key}: invalid {name}")
        require(int(values["calls"]) > 0, f"{key}: zero calls")
        if tool == "clock":
            quantiles = [int(values[k]) for k in ("p50_ns", "p90_ns", "p99_ns", "max_ns")]
            require(quantiles == sorted(quantiles), f"{key}: unordered latency")
        require(values.get("control") != "unsupported" and values.get("collect") != "unsupported",
                f"{key}: observer control failed")
        rows[key] = values
    require(set(rows) == {(p, t) for p in points for t in tools}, f"{path}: missing tool or point")
    return rows


def check_trace(path, rows, points):
    doc = json.loads(path.read_bytes())
    stacks = {}
    completed = dict.fromkeys(points, 0)
    for event in doc if isinstance(doc, list) else doc["traceEvents"]:
        phase = event.get("ph")
        if phase not in ("B", "E"):
            continue
        stack = stacks.setdefault((event["pid"], event["tid"]), [])
        if phase == "B":
            stack.append((event["name"], event["ts"]))
        else:
            name, start = stack.pop()
            require(event.get("name", name) == name and event["ts"] >= start, "unmatched trace end")
            if name in completed:
                completed[name] += 1
    require(not any(stacks.values()), "unclosed trace span")
    for name, count in completed.items():
        require(count == int(rows[name, "trace"]["calls"]), f"{name}: trace/calls mismatch")


def main(root):
    # The recording test emits its asserted, fixture-specific inventory before any tool capture.
    points = set((root / "points").read_text().splitlines())
    require(points and all(p.startswith("operators.") for p in points), "empty or invalid fixture inventory")
    rows = read_capture(root / "combined.meter", COMBINED, points)
    for tool in ("allocations", "heap", "instructions", "samples"):
        rows.update(read_capture(root / f"{tool}.meter", [tool], points))
    for point in points:
        calls = int(rows[point, "counts"]["calls"])
        for tool in KEYS:
            require(int(rows[point, tool]["calls"]) == calls, f"{point}: {tool} calls disagree")
        hardware = rows[point, "hardware"]
        if "unsupported" in hardware.values():
            require((root / "pmu-refusal").is_file(), f"{point}: missing independent PMU refusal")
        elif int(hardware["cycles"]):
            print(f'{point} IPC {int(hardware["instructions"]) / int(hardware["cycles"]):.3f}')
    trace = re.search(r'the Chrome trace is (.+)$', (root / "combined.meter").read_text(), re.M)
    require(trace, "missing trace path")
    check_trace(Path(trace[1]), rows, points)
    require(re.search(r'^summary: [1-9]\d*', (root / "callgrind").read_text(), re.M), "no collected instructions")
    require((root / "perf-script").stat().st_size > 0, "no controlled perf samples")
    require("METER\t" not in (root / "off.meter").read_text(), "Off emitted rows")
    answer = (root / "off.answer").read_bytes()
    if "operators.stop" in points:
        expected = json.loads((root / "stops.json").read_text())
        observed = rows["operators.stop", "counts"]
        for outcome, count in expected.items():
            require(int(observed.get("outcome." + outcome, 0)) == count, f"{outcome}: wrong count")
        require(sum(expected.values()) == int(observed["calls"]), "unaccounted stop calls")
    for name in ("combined", "allocations", "heap", "instructions", "samples"):
        require((root / f"{name}.answer").read_bytes() == answer, f"{name}: answers differ")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
