# idiomatic-sh-ryo-toml

Ryo's canonical TOML language provider backed by `toml_parser`, exposing pure TOML syntax trees, lexical tokens, comments, decoded strings, numeric facts, and canonical dotted paths via `SyntaxTreeProviderServicePort` and `PolicyServicePort`.

## Usage example

```rust
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort as _;
use ryo_language::{Instruments, MeasurementCount, OutcomeName, PointName};

#[derive(Clone, Copy)]
struct Quiet;

impl Instruments for Quiet {
    type Start = ();
    fn enter(&self, _: PointName) {}
    fn leave(&self, (): (), _: &[MeasurementCount]) {}
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

let provider = ryo_toml::factory::new(Quiet);
let vocab = provider.grammar();
assert_eq!(vocab.roots.len(), 1);
```
