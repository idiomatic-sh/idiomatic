"""Check the actual provider captures against the independent fixture counts and listed variants."""
import json
import re
import sys
from pathlib import Path


def require(condition, message):
    if not condition:
        raise ValueError(message)


def check(library, oracle, directory):
    listing = Path(__file__).with_name("api.txt").read_text()
    enum = re.search(rf"^pub enum ryo_{library}::{library.capitalize()}Point .*\n((?:    \w+\n)+)", listing, re.M)
    points = {library + "." + re.sub(r"(?<!^)([A-Z])", r".\1", variant).lower()
              for variant in (enum[1].split() if enum else re.findall(
                  rf'^pub enum ryo_{library}::{library.capitalize()}Point::(\w+)  --', listing, re.M))}
    require(points, f"{library}: no listed points")
    expected = json.loads(oracle.read_bytes())
    require(set(expected) == points, f"{library}: incomplete fixture point counts")
    tools = {
        "clock": "calls wall_ns cpu_ns self_cpu_ns off_cpu_ns p50_ns p90_ns p99_ns max_ns",
        "counts": "calls rows_in rows_out", "hardware": "calls cycles instructions cache_misses branch_misses",
        "trace": "calls", "run_counters": "calls cpu_ns", "allocations": "calls allocs alloc_bytes",
        "heap": "calls peak_bytes live_bytes live_blocks peak_growth_bytes", "instructions": "calls", "samples": "calls",
    }
    plain = (directory / "off.answer").read_bytes()
    require(plain.strip() and "METER\t" not in (directory / "off.meter").read_text(), "invalid plain control")
    for name in ["combined", "allocations", "heap", "instructions", "samples"]:
        required = list(tools)[:5] if name == "combined" else [name]
        seen = set()
        require((directory / f"{name}.answer").read_bytes() == plain, f"{name}: answers differ")
        meter = (directory / f"{name}.meter").read_text()
        for line in meter.splitlines():
            if not line.startswith("METER\t"):
                continue
            _, point, lib, tool, *fields = line.split("\t")
            if lib != "ryo_" + library:
                continue
            values = dict(f.split("=", 1) for f in fields)
            key = (point, tool)
            require(key not in seen and point in points and tool in required, f"{lib}: unexpected {key}")
            seen.add(key)
            require(len(values) == len(fields), f"{key}: duplicate keys")
            require(all(values[k].isascii() and values[k].isdigit() for k in tools[tool].split()), f"{key}: invalid row")
            require(int(values["calls"]) == expected[point]["calls"] > 0, f"{key}: missing calls")
            if tool == "clock":
                quantiles = [int(values[k]) for k in ("p50_ns", "p90_ns", "p99_ns", "max_ns")]
                require(quantiles == sorted(quantiles), f"{key}: unordered latency distribution")
            if tool == "counts":
                actual = {k: int(v) for k, v in values.items() if k.startswith("outcome.") or k in tools[tool].split()}
                require(actual == expected[point], f"{key}: counts differ")
            require("unsupported" not in values.values(), f"{key}: unusable capture")
        require(seen == {(p, t) for p in points for t in required}, f"{library}/{name}: missing point/tool")
        if name == "combined":
            path = re.search(r"the Chrome trace is (.+)$", meter, re.M)
            require(path, "missing trace path")
            trace = json.loads(Path(path[1]).read_bytes())
            stacks, calls = {}, dict.fromkeys(points, 0)
            for event in trace if isinstance(trace, list) else trace["traceEvents"]:
                if event.get("ph") in {"B", "E"}:
                    stack = stacks.setdefault((event["pid"], event["tid"]), [])
                    if event["ph"] == "B":
                        stack.append((event["name"], event["ts"]))
                    else:
                        point, start = stack.pop()
                        require(event.get("name", point) == point and event["ts"] >= start, "invalid span")
                        if point in calls:
                            calls[point] += 1
            require(not any(stacks.values()) and all(n == expected[p]["calls"] for p, n in calls.items()), "trace/calls")
    require(re.search(r"^summary: [1-9]\d*", (directory / "callgrind").read_text(), re.M), "empty Callgrind region")
    require("cpu-clock" in (directory / "perf-script").read_text(), "no controlled samples")
    fifo = str(directory / "control")
    transitions = "\n".join(line for line in (directory / "transitions").read_text().splitlines() if fifo in line)
    writes = re.findall(r'"(enable|disable)\\n", (\d+)\)\s*= (\d+)', transitions)
    require(writes and all(a == b for _, a, b in writes), "missing or incomplete control writes")
    require([op for op, _, _ in writes] == ["enable", "disable"] * (len(writes) // 2), "unbalanced control")


if __name__ == "__main__":
    check(sys.argv[1], Path(sys.argv[2]), Path(sys.argv[3]))
