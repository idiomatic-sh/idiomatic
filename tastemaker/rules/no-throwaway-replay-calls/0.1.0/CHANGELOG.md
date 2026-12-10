# no-throwaway-replay-calls

## 0.1.0

New. Flags calls to `black_box(...)`, `std::hint::black_box(...)`, `core::hint::black_box(...)` (and imported aliases) in replay suite modules (`**/benches/suites/**/*.rs`) that appear outside a benchmark timing closure (`bench`, `bench_local`, `bench_values`, `bench_local_values`, `bench_refs`, `bench_local_refs`).
