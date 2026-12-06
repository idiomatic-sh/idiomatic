"""Build an external fixture against the joined checkout and retain raw, tool-specific corpus evidence."""
import collections
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

POINTS = ("inventory", "inventory.walk", "read", "root", "stat", "observe_entry", "observed", "missing_contribution")
TOOLS = {
    "clock": "calls cpu_ns self_cpu_ns wall_ns off_cpu_ns p50_ns p90_ns p99_ns max_ns",
    "counts": "calls", "trace": "calls", "run_counters": "calls cpu_ns",
    "hardware": "calls cycles instructions cache_misses branch_misses",
    "allocations": "calls allocs alloc_bytes", "heap": "calls live_bytes live_blocks peak_bytes peak_growth_bytes",
    "instructions": "calls", "samples": "calls",
}
OUTCOMES = {
    "inventory": "ok error", "read": "read missing unreadable unstable", "root": "usable not_a_directory unavailable",
    "stat": "found not_a_file missing error", "observe_entry": "file directory other missing unknown",
    "missing_contribution": "opened open_error",
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def check_rows(file, expected, tools):
    rows = {}
    for line in file.read_text().splitlines():
        if not line.startswith("METER\t"):
            continue
        _, point, lib, tool, *fields = line.split("\t")
        if lib != "ryo_corpus":
            continue
        name = point.removeprefix("corpus.")
        key = name, tool
        values = dict(field.split("=", 1) for field in fields)
        require(point == "corpus." + name and key not in rows and len(values) == len(fields), line)
        if tool == "counts":
            counters = {k for k in values if k != 'calls' and not k.startswith('outcome.')}
            require(counters == ({"rows_out"} if name in {"inventory", "inventory.walk", "observed"} else set()), f"{key}: wrong named counters")
            require(all(values[k].isascii() and values[k].isdigit() for k in counters),
                    f"{key}: invalid counter value")
        for field in TOOLS[tool].split():
            require(values.get(field, "").isascii() and values[field].isdigit(), line)
        require(int(values["calls"]) > 0, line)
        if tool == "counts":
            outcomes = {k.removeprefix("outcome."): int(v) for k, v in values.items() if k.startswith("outcome.")}
            if name in OUTCOMES:
                require(set(outcomes) == set(OUTCOMES[name].split()), line)
                require(all(count > 0 for count in outcomes.values()) and sum(outcomes.values()) == int(values["calls"]), line)
        if tool == "clock":
            times = [int(values[k]) for k in ("p50_ns", "p90_ns", "p99_ns", "max_ns")]
            require(times == sorted(times), line)
        if tool == "hardware":
            require(int(values["cycles"]) > 0, "need a supported PMU for IPC")
        rows[key] = int(values["calls"])
    for p in expected:
        for tool in tools:
            require((p, tool) in rows, f"{file}: missing corpus.{p} {tool}")
    return rows


def build(workspace, out):
    src = out / "fixture/src"
    src.mkdir(parents=True)
    shutil.copyfile(Path(__file__).with_name("profile-fixture.rs"), src / "fixture.rs")
    deps = {}
    for name in ("corpus", "language", "measure", "profile"):
        package = "idiomatic-sh-ryo-" + name
        folder = next(workspace.glob("crates/*/" + package))
        deps["ryo_" + name] = f'{{ package = "{package}", path = {json.dumps(str(folder))} }}'
    manifest = src.parent / "Cargo.toml"
    manifest.write_text('[workspace]\n[package]\nname="corpus-evidence"\nversion="0.0.0"\nedition="2024"\n'
                        + '[dependencies]\ndhat="=0.3.3"\n'
                        + "".join(f"{k} = {v}\n" for k, v in deps.items()))
    shutil.copyfile(workspace / "Cargo.lock", src.parent / "Cargo.lock")
    (src / "bin").mkdir()
    for tool, constructor in {"combined": "on(TraceFile(out.join(\"trace.json\")))", "allocations": "allocations()",
                              "heap": "heap_snapshot()", "instructions": "instructions(InstructionControl::new())",
                              "samples": "samples(PerfControl::new(out.join(\"control\")))"}.items():
        allocator = "#[global_allocator] static ALLOC: dhat::Alloc = dhat::Alloc;" if tool in {"heap","allocations"} else ""
        imports = {"combined": "TraceFile", "instructions": "InstructionControl", "samples": "PerfControl"}.get(tool)
        source = '#[path="../fixture.rs"] mod fixture;\nuse ryo_profile::outbound::instruments::{factory, interface::InstrumentsPort};\n'
        if imports:
            source += f"use ryo_profile::outbound::instruments::types::{imports};\n"
        source += allocator + """
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let out = std::path::Path::new(&args[0]);
    let kit = factory::CONSTRUCTOR;
    fixture::exercise(kit.clone(), &out.join("data"), &args[1], args[2].parse().unwrap());
    for row in kit.lines().0 { println!("{}", row.as_ref()); }
    kit.finish();
}
""".replace("CONSTRUCTOR", constructor)
        (src / "bin" / (tool + ".rs")).write_text(source)
    subprocess.run(["cargo", "build", "--offline", "--manifest-path", manifest, "--target-dir", src.parent / "target"], check=True)
    return src.parent / "target/debug"


def capture(binary, out, tool, point="all"):
    stem = tool if point == "all" else tool + "-" + point
    cmd = [binary / tool, out, point, "1"]
    if tool == "instructions":
        raw = out / (stem + ".cg")
        cmd = ["valgrind", "--tool=callgrind", "--collect-atstart=no", f"--callgrind-out-file={raw}", *cmd]
    if tool == "samples":
        fifo = out / "control"
        os.mkfifo(fifo)
        raw = out / (stem + ".perf")
        cmd[-1] = "4096"
        markers = out / (stem + ".markers")
        cmd = ["strace", "-qq", "-f", "-yy", "-e", "trace=write", "-o", markers, *cmd]
        cmd = ["perf","record","-e","cpu-clock:u","-F","997","-g","--delay=-1",f"--control=fifo:{fifo}",
               "-o",raw,"--",*cmd]
    log = out / (stem + ".meter.txt")
    with log.open("w") as f:
        subprocess.run(cmd, stdout=f, check=True)
    if tool == "instructions":
        totals = re.findall(r"^summary: (\d+)", raw.read_text(), re.M)
        require(any(int(n) > 0 for n in totals), f"{stem}: no collected Ir")
    if tool == "samples":
        fifo.unlink()
        writes = [line for line in markers.read_text().splitlines() if f"<{fifo}>" in line]
        expected = ('"enable\\n", 7) = 7', '"disable\\n", 8) = 8')
        require(writes and len(writes) % 2 == 0 and
                all(marker in " ".join(line.split()) for line, marker in zip(writes, expected * (len(writes) // 2))),
                f"{stem}: missing or unbalanced FIFO transitions")
        stacks = subprocess.check_output(["perf","script","-i",raw], text=True)
        (out / (stem + ".stacks")).write_text(stacks)
        require("ryo_corpus" in stacks, f"{stem}: no attributable sample in controlled region")
        require("control=unsupported" not in log.read_text(), f"{stem}: sampling control failed")
    return log


def main():
    workspace, out = (Path(p).resolve() for p in sys.argv[1:])
    out.mkdir()
    data = out / "data"
    data.mkdir()
    (data / "dir").mkdir()
    (data / "file").write_bytes(b"corpus\n")
    os.mkfifo(data / "fifo")
    binary = build(workspace, out)
    tools = ("clock", "counts", "trace", "hardware", "run_counters")
    combined = capture(binary, out, "combined")
    rows = check_rows(combined, POINTS, tools)
    for tool in ("allocations", "heap"):
        rows.update(check_rows(capture(binary, out, tool), POINTS, (tool,)))
    trace = json.loads((out / "trace.json").read_text())
    stacks, spans = collections.defaultdict(list), collections.Counter()
    for event in trace if isinstance(trace, list) else trace["traceEvents"]:
        if event["ph"] not in ("B", "E"):
            continue
        stack = stacks[event["pid"], event["tid"]]
        if event["ph"] == "B":
            stack.append(event["name"])
        else:
            name = stack.pop()
            require(event.get("name", name) == name, "unmatched trace end")
            spans[name] += 1
    require(not any(stacks.values()), "unclosed trace")
    for point in POINTS:
        calls = rows[point, "counts"]
        require(all(rows[point, tool] == calls for tool in (*tools, "allocations","heap")), point)
        require(spans["corpus." + point] == calls, "missing spans for " + point)
        for tool in ("instructions", "samples"):
            log = capture(binary, out, tool, point)
            check_rows(log, [point], [tool])
    planted = out / "missing-point.txt"
    planted.write_text("".join(line for line in combined.read_text().splitlines(True)
                               if not line.startswith("METER\tcorpus.read\tryo_corpus\tclock\t")))
    try:
        check_rows(planted, POINTS, tools)
    except ValueError as error:
        require("missing corpus.read clock" in str(error), str(error))
    else:
        raise ValueError("missing point accepted")


if __name__ == "__main__":
    main()
