## 0.3.2

Use `file-length@0.3.1` for Tastemaker 0.3.0.

# benchmark-linter 0.3.1

- Replace stale `ryo_core` and `ryo_core::*` references with `ryo_engine` and `ryo_engine::*` in `companions` rule and `spec.toml`.

# benchmark-linter 0.3.0

- Allow pure data linter packs (`benchmark.toml`, `rules/`, `fragments/`, `profiles/`, `results/`) without requiring legacy v1 Rust harness files while retaining rule/case pairing and composition guardrails.

# benchmark-linter 0.2.6

The linter places composition/profile.rs and imports the benchmark and benchmark_contracts libraries.
