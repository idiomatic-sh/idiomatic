# Ryo E2E Parity, Performance & Peak RSS Gate

Fast (~3s) automated end-to-end regression gate verifying exact oracle finding parity, zero errors/unknowns/unread, warm-cache determinism, wall-time budgets, and Peak RSS budgets against cached real-world repositories.

## Usage

```bash
# Build the in-repo release harness (tools/perf/e2e-gate/runner/Cargo.toml) and run the default fast gate (~3s):
python3 tools/perf/e2e-gate/e2e-gate.py --build

# Default fast gate (~3s) using a built binary (discovers tools/perf/e2e-gate/runner/target/release/e2e-shootout):
python3 tools/perf/e2e-gate/e2e-gate.py

# Full matrix (ripgrep, fastapi, django, pandas, dagster, ruff-mixed; 1w + 10w cold + warm)
python3 tools/perf/e2e-gate/e2e-gate.py --full

# Build manually with jemalloc (or set CARGO_TARGET_DIR):
cargo build --manifest-path tools/perf/e2e-gate/runner/Cargo.toml --release --features jemalloc

# Explicit binary / evidence paths (or set RYO_E2E_BINARY, RYO_EVIDENCE_ROOT, RYO_TARGETS_CACHE)
python3 tools/perf/e2e-gate/e2e-gate.py --binary path/to/e2e-shootout --evidence-root path/to/build
```

## Budgets

All parity targets, wall-time ceilings (seconds), and Peak RSS ceilings (MB, `1 MB = 1024 KiB`) live in [`budgets.toml`](budgets.toml). Exits `0` on full pass and `1` on any parity, determinism, health, wall-time, or Peak RSS regression.
