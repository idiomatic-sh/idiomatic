---
name: ryo
description: Use Ryo to write and run structural source-code queries (via the Rust SDK or Starlark `.star` query packs), bind language providers, and profile/replay Ryo workloads.
---

# Ryo

Ryo is a typed structural source-code query engine supporting 14 language providers (Rust, TypeScript/JS, Python, Go, Bash, CSS, Elixir, Haskell, HTML, JSON, Markdown, SQL, TOML, YAML). Use Ryo whenever you need deterministic, zero-copy structural analysis, architectural rule evaluation, or multi-language linting.

## When to use Ryo

- **Architectural & policy checks (via Tastemaker):** Tastemaker rules run Ryo queries over repositories to enforce structural, layout, boundary, and performance invariants.
- **Standalone Rust analysis (`idiomatic-sh-ryo-sdk`):** Embed Ryo in Rust tools using `ryo::factory::new`, `ryo::query::select` (`Query`, `Selector`), `Client::compile`, and `Program::query` / `Program::query_stream` against caller-selected language providers.
- **Declarative `.star` query packs (`idiomatic-sh-ryo-binding-starlark`):** Author multi-rule packs in Starlark (`QUERY = query(select.ast(...).has(field(...)))`) evaluated directly into typed `ryo::query::Rule` definitions with strict memory and execution budgets.

## Quick start

1. **Rust SDK (`projects/ryo/crates/sdk`):**
   - Depend only on the public SDK (`idiomatic-sh-ryo-sdk`), caller-selected language provider crates (`idiomatic-sh-ryo-{rust,typescript,python,...}`), and shared tooling — never on internal `kernel/*` or `engine` crates (`tools-depend-on-sdk-only` enforces this).
   - Construct a `Client` with `ryo::factory::new(Settings { workers, cache }, providers)` (using a provider reference, slice, or `ryo::languages!(...)`), compile `Vec<Rule>` with `Client::compile`, and execute with `Program::query` or `Program::query_stream`.
   - See [the SDK README](../../../projects/ryo/crates/sdk/README.md) for a complete runnable example verified by `asymptote check --root projects/ryo --tool test-doc`.
2. **Starlark packs (`projects/ryo/crates/bindings/adapters/starlark`):**
   - Load `.star` rule files through [`idiomatic-sh-ryo-binding-starlark`](../../../projects/ryo/crates/bindings/adapters/starlark/sdk/README.md) (`ryo_binding_starlark::factory::new()` and `rules::Client::load`) into `Vec<ryo::query::Rule>` and compile via `Client::compile`.
   - Keep benchmark/linter rules strictly inside query packs — never leak linter quirks or rule names into the engine, planner, or language adapters.
3. **Profiling & verifying Ryo changes:**
   - **Inner loop (1–3 s):** Run crate-local `dhat` allocation proofs (`cargo test --locked --all-features -p <pkg> --test allocations`) and replays (`benches/performance.rs` via `ryo-replay` / `ryo-profiler`).
   - **Outer loop:** Use `--profile dev-release` for `tools/perf/e2e-gate/runner` or `--config 'profile.release.lto="thin"' --config 'profile.release.codegen-units=16'` for workspace crates during iteration; reserve single-CGU fat-LTO strictly for final verification.
   - **Hard laws for developing Ryo internals:** Read [ryo-structural-laws](../ryo-structural-laws/SKILL.md), [architecture](../architecture/SKILL.md), [testing-contracts](../testing-contracts/SKILL.md), and [perf-iteration](../perf-iteration/SKILL.md) before changing any crate under `projects/ryo/`.

## Local checks for each crate

From `projects/ryo`, follow [fast checks first](../asymptote/SKILL.md#when-to-run-checks). Use `tm check <crate-path>` for filtered reports or `asymptote check --tool tastemaker` for the workspace. Run `asymptote check --groups no-compile` for formatting, Tastemaker, and dependency policy.

Once the crate has zero findings and suppressions, set `PR_BASE` to the actual PR base branch and run the compiler-backed PR checks on the same revision:

```sh
git fetch origin "$PR_BASE"
GITHUB_BASE_REF="$PR_BASE" asymptote check --groups pr-clippy,pr-test --diff "origin/$PR_BASE"
```

To reproduce CI in one pass, run `GITHUB_BASE_REF="$PR_BASE" asymptote check --groups pr --diff "origin/$PR_BASE" --format github`.
