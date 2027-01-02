# Ryo profiler

At the composition root, bind the recorder supplied by `ryo_profiler::profile` when constructing each instrumented workload. Workers can share the constructed workload. The returned profile keeps
the application's original result and the recorder's per-thread inventory of completed spans, named counts and outcomes.
The monotonic wall interval includes joined workers. Thread CPU covers the caller of `profile`.

The first executable input is the captured Django instrumentation fixture (`django-index-build`). Its application return
value is Rust unit. The profiler invokes the Off adapter and the recording adapter with the same decoded input, checks
the recorded point against the independent manifest, and prints one completed call with 1,043 rows in and 1,043 out.
Run from the repository root:

```sh
cargo run --locked --manifest-path projects/ryo/Cargo.toml -p idiomatic-sh-ryo-profiler -- \
    tools/perf/runners/replay/tests/fixtures/instruments/django-index-build
```

This fixture measures the instrumentation call itself. Crate-local replays exercise individual kernel and engine operations, and the E2E gate provides the full-program profiling gate. Heap, hardware events, syscalls and process-resource measurements
are unavailable in this fixture. Its wall and CPU readings are observations, with no latency budget attached.

Append `--self-time profile.tsv` to collect an exclusive profile after the
capture passes verification. The normal report remains on stdout. For a
custom workload, call `ryo_profiler::profile_exclusive` and inject a clone
of its argument into each worker. Join the workers before returning. The result is an error if spans remain open or were abandoned. Each
point in `observations.points` excludes nested spans on the same thread.
