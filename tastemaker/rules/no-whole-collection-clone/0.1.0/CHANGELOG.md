# no-whole-collection-clone 0.1.0

Forbid `.clone()` and `Clone::clone(..)` on provably heap-allocated collections, strings, and boxed slices in production Rust while permitting `Arc`/`Rc` and `Copy` scalar clones.
