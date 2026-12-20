# no-public-options

## 0.4.0

Extend 0.3.0 to every field, variant and local input. Check both inputs and results on local traits and their implementations at every visibility. Retire internal-crates. Recognize raw Option paths, standard aliases, imported Serde derives and required test guards. Preserve private helper results, locals and standard, imported or qualified external contracts. Resolve absolute Serde paths and use the nearest visible import for derive, Option and trait aliases. Recognize raw Option aliases such as `r#Maybe`. A local primitive type import leaves an enclosing derive macro of the same name visible.

Serde derives mark wire payloads by convention. Syntax cannot establish DTO placement. Clap Parser, SQLx FromRow and PyO3 arguments remain checked unless a future placement excludes those boundaries. Scenario exclusions for tests, fixtures, benches and dedicated sparse storage must be supplied by adopting specs.

## 0.3.0

Reads every public signature, not only public fields (owner, 28 Nov: "optional is moronic"; no `Option` anywhere public): the parameters and the return type of a function declared `pub` (free or inherent) and of a method of a trait declared `pub`, and an `Option` at any depth of the type (`Vec<Option<T>>`, `Result<Option<T>, E>`), which 0.2.0 allowed. No file is excluded: the `dtos.rs` exclude goes (a wire shape that must stay optional is not public, or is an enum). Fixtures: `private-option` now finds the nested public field; `public-function-signatures` (three findings: a return, a parameter, a trait method), `private-function-signatures` (none). `internal-crates` is as in 0.2.0.

## 0.2.0

The `internal-crates` param names the library names of the crates a product splits its own engine into, which only its engine crates depend on (ryo's engine domain and store crates): a crate a workspace package binds under one of those names has no public API, so its files are not read; its `pub` items are the engine's internal surface. Fixture: `internal-crate-option` (the internal crate's field is not read; the same field in the depending crate is a finding). Everything else is as in 0.1.0.

## 0.1.0

The first release. It replaces the `no_public_options` dylint lint of the
deleted `crates/tastemaker/lints/architecture` library ( the custom lints
become Tastemaker rules defined in TOML): a named or positional field written plain `pub`, in
a struct written plain `pub`, whose type is `Option` (local policy). The
devtool starter's shared rule block places it with `include = ["**"]` and
`exclude = ["**/dtos.rs"]`: a wire representation is kept inside its adapter by
`dto-visibility` instead.

## Differences from the lint

- The type is read as written: a path type whose last segment is `Option`, so `Option<T>`,
 `std::option::Option<T>` and `core::option::Option<T>`. The lint resolved the type, so it
 also saw an `Option` behind a type alias. That is the gap: a private alias in the same
 module (a public alias is a `no-reexports` finding, and a domain's `types.rs` and
 `errors.rs` hold none, `no-domain-aliases`).
- A type of another crate named `Option` would be a finding; none is in use.

## Moving up from the no_public_options lint

- Add the shared rule block's entry to the product's `tastemaker.toml`:
 `{ package = "idiomatic.arch", version = "0.1.0", rule = "no-public-options", include = ["**"], exclude = ["**/dtos.rs"] }`.

## Fixtures

Each `//~ no_public_options` marker of the lint's UI fixtures is one failing fixture:
`public-option` (a named field), `qualified-positional` (`pub std::option::Option<u32>`) and
`beyond-types` (a public struct outside `types.rs`). Its passing cases pass:
`private-option` (private, `pub(crate)` and `pub(super)` fields, `Vec<Option<u32>>`, a
local), `semantic-choice` (an enum), `private-struct` (a public field of a private struct)
and `dtos-file` (a `dtos.rs`, outside the entry).

The `timings-flag` fixture holds the `cli-timings` template's rendered `src/timings.rs`, so
the flag every CLI will carry is proven to pass this rule.

## Help that says how to act

Every finding is printed with the rule's help, so the help says what to change and
where, and whether an ignore with a reason is ever legitimate, with the exact ignore
when it is. The rule's text states its reasons itself and cites no design ids.
