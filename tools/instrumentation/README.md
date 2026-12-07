# Instrumentation

Choose an `Instruments` implementation when constructing the workload. For example, `FileScanner::new(Off)` binds the scanner’s instruments once, and `scanner.scan(path)` takes the directory to inspect. The caller names its points, outcomes and counters, and supplies a borrowed slice of counts at span close. `Off` is the default zero-sized implementation. The file scanner example uses `files_scanned` and `files_skipped`.

Run `cargo test --locked` for the public contract. Run `cargo bench --locked --bench off` to compare a bare operation with an instrumented operation. The signed API and release instruction checks use the pinned tools recorded in `checks/`.

Enable the `recording` feature to use `instrumentation::recording::Recorder`. Clone one recorder into the workers, join them, and call `snapshot()`. Results retain each thread's point calls, caller-named counts and outcomes. A duplicate count, overflow, cross-thread close or out-of-order close invalidates the recording. Retry a snapshot after active spans close. If a worker drops a start or unwinds before closing it, discard the incomplete recording. Recording uses the standard library and adds no Cargo dependencies.
