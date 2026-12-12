# no-unwrap-or-default 0.1.0

The first release. Reports `.unwrap_or_default()` on `Result`-returning or fallible call, macro, method, and binding receivers as well as `Result::unwrap_or_default` passed as a function value, while leaving benign `Option` defaults on struct fields (`row.field.unwrap_or_default()`) and standard `Option`-returning collection/slice/iterator/path accessors (`.get(..)`, `.remove(..)`, `.first()`, `.last()`, `.next()`, `.parent()`, etc., through pure combinators) untouched. Placed on production Rust code by `idiomatic-rust`.
