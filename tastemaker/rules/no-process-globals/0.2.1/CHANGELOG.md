## 0.2.1

- Replace RyoQL `in [...]` list membership with `glob_any` for published tm 0.1.4 compatibility.

# no-process-globals

## 0.2.0

Exempt `#[global_allocator]` (including `#[cfg_attr(..., global_allocator)]`) `static` declarations strictly in binary entry points (`src/main.rs` / `**/src/main.rs`) so CLI binaries may select their process allocator (`jemalloc` / `mimalloc`) without opening any general `static` loophole in libraries or beside the allocator.

## 0.1.0

New. Forbids any `static` item declaration (module-level or local, regardless of type) and any `thread_local!` or `lazy_static!` macro invocation in production source files. Immutable compile-time `const` tables remain allowed.
