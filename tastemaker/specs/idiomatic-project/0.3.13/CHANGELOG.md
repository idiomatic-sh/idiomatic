# idiomatic-project 0.3.13

- Pin `readme-blocks-executed@0.3.0`, add `crates/edges/cli/...` to `edge-composition-roles`, allow `**/schema.rs` and `**/src/cases.rs` in `allowed-paths`, parameterize `public-roots` for multi-crate public API workspaces, and exempt the top-level CLI composition shell `{cli}/Cargo.toml` from `crate-dependency-depth`.
- Consolidate `no-fixtures-feature@0.1.0` and `test-only-features@0.2.0` (parameterized by `test-only-features`) globally into `idiomatic-project`.

# idiomatic-project 0.3.12

- Drop `file-length-tests` so test files (`**/*_test.rs`, `**/test.rs`, `**/*_test/**`, `**/tests/**`) are exempt from `file-length` and are never artificially shredded, while keeping `file-length-source` (`max-lines = 800`, soft guideline with documented `// ignore: idiomatic.arch/file-length - <reason>` for cohesive hot kernels) for production source files.

# idiomatic-project 0.3.11

- Exclude `**/tests/fixtures/**` and `**/tests/frozen/**` from `no-tsv` so test fixture and frozen golden TSV datasets (such as language provider `tests/fixtures/unreachable_kinds.tsv` and `tests/frozen/*.tsv`) pass while authored `.tsv` files elsewhere remain forbidden.

# idiomatic-project 0.3.10

- Add `idiomatic.arch/dhat-leak-and-scale@0.1.0` on `["**/tests/**/*.rs", "**/*_test.rs"]` (excluding `**/tests/fixtures/**` and `**/tests/ui/**`) requiring every Rust test file calling `dhat::HeapStats::get` to read both retained memory (`curr_bytes` or `curr_blocks`) and total allocations (`total_blocks` or `total_bytes`).

# idiomatic-project 0.3.9

- Add `idiomatic.arch/no-throwaway-replay-calls@0.1.0` on `**/benches/suites/**/*.rs` to forbid `black_box` calls outside Divan benchmark timing closures (`bench`, `bench_local`, `bench_values`, `bench_local_values`, `bench_refs`, `bench_local_refs`).

# idiomatic-project 0.3.8

- Update `file-length` from `0.3.0` (single 400-line budget) to `0.4.0` (soft-guideline wording) split into two entries:
  - Production and general source (`file-length-source`, excluding test files, lockfiles, fixtures, and hash-bound benchmark evidence): `max-lines = 800`, targeting cohesive Rust/Python/TypeScript modules so services are not artificially shattered with drilled parameters.
  - Test files (`file-length-tests`, matching `**/*_test.rs`, `**/test.rs`, `**/*_test/**`, `**/tests/**` and excluding `**/tests/fixtures/**` and `**/tests/ui/**`): `max-lines = 1200`.
- Add `idiomatic.arch/closed-test-targets@0.1.0` parameterized by `allowed-test-targets` to close top-level `tests/<stem>.rs` names and require explicit `[[test]]` declarations in each crate's `Cargo.toml`.
- Add `idiomatic.arch/markdown-paths-exist@0.1.0` to verify local file and directory links in Markdown documents against `filesystem.file`.
- Add `no-machine-paths-in-ui` (`idiomatic.arch/no-machine-paths-shipped@0.1.0` on `**/tests/ui/**/*.rs`) to catch machine-specific paths in UI Rust test sources without removing `**/tests/**` from the main exclude.
- Add `idiomatic.arch/replay-corpus-matrix@0.1.0` parameterized by `replay-corpora` (`list<table>` of `{ corpus = "..." }` rows; `[]` opts out).
