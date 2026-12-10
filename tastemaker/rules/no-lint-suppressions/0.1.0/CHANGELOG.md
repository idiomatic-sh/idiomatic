# no-lint-suppressions

## 0.1.0

New. Upgrades `allow-attributes-per-file` to cover `#[allow(..)]`, `#[expect(..)]` (outer and inner) via `"decorates"`, and `#[cfg_attr(..., allow/expect(..))]` via `syntax-tree` `attr` inspection, parameterized by `max-suppressions: integer` and reporting each suppression at its attribute span.
