# one-type-per-name 0.2.4

- Generalize sibling extension-family adapter isolation to `{*family}/adapters/{adapter}/src/**` (and split `{*family}/adapters/{adapter}/{sub}/src/**` keyed by `concat(family, "::", adapter)` so sibling sub-crates beneath one adapter cannot duplicate visible type names), removing all legacy `languages/{provider}/` special-cases, and structurally scope 2-zone SDK edge exemptions strictly to `src/public/**` and `src/internal/**` inside packages declaring `Cargo.toml`, `api.txt`, `src/public.rs`, and `src/internal.rs` in the same crate directory.

# one-type-per-name 0.2.3

- Exempt `languages/providers/adapters/<provider>/` sibling language provider adapters.
