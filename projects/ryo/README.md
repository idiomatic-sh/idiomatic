# Ryo

Query source repositories with typed structural queries from Rust. The SDK (`idiomatic-sh-ryo-sdk`, library name `ryo`) compiles typed `QuerySpec` / `MultiQuerySpec` rule packs into sealed executables and runs zero-copy structural walks against caller-selected language providers.

## Install

| Language | Command |
| --- | --- |
| rust | `cargo add idiomatic-sh-ryo-sdk` |

## Usage

Start with the [SDK example](crates/sdk/README.md) to bind a language provider, compile a `QueryPackSpec`, and run a batch query through `ryo::query`:

1. Add the [language provider crates](crates/languages/providers/adapters) your application needs (each implements `SyntaxTreeProviderServicePort` and `SyntaxTreeServicePort` from [`idiomatic-sh-ryo-language`](crates/languages/providers/interface/README.md)).
2. Bind each provider with `ryo::query::BoundProvider::new`, compile your rules with `CompiledQuery::compile`, and register the provider descriptor on `ProviderRegistry::empty().with_provider(...)`.
3. Build a runner via `ProviderRegistry::build_runner` (or stream files via `StreamRunEntryServicePort`) and execute with `RunEntryServicePort::run`.

During execution, each provider parses each candidate file into its native syntax tree and drives a direct preorder walk (`PreorderVisitorServicePort`) into Ryo's compiled `DecisionDag` and structural matcher with zero intermediate relational materialization.
