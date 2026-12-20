---
name: ci-cd
description: Design, edit, and verify CI/CD workflows, local CI commands, crate-scoped matrices, release pipelines, and nightly suites.
---

# CI/CD

Every CI rule in this repository follows five hard principles. Enforce every rule in [ci/workflows_test.py](../../../ci/workflows_test.py) and [tastemaker/specs/ci](../../../tastemaker/specs/ci), not in prose alone.

## 1. Zero logic in GitHub Actions — portable local `ci/` commands

Assume the repository may move off GitHub Actions to another runner at any moment.

- **All CI logic lives in `ci/` and `asymptote.toml`.** Every workflow file in [.github/workflows](../../../.github/workflows) is an ultra-thin caller:
  - A checking job ends in **one** `asymptote check` invocation.
  - A non-checking job runs **one** hexagonal command (`ci/<job>/command.py`) or official setup/cache/upload action. A pinned `actions/github-script` step may load the cache adapter with a single `require()` call.
  - Never put branching shell scripts, loops, filtering, version logic, or matrix computation inline in workflow YAML.
- **Portable and locally runnable:** Every check and helper script under `ci/` must run directly from a local shell without GitHub-only APIs, environment assumptions, or runner-specific hacks. Inject external services (GitHub API, git diff, manifests) through ports in `ci/<job>/` with unit tests over fakes.
- **Name CI ports, suites, and jobs after the check concept, never the tool:** Name outbound ports, suites, and workflow jobs for the verification or release capability (`unit_test`, `bdd`, `fuzz`, `mutation`, `model_check`, `secrets`, `lint_architecture`), never after the backing runner or tool (`asymptote`, `kani`, `cargo-fuzz`, `betterleaks`, `tm`). The tool name belongs solely inside the concrete adapter implementing that capability. See [interface ownership](../interface-ownership/SKILL.md#define-the-contract).
- **Keep structural checks out of Python:** Never write ad-hoc Python or shell scripts in `ci/` to parse Rust code or enforce architecture rules; structural invariants belong in Tastemaker and behavioral proofs belong in Rust.

## 2. Prove changes before merge and release manually

- **Run `check.yml` only on `pull_request` and `workflow_dispatch`.** Use `cancel-in-progress: true` to cancel superseded checks. On `main`, the required `gate` with `strict: true` and `enforce_admins: true` makes post-merge runs redundant.
- **Run `release.yml` only on `workflow_dispatch`.** Ryo, Tastemaker and Asymptote each version their workspace crates in lockstep. Batch feature merges on `main` cause zero release activity. Merge a release PR, then dispatch once on `main` for that product. Verify the product's successful gate on that commit or its merged PR before creating the version tag. Dispatch on the tag to build and publish, including for retries.
- **All code on `main` must already be proven.** Every required check — including cross-OS (`ubuntu-26.04-arm`, `macos-26`, `windows-2025`), coverage, MSRV, custom Dylint, clippy, feature-hack, fresh resolution, packaging smoke, and tests — runs upfront in [check.yml](../../../.github/workflows/check.yml) before merge.
- **Never duplicate checks at release time.** [release.yml](../../../.github/workflows/release.yml) strictly tags, builds release artifacts, and publishes verified commits from `main`. It never re-runs tests, linters, coverage, or checks already proven by `check.yml`.

## 3. Operate at crate granularity everywhere

Crates are the unit of change, caching, and verification.

- **Use one row per affected crate.** [ci/changes/](../../../ci/changes/) computes the Cargo reverse-dependency closure. Use the same rows for `crate`, `check-coverage` and `check-cross-os`. Run the last matrix once per crate on each of `ubuntu-26.04-arm`, `macos-26` and `windows-2025`. Skip all three matrices when empty. Never bundle crates or cap matrix parallelism.
- **Set `CI_PACKAGES` to the exact Cargo package on each row.** On x86-64 Linux, run all-feature Clippy, Nextest, stable doctests, crate proofs, `test-benches`, and `test-bdd` in the same build directory (without repeating `test-default`, which cross-OS covers). Skip benches or BDD only when Cargo reports no matching target. Run `release-coverage` separately for each package. Local [cargo_scope.py](../../../ci/scripts/checks/cargo_scope.py) commands without `CI_PACKAGES` cover the workspace.
- **Run default-feature Nextest and BDD in `cross-os`.** Linux `crate` and `check-release-gates` already compile and lint all targets, so cross-OS skips redundant `check-all-targets` and bench compilation. Only the API package adds `api` on macOS. Split workspace release tests into independent parallel rows for stable documentation (`linux-check`), `smoke`, outstanding `memory` checks, and `python-release`.
- **Split the release gates.** Run four independent jobs per workspace. Use `clippy` for the all-feature SARIF ratchet, `release-clippy` for default features, `release-hack` for affected packages and `release-resolution` for publishable workspace siblings. Keep strict per-crate Clippy as well.
- Expand workspace suites for manual checks, shared infrastructure edits (`SHARED`), workspace manifests/lockfiles, or cross-product readers.
- **Route root-only and doc-only edits cleanly:** prose, skills, and root-only config files (`ROOT_ONLY`, `ROOT_ONLY_DIRS`) run root checks only with zero Rust builds.

## 4. Zero duplication across workflows (`nightly.yml` is strictly nightly-only)

- **[nightly.yml](../../../.github/workflows/nightly.yml) runs only slow suites that do not belong on every PR:** root `tool-audit` (dependency and instrumentation checks), per-crate `nightly-mutants` (`cargo-mutants`), deterministic Valgrind Callgrind `cpu-instructions`, nightly ecosystem `bench`, and `nightly-32bit`. Secret scanning runs on every PR and in pre-commit via `betterleaks`.
- **Never repeat PR or release checks in `nightly.yml`.** When a check moves into `check.yml`, remove it (and any dead cache or setup steps) from `nightly.yml` in the same PR.

## 5. Fast by construction

- **Never serialize independent slow suites.** Split long-running suites into independent parallel matrix jobs, and run independent test/bench executables concurrently across runner cores rather than serially in debug mode.
- **Never build tools to install them in PR CI.** Use prebuilt binaries via `tools/install.py --profile <minimal-profile> --no-build` with minimal toolchains per job (no Rust, Node, Go, or `mold` in jobs that do not need them).
- **Enable hosted sccache for compiling checks, nightly and benchmark jobs.** After tool installation, load [the cache adapter](../../../.github/scripts/sccache-gha.js) to mask the runtime token before exporting the selected Actions cache settings. Prefer v2 when enabled with a results URL, fall back to v1 with a cache URL and skip setup when required inputs are missing. Keep `RUSTC_WRAPPER` empty for pre-install Rust cache metadata. Clear both `RUSTC_WRAPPER` and `CARGO_BUILD_RUSTC_WRAPPER` in the root check and release builds.
- **Allow PR and manual checks to save caches.** Choose one writer for each shared cache key.
- **Verify locally before pushing.** Run `tm validate` and `asymptote check --root . --groups repository,repository-check` (which runs all `ci/` pytest suites, `actionlint`, strict offline `zizmor`, `taplo`, `yamllint`, and root `tm check`).
