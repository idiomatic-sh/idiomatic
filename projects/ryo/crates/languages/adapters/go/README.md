# idiomatic-sh-ryo-go

Ryo's canonical zero-copy Go language provider over `idiomatic-sh-ryo-parser-go` (`ryo_parser_go`) lends live 16-byte flat preorder syntax trees through `SyntaxTreeProviderServicePort` and `PolicyServicePort`, exposing pure Go syntax, lexical, import-qualification, and lexical-binding facts lazily on demand.

## Usage example

```rust
use ryo_language::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort as _;

#[derive(Clone, Copy)]
struct Quiet;

impl Instruments for Quiet {
    type Start = ();
    fn enter(&self, _: PointName) {}
    fn leave(&self, _: (), _: &[MeasurementCount]) {}
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

fn main() {
    let provider = ryo_go::factory::new(Quiet);
    let vocabulary = provider.grammar();
    assert!(!vocabulary.kinds.0.is_empty());
}
```
