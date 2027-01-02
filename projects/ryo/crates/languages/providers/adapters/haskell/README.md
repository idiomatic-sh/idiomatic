# idiomatic-sh-ryo-haskell

Provides a zero-copy Haskell syntax-tree language provider for Ryo backed by `ryo_parser_haskell`, exposing grammar vocabulary, lexical tokens, comments, import-aware qualified names, and lexical scope bindings without an intermediate shadow tree.

## Usage example

```rust
use ryo_haskell::settings::Settings;

let settings = Settings::latest();
assert_eq!(settings, Settings::latest());
```
