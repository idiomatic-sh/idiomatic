# Ryo benchmark runner

A package benchmark implements `ReplayCase<I: Instruments>` and registers each case with `Suite`. The runner verifies
the pinned manifest and payloads, restores fresh state before every sample, times the production operation, and checks
its independent answer and point counts. Its report contains monotonic wall time and current-thread CPU time.
Production packages use this tool through a development dependency.

The tool owns the Django span used to verify the Ryo adapter. Table and symbols own their own production workload
fixtures. Run the span verification from the repository root:

```sh
cargo bench --locked --manifest-path crates/ryo/joined/Cargo.toml -p idiomatic-sh-ryo-replay \
    --bench instrumentation -- --samples 3
```
