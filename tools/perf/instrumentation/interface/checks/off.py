"""Prove release instruction parity, allocation counts and equal useful outputs."""
import json
import re
import subprocess
import tempfile
from pathlib import Path

PACKAGE = Path(__file__).resolve().parents[1]
PIN = "valgrind-3.24.0"
ANSWER = sum(range(1, 4097))


def output(*args):
    return subprocess.check_output(args, cwd=PACKAGE, text=True)


def run_proof(*features):
    if output("valgrind", "--version").strip() != PIN:
        raise ValueError(f"expected {PIN} (repository tool pin)")
    result = output("cargo", "bench", "--offline", "--locked", "--bench", "off", "--no-run", "--message-format=json", *features)
    binary, = [row["executable"] for row in map(json.loads, result.splitlines()) if row.get("executable")]
    with tempfile.TemporaryDirectory(prefix="instrumentation-ir-") as tmp:
        counts = {}
        for mode in ("bare", "off", "span", "counted"):
            trace = Path(tmp) / f"{mode}.callgrind"
            actual = output("valgrind", "--tool=callgrind", "--collect-atstart=no", "--toggle-collect=*::probe_region",
                            f"--callgrind-out-file={trace}", binary, "--ir", mode)
            expected = f"answer={ANSWER} observed={4096 if mode == 'counted' else 0}"
            if actual.strip() != expected:
                raise ValueError((mode, expected, actual))
            data = trace.read_text()
            events = re.findall(r"^events: (.*)$", data, re.M)
            totals = re.findall(r"^summary: ([0-9]+)$", data, re.M)
            if events != ["Ir"] or len(totals) != 1 or int(totals[0]) <= 0:
                raise ValueError(f"incomplete {mode} Ir: {events} {totals}")
            counts[mode] = int(totals[0])
        if not (counts["off"] == counts["span"] == counts["bare"] < counts["counted"]):
            raise ValueError(f"instruction parity or recording control failed: {counts}")
        print("Ir:", counts)
    for mode, blocks in (("bare", 0), ("off", 0), ("span", 0), ("allocating", 4096)):
        actual = output(binary, "--allocations", mode).strip()
        if actual != f"answer={ANSWER} allocations={blocks}":
            raise ValueError(f"{mode}: {actual}")
        print(mode, actual)
    # Identical function pointers prove that the linker emitted a single implementation.
    # If the addresses differ, compare the decoded instructions, excluding alignment after the return.
    for mode in ("off", "span"):
        if output(binary, "--same-code", mode).strip() == "true":
            continue
        code = output("objdump", "-d", "-C", "--no-show-raw-insn", binary)
        def instructions(symbol):
            body = code.split(f"<off::{symbol}>:\n", 1)[1].split("\n\n", 1)[0]
            decoded = []
            for line in body.splitlines():
                instruction = line.partition(":")[2].strip()
                if instruction:
                    decoded.append(instruction)
                    if instruction.split()[0] in {"ret", "retq"}:
                        return decoded
            raise ValueError(f"no return instruction in {symbol}")
        if instructions(f"{mode}_step") != instructions("bare_step"):
            raise ValueError(f"release {mode} code differs from bare arithmetic")
    print("release Off uses the same machine code as bare arithmetic")


if __name__ == "__main__":
    output("cargo", "fetch", "--locked")
    run_proof()
    run_proof("--features", "recording")
