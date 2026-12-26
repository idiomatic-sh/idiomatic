# idiomatic-sh-ryo-ryoql

Parses structural RyoQL (`pattern`, `step`, `match`, `where`, `emit`, `exclude`, `suppress`) rules into a typed AST without language- or linter-specific knowledge.

## Usage example

```rust
use instrumentation::Off;
use ryo_ryoql::pattern::interface::PatternServicePort as _;
use ryo_ryoql::pattern::types::PatternLibrary;

let tokens = ryo_ryoql::query_tokens::factory::new(Off);
let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::default(), Off);
let rule = parser.parse("match n: ident; emit n;".into()).expect("valid rule");
assert_eq!(rule.first.emit.as_ref(), "n");
```
