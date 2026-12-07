# Ryo profiler

At the composition root, bind the recorder supplied by `ryo_profiler::profile` when constructing each instrumented workload. Workers can share the constructed workload. The returned profile keeps
the application's original result and the recorder's per-thread inventory of completed spans, named counts and outcomes.
The monotonic wall interval includes joined workers. Thread CPU covers the caller of `profile`.

The first executable input is the captured instrumentation call from Django's table index build. Its application return
value is Rust unit. The profiler invokes the Off adapter and the recording adapter with the same decoded input, checks
the recorded point against the independent manifest, and prints one completed call with 1,043 rows in and 1,043 out.
Run from the repository root:

```sh
cargo run --locked --manifest-path crates/ryo/tmp/Cargo.toml -p idiomatic-sh-ryo-profiler -- \
    crates/ryo/tools/benchmark/tests/fixtures/instruments/django-index-build
```

This fixture measures the instrumentation call. Table's own PR exercises the actual index construction. The linked
engine provides the full-program profiling gate. Heap, hardware events, syscalls and process-resource measurements
are unavailable in this fixture. Its wall and CPU readings are observations, with no latency budget attached.

## QA checklist

- [ ] QA1–QA2 Trace callers, data ownership, operation inputs and injected capabilities.
- [ ] QA3–QA4 Check required inputs, meaningful absence, directory roles and public contracts.
- [ ] QA5–QA6 Prove isolated correctness, real replay, allocation costs and whole-program observation.
- [ ] QA7–QA8 Run this stage’s gates and record review feedback, regression evidence and disposition.

Apply the [accepted feedback rubric](../../design/contracts/REVIEW-CHECKLIST.md#accepted-feedback-review).
Record this revision’s evidence and outstanding items in the [QA record](../../design/contracts/QA-DOCS.md#current-review-evidence).
