# opaque-fluent-builders

## 0.1.0

New. Requires every `pub struct` that owns at least one consuming fluent builder method (`pub fn <name>(self, ...) -> Self` or `mut self`) in the same package to keep all of its record and tuple fields non-public (private, `pub(super)`, or `pub(crate)`), while leaving passive data records unaffected.
