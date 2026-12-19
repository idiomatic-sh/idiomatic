## 0.4.1

Resolve package identities from manifests and preserve dependency checks across aliases.

# layer-order 0.4.0

- Enforce strict downward layering (`to-layer > from-layer`, forbidding both upward and same-layer peer dependencies) across normal, build, and dev dependencies alike (allowing upward/external internal dev-dependencies only when explicitly named in `allowed-dev-internals`).
- Enforce closed internal-package membership (`internal-packages`, `allowed-external-internals`, `allowed-dev-internals`) on every layered manifest so no layered crate can add a normal, build, or dev dependency on an unlayered or non-local internal package (including registry/git/workspace-table aliases).

# layer-order 0.3.0

- Rank packages by full relative directory path (`{*from}/Cargo.toml`) instead of only the final directory segment, so multiple crates sharing `interface/` or `adapters/` directory names (such as `crates/languages/interface` and `crates/kernel/table/interface`) are unambiguously ranked and enforced.
