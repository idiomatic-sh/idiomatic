# Ryo

Query source repositories with RyoQL from Rust. The SDK validates queries, runs them against caller-selected language providers and returns typed results.

## Install

| Language | Command |
| --- | --- |
| rust | `cargo add idiomatic-sh-ryo-sdk` |

## Usage

The library name is `ryo`. Start with the [SDK example](crates/edges/sdk/README.md) to validate a query against the built-in filesystem relation.

For language-specific queries, add the [provider crates](crates/languages/adapters) your application needs. Use `LanguageRegistrations::with_provider` for one connection or `with_connections` for a group, then call `into_bundle` to build a validator or linter.
