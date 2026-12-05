"""Verify language point/tool pairs against original profiler captures from the work order."""
import json
import re
import sys
from pathlib import Path


KEYS = {
    "clock": "calls cpu_ns self_cpu_ns wall_ns off_cpu_ns p50_ns p90_ns p99_ns max_ns",
    "allocations": "calls allocs alloc_bytes",
    "counts": "calls rows_in rows_out",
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


def read_capture(path, tools, points):
    rows = {}
    for line in path.read_text().splitlines():
        if not line.startswith("METER\t"):
            continue
        _, point, lib, tool, *fields = line.split("\t")
        if lib != "ryo_language":
            continue
        key = (point, tool)
        require(point in points and tool in tools and key not in rows, f"{path}: unexpected or duplicate {key}")
        values = dict(field.split("=", 1) for field in fields)
        require(len(values) == len(fields), f"{key}: duplicate fields")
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


def main(oracle, root):
    # Expected counts are part of the conformance inputs and independent of the tool under test.
    expected = json.loads(oracle.read_text())
    points = set(expected)
    required = {
        "language.vocabulary", "language.open", "language.walk", "language.consume", "language.token_words",
        "language.notes", "language.named", "language.project", "language.project_entries",
        "language.project.resolve", "language.project.file_entries", "language.project.file_rows",
        "language.walk.syntax", "language.walk.tree", "language.walk.model", "language.walk.recognize",
        "language.walk.finished", "language.project.context", "language.project.manifest", "language.project.spread",
        "language.open.layer", "language.walk.clear", "language.vocabulary.freeze", "language.walk.writer",
    }
    require(required <= points and all(p.startswith("language.") for p in points), "incomplete point oracle")
    for family in ("language.fill.", "language.projection."):
        require(any(p.startswith(family) for p in points), f"missing {family} fixture")
    rows = read_capture(root / "combined.meter", COMBINED, points)
    for tool in ("allocations", "heap", "instructions", "samples"):
        rows.update(read_capture(root / f"{tool}.meter", [tool], points))
    for point in points:
        calls = int(rows[point, "counts"]["calls"])
        for tool in KEYS:
            require(int(rows[point, tool]["calls"]) == calls, f"{point}: {tool} calls disagree")
        hardware = rows[point, "hardware"]
        if "unsupported" in hardware.values():
            require(re.search("permission|not supported|access denied|not counted|unavailable",
                              (root / "pmu-check").read_text(), re.I), f"{point}: missing independent PMU refusal")
        elif int(hardware["cycles"]):
            print(f'{point} IPC {int(hardware["instructions"]) / int(hardware["cycles"]):.3f}')
    trace = re.search(r'the Chrome trace is (.+)$', (root / "combined.meter").read_text(), re.M)
    require(trace, "missing trace path")
    check_trace(Path(trace[1]), rows, points)
    require(re.search(r'^summary: [1-9]\d*', (root / "callgrind").read_text(), re.M), "no collected instructions")
    require((root / "perf-script").stat().st_size > 0, "no controlled perf samples")
    require("METER\t" not in (root / "off.meter").read_text(), "Off emitted rows")
    answer = (root / "off.answer").read_bytes()
    require(answer.strip(), "empty fixture receipt")
    for point, fields in expected.items():
        observed = rows[point, "counts"]
        require({"calls", "rows_in", "rows_out"} <= fields.keys(), f"{point}: incomplete counts oracle")
        require(all(int(observed[key]) == value for key, value in fields.items()), f"{point}: incorrect counts")
        require({k for k in fields if k.startswith("outcome.")} ==
                {k for k in observed if k.startswith("outcome.")}, f"{point}: unexpected outcome")
    require(all(expected["language.walk"].get("outcome." + name, 0) > 0
                for name in ("walked", "library", "unsupported")), "walk outcomes unexercised")
    for name in ("written", "absent"):
        require(any(fields.get("outcome." + name, 0) > 0 for p, fields in expected.items()
                    if p.startswith("language.fill.")), f"missing fill outcome {name}")
    require(any(fields["rows_out"] > 0 for p, fields in expected.items() if p.startswith("language.fill.")),
            "empty fill workload")
    transitions = []
    for line in (root / "transitions").read_text().splitlines():
        if str(root / "control") in line:
            match = re.search(r'"(enable|disable)\\n", (\d+)\)\s*= (\d+)', line)
            require(match and match[2] == match[3], "failed perf control write")
            transitions.append(match[1])
    require(transitions and transitions == ["enable", "disable"] * (len(transitions) // 2),
            "unbalanced or absent perf transitions")
    require("cpu-clock" in (root / "perf-script").read_text(), "no matching sample event")
    for name in ("combined", "allocations", "heap", "instructions", "samples"):
        require((root / f"{name}.answer").read_bytes() == answer, f"{name}: answers differ")


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]))
