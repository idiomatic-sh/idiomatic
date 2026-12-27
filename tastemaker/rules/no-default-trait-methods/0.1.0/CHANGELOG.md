# no-default-trait-methods 0.1.0

The first release.

## Updated

- Skip `#[cfg(test)]`, `#[test]`, and `#[bench]` scopes so test helper traits may still define defaults while production traits require every method to be implemented explicitly.
- Point the diagnostic span at the trait method's name (`{name}`) and refine `help` to guide implementers to remove default bodies so `rustc` enforces explicit behavior across every implementation and adapter.
