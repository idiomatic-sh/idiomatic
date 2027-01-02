# dhat-leak-and-scale 0.2.0

- Expanded `dhat-leak-and-scale` coverage to `**/benches/**/*.rs` in addition to `**/tests/**/*.rs` and `**/*_test.rs` so DHAT allocation benchmarks under `benches/allocations/**` are held to the exact same retained-heap + total-allocation enforcement.
- Added `benches` file-scope recognition alongside `tests` and `src` for 1-hop helper resolution.
