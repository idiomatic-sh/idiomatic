# no-default-impl 0.1.1

Also forbid all type-qualified `<Type>::default()` calls and `<Type>::default` function references in production Rust without collection exemptions.

# no-default-impl 0.1.0

Initial release of `idiomatic.arch/no-default-impl`.

## Added

- Flags `impl ... Default for ...` (unqualified, `core::default::Default`, `std::default::Default`), `#[derive(..., Default, ...)]`, enum variant `#[default]` attributes, and `Default::default()` / `..Default::default()` calls in production Rust.
- Skips `#[cfg(test)]`, `#[test]`, and `#[bench]` scopes.
- Guides authors toward explicit named constructors (`Type::empty()`, `Type::new(...)`) and exhaustive struct literals so adding a new field is always a compile error at every construction site.
