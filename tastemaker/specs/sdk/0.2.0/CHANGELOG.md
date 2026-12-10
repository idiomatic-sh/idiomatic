# sdk 0.2.0

- Pin `idiomatic.arch/entry@0.2.0`.
- Accept composed handle exports (`<resource>::<Handle>`), public sub-resource modules (`<resource>::<subresource>::*`), and `pub(crate) mod` internal entry modules in `resource`, `entry-module`, and `verb-resolves`.

# sdk 0.1.5

SDK tests own their test support. The SDK resources declare their reexports and place entry 0.1.3.
