# no-lint-suppressions

## 0.1.0

New. Upgrades `allow-attributes-per-file` to cover both `#[allow(..)]` and `#[expect(..)]` (outer and inner) via `"decorates"`, parameterized by `max-suppressions: integer` and reporting each suppression at its attribute span.
