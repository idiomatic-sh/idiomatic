## 0.20.1

Route product commands through CI features.

## 0.20.0

Read the MSRV from the product entry crate and require packaging smoke tests for command line products.

## 0.19.0

Name workspace checks by purpose. Use coverage, dylint, msrv, hack, resolution, clippy-all and workspace-tests without changing their commands.

## 0.18.0

Generate stable workspace doctests. Products that run doctests per crate can keep the workspace command for local use.

Keep check-all-targets available locally and run BDD and default-feature tests on each cross-platform runner.

## 0.17.0

Scope coverage and feature checks to CI_PACKAGES. Keep cross-os checks and select benches, BDD and default-feature tests independently on Linux.

## 0.16.0

Scope Cargo checks, Nextest, BDD and benches to CI_PACKAGES when supplied.

## 0.15.0

Check all targets, BDD and default tests across platforms. Isolate parallel bench tests and installation smoke tests in the Linux matrix.

## 0.14.0

Use Nextest for coverage. Select default tests without installation smoke tests and Linux workspace checks without repeating crate jobs.

## 0.13.0

Drop the legacy bucketed `test-core`, `test-cli`, and workspace `test-doc` entries so products declare pure-Rust per-crate `<crate>/test` (and `<crate>/doc`) tools directly.

## 0.12.1

Run the pinned nightly doctests on pull requests as well as local checks. Nextest cannot run documentation examples.

## 0.12.0

- Migrate to Asymptote 0.2.0 schema (`groups = [...]`, no `inputs`).

## 0.11.0

- Parameterize `cargo-msrv`'s `--path` with `cli` so products whose CLI lives at `crates/edges/cli` pass cleanly.

## 0.10.0

The distribution's tools follow its layout (distribution 0.4.0): one `smoke` tool in `release-tests` runs the command line crate's `smoke` test and, where `distribution/Cargo.toml` is, the distribution crate's `npm` and `pypi` tests. `test-distribution` (whose filter `targets_have_their_findings` named no test), `release-smoke` (with its `cargo::`/`npm::`/`pypi::` filters), the never-run `performance` (`--bench commands`) and `performance-distribution` are gone, and with them the `perf` group.

### Moving up from 0.9.0

- Replace `test-distribution` and `release-smoke` with `smoke`, and delete `performance` and `performance-distribution`.

## 0.9.0

`test-doc` runs the doctests on the nightly toolchain the product's `Cargo.toml` pins in `[workspace.metadata.api] nightly`,
read when the tool runs, so the version lives only in that manifest. Stable rustdoc does not check the error code of a
`compile_fail,E0…` doctest: such a doctest passed for any error, so a field renamed and made `pub` left its E0616 proof
green. A product that takes 0.9.0 declares that key. Nothing else changes.

## 0.8.0

The clippy tools run `-- --cap-lints warn` and pipe through `cargo_diagnostics.py` with `python3`: a denied lint is a SARIF
result the lock judges instead of aborting the run, only the codes the workspace lint tables deny (in workspace files) are
forwarded, and a compile error still fails the run. The default-features tool goes through the same filter. Every scenario
carries the same run lines.
