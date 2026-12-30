# no-intermediate-collect 0.1.0

Forbid `.collect()` immediately followed by `.into_iter()`, `.iter()`, `.iter_mut()`, or `.drain(..)` in production Rust to eliminate throwaway intermediate heap allocations.
