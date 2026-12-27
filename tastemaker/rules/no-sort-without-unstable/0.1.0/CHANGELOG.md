# no-sort-without-unstable 0.1.0

Forbid allocating stable `.sort()`, `.sort_by(...)`, and `.sort_by_key(...)` calls in production Rust in favor of in-place `.sort_unstable*()` variants.
