# Instrumentation

Choose an `Instruments` implementation when constructing the workload. For example, `FileScanner::new(Off)` binds the scanner’s instruments once, and `scanner.scan(path)` takes the directory to inspect. The caller names its points, outcomes and counters, and supplies a borrowed slice of counts at span close. `Off` is the default zero-sized implementation. The file scanner example uses `files_scanned` and `files_skipped`.

Use `let guard = instruments.span(point);` to open a span without counters. An iterator can own the guard so that dropping the iterator closes the span, even after partial consumption or during unwinding. Drop nested guards in reverse order on the worker that opened them. Never retain an iterator past its enclosing span. If you open another span while the iterator is alive, close that span before dropping the iterator.

Use `instruments.measure_pulls(point, source)` when timing a lazy iterator. Each source pull closes before the consumer receives its item. The first exhausted pull is timed once. Dropping the iterator early adds no measurement. Observers that record source locations can override `enter_pull` and read `PullPoint::location()` to identify the production call site.

Run `cargo test --locked` for the public contract. Run `cargo bench --locked --bench off` to compare a bare operation with an instrumented operation. The signed API and release instruction checks use the pinned tools recorded in `checks/`.

Enable the `recording` feature to use `instrumentation::recording::Recorder`. Clone one recorder into the workers, join them, and call `snapshot()`. Results retain each thread's point calls, caller-named counts and outcomes. A duplicate count, overflow, cross-thread close or out-of-order close invalidates the recording. Retry a snapshot after active spans close. A raw `enter` token abandoned without `leave` keeps the snapshot unavailable. A `span` guard closes during unwinding, so a snapshot can include a call that panicked without reporting a failure outcome. Discard the recording if a worker panics and you need a complete run. Recording uses the standard library and adds no Cargo dependencies.

## QA checklist

- [ ] Can an independent client build the packaged crate offline? [Isolation check](checks/isolated.py)
- [ ] Does the default build match its [signed API](checks/api.txt)?
- [ ] Does the recorder match its [signed API](checks/api-recording.txt)?
- [ ] Do recorder tests attribute counts to the right worker and reject invalid spans? [Recorder tests](tests/recording.rs)
- [ ] Does Off still cost the same as the bare operation? [Instruction and allocation checks](checks/off.py)
- [ ] Which test would catch the last accepted review finding?

Attach the revision, commands and results to the package PR.
