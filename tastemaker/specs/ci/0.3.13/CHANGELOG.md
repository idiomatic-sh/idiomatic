## 0.3.13

Batch affected crates into one check job per product and platform and remove push/edited check triggers.

## 0.3.12

Require workflow tests to prove shared Tastemaker changes select lint and architecture across all products and run the core and CLI scaffold tests on Linux.

## 0.3.11

Enforce the packaged CI workflow proofs and check every Python source for crate auditing.

## 0.3.10

Check that SDK releases skip the binary matrix and that command releases require successful builds. Keep the tag and actor checks for both.

## 0.3.9

Require the `model-check` and `fuzz` runners and their tests. Check that each suite runs only for products that declare it.

## 0.3.8

Require exactly check.yml, nightly.yml and release.yml. Keep the independent test suites and nightly audits, and remove workflow baseline seeding.

## 0.3.7

Require tests for Betterleaks inline markers and commit messages. Keep dependency and instrumentation audits in the nightly matrix.

## 0.3.6

Require independent release test suites and run default-feature tests in the cross-platform matrix.

## 0.3.5

Require sccache setup and credential handling tests. Check per-crate Linux benches, BDD and default features alongside parallel Clippy and release gates.

## 0.3.4

Require one job per crate on every runner, cancellable PR checks and manual releases from verified commits.

## 0.3.3

Require the package selection runner and its tests.

## 0.3.2

Require the parallel Cargo bench runner and its tests.

## 0.3.1

Require regression tests for PR synchronization, shared Tastemaker routing and releases bound to the products verified by a successful push check on main.

## 0.3.0

- Close the `scripts/{*path}` wildcard loophole: place only the explicit minimal CI-glue scripts (`affected_nextest.py`, `cargo_diagnostics.py`, `commitizen.py`, `component_timings.py`, `dhat_bmf.py`, `junit_run.py`, `sdk_api.py`), `scripts/checks/{check}_test.py`, and `scripts/checks/fixtures/{fixture}.jsonl`.
- Add `no-crate-auditing-scripts` forbidding CI helper scripts from importing `tree_sitter` / `tree_sitter_rust`, parsing `tastemaker.toml` / `tastemaker.lock`, invoking rustdoc JSON (`--output-format=json`, `--document-private-items`), or scraping `RYO_CONTRACT_RECEIPTS` / `CONTRACT\t` lines from `cargo test` stderr.

## 0.2.0

- Initial release.
