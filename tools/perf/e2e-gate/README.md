# Ryo E2E Parity, Performance & Peak RSS Gate

[Current Ryo handoff](HANDOFF.md) · [Historical plan](PLAN.md) · [What is enforced on each change](ENFORCEMENT.md)

Automated end-to-end regression gate verifying exact oracle finding parity, bounded unknowns, zero errors/unread, warm-cache determinism, wall-time budgets, and Peak RSS budgets against cached real-world repositories across Python, Rust, TypeScript, and 9-language relational Tastemaker packs.

## Usage

```bash
# Build the in-repo release harness (tools/perf/e2e-gate/runner/Cargo.toml) and run the fast gate:
python3 tools/perf/e2e-gate/e2e-gate.py --build

# Default fast gate (fastapi, ripgrep, vite, tastemaker-on-ryo; 10w cold + warm):
python3 tools/perf/e2e-gate/e2e-gate.py --fast

# Full symmetric giant matrix (django, dagster, ruff, polars, vscode, typescript, tastemaker-on-ryo; 1w + 10w cold + warm):
python3 tools/perf/e2e-gate/e2e-gate.py --full

# 1-file incremental edit gate (polars, typescript, dagster, vscode, tastemaker-on-ryo; non-mutating beside overlay + warm .ryopack):
python3 tools/perf/e2e-gate/e2e-gate.py --incremental

# Full-corpus 1-file edit mode (invalidates whole-scope findings.bin while reusing .ryopack):
python3 tools/perf/e2e-gate/e2e-gate.py --incremental --incremental-scope full --target polars

# Emit Asymptote Bencher Metric Format (BMF) JSON to stdout:
python3 tools/perf/e2e-gate/e2e-gate.py --fast --bmf

# Build manually with jemalloc (or set CARGO_TARGET_DIR):
cargo build --manifest-path tools/perf/e2e-gate/runner/Cargo.toml --release --features jemalloc

# Explicit binary / evidence paths (or set RYO_E2E_BINARY, RYO_EVIDENCE_ROOT, RYO_TARGETS_CACHE):
python3 tools/perf/e2e-gate/e2e-gate.py --binary path/to/e2e-shootout --evidence-root path/to/build
```

## Python benchmark coverage

The Python corpus runs select every Ruff query in the pack for cold, warm and
incremental measurements. The corpus request supplies the files, parser target
and project configuration. The checked-out pack supplies the rule selection,
query modules, applicability and observation producers (including those used by
RUF100).

Install the native Ruff executable pinned in the pack's `benchmark.toml` on
`PATH`. After timing, the gate runs it on the same files with the archived
selection and with the full selection. It applies the difference in findings
(rule, file and UTF-8 byte range) to the original adjudicated oracle. Both the
archived and expanded counts are pinned. A mismatch fails the gate, including
when all worker counts produce the same incorrect findings.

## Native workload comparison

Pass `--print-workload` to `e2e-shootout` with its normal corpus and pack
arguments to print the resolved file paths and rule IDs before execution.
The JSON array contains one object per query request, including both requests
in mixed-batch mode. Use this inventory to check the selected file and rule
identities when comparing with a native linter.

The TypeScript and VS Code targets also run the oxlint executable pinned by the
pack after timing. The gate verifies the enabled rule IDs and selected file
paths, then compares every diagnostic by rule, file and byte range. The VS Code
corpus contains intentionally malformed JavaScript fixtures. The gate checks
oxlint's 16 input errors separately against their recorded files, messages and
source ranges. Every file stays in both workloads.

## Timing boundaries

The table and BMF report both the lint call and the whole runner process.
`wall_s` and `cpu_s` cover lint execution. `process_wall_s` covers launch
through exit, including request construction, output serialization and teardown.
`process_cpu_s` is the child process's user and system CPU time. Use the
process metrics when comparing against a timed native CLI invocation. Peak RSS
is measured for the whole process. Wall-time budgets apply to the lint interval.

## Budgets

All parity targets, wall-time ceilings (seconds), and Peak RSS ceilings (MB, `1 MB = 1024 KiB`) live in [`budgets.toml`](budgets.toml). Exits `0` on full pass and `1` on any parity, determinism, health, wall-time, or Peak RSS regression.
