# idiomatic-sh-ryo-haskell

Provides a zero-copy Haskell syntax-tree language provider for Ryo backed by `tree-sitter-haskell`, exposing grammar vocabulary, lexical tokens, comments, import-aware qualified names, and lexical scope bindings without an intermediate shadow tree.

## Usage example

```rust
use ryo_haskell::settings::Settings;

let settings = Settings::default();
assert_eq!(settings, Settings::default());
```
