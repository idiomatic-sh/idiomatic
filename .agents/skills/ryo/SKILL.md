---
name: ryo
description: Use Ryo to write and run structural source-code queries (via the Rust SDK or Starlark `.star` query packs), bind language providers, and profile/replay Ryo workloads.
---

# Ryo

Ryo is a typed structural source-code query engine supporting 14 language providers (Rust, TypeScript/JS, Python, Go, Bash, CSS, Elixir, Haskell, HTML, JSON, Markdown, SQL, TOML, YAML). Use Ryo whenever you need deterministic, zero-copy structural analysis, architectural rule evaluation, or multi-language linting.

## When to use Ryo

- **Architectural & policy checks (via Tastemaker):** Tastemaker rules run Ryo queries over repositories to enforce structural, layout, boundary, and performance invariants.
- **Standalone Rust analysis (`idiomatic-sh-ryo-sdk`):** Embed Ryo in Rust tools using `ryo::query` (typed `QuerySpec` / `MultiQuerySpec` / `QueryPackSpec`, caller-selected language providers, batch or streaming runners).
- **Declarative `.star` query packs (`idiomatic-sh-ryo-binding-starlark`):** Author multi-rule packs in Starlark (`select.ast(...)`, `child(...)`, `descendant(...)`, `rule(...)`) evaluated directly into Ryo's compiled query IR with strict memory and execution budgets.

## Quick start

1. **Rust SDK (`projects/ryo/crates/sdk`):**
   - Depend only on the public SDK (`idiomatic-sh-ryo-sdk`), caller-selected language provider crates (`idiomatic-sh-ryo-{rust,typescript,python,...}`), and shared tooling — never on internal `kernel/*` or `engine` crates (`tools-depend-on-sdk-only` enforces this).
   - Bind each provider with `ryo::query::BoundProvider::new`, compile your `QueryPackSpec` with `CompiledQuery::compile`, register on `ProviderRegistry::empty().with_provider(...)`, and execute through `RunEntryServicePort::run` or `StreamRunEntryServicePort`.
   - See `projects/ryo/crates/sdk/README.md` for a complete runnable example verified by `asymptote check --root projects/ryo --tool test-doc`.
2. **Starlark packs (`projects/ryo/crates/bindings/adapters/starlark`):**
   - Load `.star` rule files through `idiomatic-sh-ryo-binding-starlark` into `QueryPackSpec` and execute via the same SDK runner.
   - Keep benchmark/linter rules strictly inside query packs — never leak linter quirks or rule names into the engine, planner, or language adapters.
3. **Profiling & verifying Ryo changes:**
   - **Inner loop (1–3 s):** Run crate-local `dhat` allocation proofs (`cargo test --locked --all-features -p <pkg> --test allocations`) and replays (`benches/performance.rs` via `ryo-replay` / `ryo-profiler`).
   - **Outer loop:** Run thin-LTO parallel-CGU release builds (`--config 'profile.release.lto="thin"' --config 'profile.release.codegen-units=16'`) during iteration; reserve single-CGU fat-LTO strictly for final Go/No-Go benchmarks.
   - **Hard laws for developing Ryo internals:** Read [ryo-structural-laws](../ryo-structural-laws/SKILL.md), [architecture](../architecture/SKILL.md), [testing-contracts](../testing-contracts/SKILL.md), and [perf-iteration](../perf-iteration/SKILL.md) before changing any crate under `projects/ryo/`.
