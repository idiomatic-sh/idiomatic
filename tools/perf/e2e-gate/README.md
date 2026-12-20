# Ryo E2E Parity, Performance & Peak RSS Gate

[Current Ryo handoff](HANDOFF.md) · [Historical plan](PLAN.md) · [What is enforced on each change](ENFORCEMENT.md)

Automated end-to-end regression gate verifying exact oracle finding parity, bounded unknowns, zero errors/unread, warm-cache determinism, wall-time budgets, and Peak RSS budgets against cached real-world repositories across Python, Rust, TypeScript, and 9-language relational Tastemaker packs.

## Usage

```bash
# Build the pure-Rust release harness (tools/perf/e2e-gate/runner/Cargo.toml) and run the default gate:
cargo run --release --manifest-path tools/perf/e2e-gate/runner/Cargo.toml --features jemalloc -- gate

# Full symmetric giant matrix (django, dagster, ruff, polars, vscode, typescript, tastemaker-on-ryo; 1w + 10w cold + warm):
cargo run --release --manifest-path tools/perf/e2e-gate/runner/Cargo.toml --features jemalloc -- gate --full

# Nightly CI ecosystem parity & perf gate (runs full adjudicated matrix when RYO_EVIDENCE_ROOT is
# present or synthetic torture + pinned public ecosystem corpora [typescript w/ live oxlint oracle, ruff, polars] on
# hosted GHA runners, and writes structured report.json / report.md / bmf.json artifacts):
cargo run --release --manifest-path tools/perf/e2e-gate/runner/Cargo.toml --features jemalloc -- gate --nightly --report-dir target/benchmark/e2e-gate

# 1-file incremental edit gate (polars, typescript, dagster, vscode, tastemaker-on-ryo; non-mutating beside overlay + warm .ryopack):
cargo run --release --manifest-path tools/perf/e2e-gate/runner/Cargo.toml --features jemalloc -- gate --incremental

# Full-corpus 1-file edit mode (invalidates whole-scope findings.bin while reusing .ryopack):
cargo run --release --manifest-path tools/perf/e2e-gate/runner/Cargo.toml --features jemalloc -- gate --incremental --incremental-scope full --target polars

# Emit Asymptote Bencher Metric Format (BMF) JSON to stdout:
cargo run --release --manifest-path tools/perf/e2e-gate/runner/Cargo.toml --features jemalloc -- gate --bmf

# Build manually with jemalloc (or set CARGO_TARGET_DIR):
cargo build --manifest-path tools/perf/e2e-gate/runner/Cargo.toml --release --features jemalloc

# Explicit binary / evidence paths (or set RYO_EVIDENCE_ROOT, RYO_TARGETS_CACHE):
e2e-shootout gate --binary path/to/e2e-shootout --evidence-root path/to/build
```

## Publication order

The full gate compares the cold 1-worker and multi-worker JSONL streams byte
for byte, including repeated findings. A mismatch reports the first zero-based
index and both entries. Warm runs must also match the cold publication hash.
These checks run independently of sorted oracle tolerances and deduplication.

Both streams use the same JSONL encoding. For a node subject, the upper 32
bits of its packed ID identify the file within a run and can change with
worker scheduling. The runner clears those bits before writing or hashing
either stream. It retains the lower 32 bits (the node position) and the
reported file path when known. File subjects are unchanged.

The gate recomputes each cold hash from the exact publication dump bytes,
including the final newline, and checks it against the child summary. With
`--workers 1`, it still checks the warm hash and any configured pins but
skips the cross-worker comparison.

To capture an order baseline, run `e2e-shootout gate --full --report-dir <dir>`.
After verifying the worker runs agree, copy the target's cold `sha256_unsorted`
from `report.json` into its table in `budgets.toml`.

For a row-level oracle, pass `--dump-unsorted-jsonl <path>` to a direct
`e2e-shootout` invocation alongside `--dump-jsonl <sorted-path>`. Set
`unsorted_oracle_rel` to the publication file's path relative to the evidence
root. Both order pins are optional. The gate checks each configured pin and
continues to use `oracle_rel` for the existing sorted comparison.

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

## Nightly CI Telemetry & Corpus Wiring

The `bench` tool in `projects/ryo/asymptote.toml` invokes pure-Rust `e2e-shootout gate --nightly --report-dir ../../target/benchmark/e2e-gate`.

- **With `RYO_EVIDENCE_ROOT`** (local workstations or runners carrying the archived `ryo-poc-evidence` corpus): executes the full 7-repo adjudicated matrix (`django`, `dagster`, `ruff`, `polars`, `vscode`, `typescript`, `tastemaker-on-ryo`) with 1w + 10w cold/warm passes, exact oracle parity, and SHA-256 determinism.
- **On clean GitHub-hosted runners** (no private `ryo-poc-evidence` checkout): executes the 4-pack synthetic torture suite (`torture-python`, `torture-rust`, `torture-typescript`, `torture-tastemaker`) plus pinned public real-world repositories shallow-checked into `$RYO_TARGETS_CACHE/nightly/` (cached across nightly runs in `.github/workflows/nightly.yml`): `microsoft/TypeScript` (live 96-rule `oxlint` diagnostic parity: 164/164 exact match), `astral-sh/ruff` (70-rule Rust Clippy), and `pola-rs/polars` (70-rule Rust Clippy), each with 1w + 10w cold/warm passes and SHA-256 determinism.
- **Structured artifacts**: `--report-dir` always writes `report.json` (full row/oracle/SHA-256/RSS/wall/CPU telemetry), `report.md` (also appended to `$GITHUB_STEP_SUMMARY`), and `bmf.json` into `target/benchmark/e2e-gate/`, which `.github/workflows/nightly.yml` uploads as a workflow artifact even on failure.

## Budgets

All parity targets, wall-time ceilings (seconds), and Peak RSS ceilings (MB, `1 MB = 1024 KiB`) live in [`budgets.toml`](budgets.toml). Exits `0` on full pass and `1` on any parity, determinism, health, wall-time, or Peak RSS regression.
