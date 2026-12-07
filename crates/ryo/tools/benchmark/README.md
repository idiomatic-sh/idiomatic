# Ryo benchmark runner

A package benchmark implements `ReplayCase<I: Instruments>` and registers each case with `Suite`. The runner verifies
the pinned manifest and payloads, restores fresh state before every sample, times the production operation, and checks
its independent answer and point counts. Its report contains monotonic wall time and current-thread CPU time.
Production packages use this tool through a development dependency.

The tool owns the Django span used to verify the Ryo adapter. Table and symbols own their own production workload
fixtures. During preparation, the case binds the suite’s recorder to an `IndexSpan` and verifies the audit against the captured point. The timed workload binds `Off` at construction. Each dispatch takes only the captured input.
Run the span verification from the repository root:

```sh
cargo bench --locked --manifest-path crates/ryo/joined/Cargo.toml -p idiomatic-sh-ryo-replay \
    --bench instrumentation -- --samples 3
```

The SHA-256 of the original Django span payload is
`61561006f7a55c4cb9b9f901f5724e610a036012f5c1b59eb4dbf415aa6764ea`. The point came from a candidate table replay
at engine revision `9ef7ff37`. Its row counts are independently cross-checked against the frozen row-key workload from
the earlier reference image, identified in the manifest by `table_capture_sha256`. The timed Off operation can be optimized
away, so its reported interval includes the sampler's own cost. Table's crate-local workload measures the index construction.
A manifest's point may declare `outcomes = { name = count }`; an omitted outcome map expects none.
