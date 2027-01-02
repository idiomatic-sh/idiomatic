# Ryo

Query source repositories with typed structural queries from Rust. The SDK (`idiomatic-sh-ryo-sdk`, library name `ryo`) compiles typed `Rule` packs built with `ryo::query::select` (or loaded from Starlark `.star` files via `idiomatic-sh-ryo-binding-starlark`) and runs zero-copy structural walks against caller-selected language providers.

## Install

| Language | Command |
| --- | --- |
| rust | `cargo add idiomatic-sh-ryo-sdk` |

## Usage

Start with the [SDK example](crates/sdk/README.md) to compose caller-selected language providers, compile a `Vec<Rule>`, and run batch or streaming queries through `ryo::query`:

1. Add the [language provider crates](crates/languages/providers/adapters) your application needs (each implements `SyntaxTreeProviderServicePort` and `SyntaxTreeServicePort` from [`idiomatic-sh-ryo-language`](crates/languages/providers/interface/README.md)).
2. Build a `Client` with `ryo::factory::new(Settings { workers, cache }, providers)` (passing a single provider, a tuple/slice, or `ryo::languages!(...)`), and compile rules with `Client::compile(vec![Rule { id, query }])`.
3. Execute the compiled `Program` over `Files::Memory(...)` or `Files::Disk { root, files, overrides }` with `Program::query` (or `Program::query_stream` / `Program::query_profiled`).

For declarative multi-rule `.star` packs, load Starlark modules into typed `ryo::query::Rule` values with [`idiomatic-sh-ryo-binding-starlark`](crates/bindings/adapters/starlark/sdk/README.md) (`QUERY = query(select.ast(...).has(field(...)))`) and compile them with the same `Client::compile`.

During execution, each provider parses candidate files into its native syntax tree and drives a direct preorder walk (`PreorderVisitorServicePort`) into Ryo's compiled matcher with zero intermediate relational materialization.
