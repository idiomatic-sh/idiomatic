# no-process-globals

## 0.1.0

New. Forbids any `static` item declaration (module-level or local, regardless of type) and any `thread_local!` or `lazy_static!` macro invocation in production source files. Immutable compile-time `const` tables remain allowed.
