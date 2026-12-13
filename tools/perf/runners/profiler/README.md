# Ryo profiler

At the composition root, bind the recorder supplied by `ryo_profiler::profile` when constructing each instrumented workload. Workers can share the constructed workload. The returned profile keeps
the application's original result and the recorder's per-thread inventory of completed spans, named counts and outcomes.
The monotonic wall interval includes joined workers. Thread CPU covers the caller of `profile`.

The first executable input is the captured instrumentation call from Django's table index build. Its application return
value is Rust unit. The profiler invokes the Off adapter and the recording adapter with the same decoded input, checks
the recorded point against the independent manifest, and prints one completed call with 1,043 rows in and 1,043 out.
Run from the repository root:

```sh
cargo run --locked --manifest-path projects/ryo/Cargo.toml -p idiomatic-sh-ryo-profiler -- \
    tools/perf/runners/replay/tests/fixtures/instruments/django-index-build
```

This fixture measures the instrumentation call. Table's own PR exercises the actual index construction. The linked
engine provides the full-program profiling gate. Heap, hardware events, syscalls and process-resource measurements
are unavailable in this fixture. Its wall and CPU readings are observations, with no latency budget attached.

## Heap profiling in a dedicated executable

Enable the profiler's `heap` feature and install `ryo_profiler::heap::HeapAllocator` as the executable's
global allocator. Use `HeapAllocator::system()` for the system allocator or
`HeapAllocator::from_allocator(inner)` to wrap the allocator used by the workload. The profiler reserves
the process-wide tracing subscriber. Keep timing runs in a separate binary without the wrapper.

Call `heap::start()` once per pass and clone the returned heap for workers. Each worker enters a point
with `heap.enter(name)` and drops its guard on the same thread. Only the innermost scope owns an allocation.
Use `heap.pause()` while recording observations. During a pause, frees still reduce the original point's
live bytes. After closing guards and joining workers, call `heap.snapshot()` once to seal the pass.

Each point reports its allocation count, cumulative requested bytes, peak simultaneous requested bytes,
bytes still live at the snapshot and frees on other threads. The wrapper implements growth with a new
allocation followed by a free. Both buffers contribute to the peak during the copy. The counts exclude
allocator metadata and do not measure process RSS.

Scopes nest up to 128 levels. The process reserves up to 1,048,576 group IDs across passes, workers and
points, including internal groups. IDs remain distinct so a later pass can release an older block safely.
A capacity or scope ordering error invalidates the snapshot.

Run the allocator integration test with the workspace lockfile from the repository root.

```sh
cargo test --locked --offline --manifest-path projects/ryo/Cargo.toml \
    -p idiomatic-sh-ryo-profiler --features heap --test heap
```
