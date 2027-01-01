## 0.1.2

Forbid inherent `impl` blocks (excluding `#[cfg(test)]`) in `factory.rs` while continuing to allow trait `impl` blocks on private adapter structs.

## 0.1.1

Enforce one factory per injectable component, static dispatch and caller-selected dependencies.

## 0.1.0

Require public construction through the crate factory.
