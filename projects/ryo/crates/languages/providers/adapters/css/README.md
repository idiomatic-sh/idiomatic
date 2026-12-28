# idiomatic-sh-ryo-css

Ryo's canonical zero-copy CSS language provider over Servo's `cssparser` lends live syntax trees through `SyntaxTreeProviderServicePort` and `PolicyServicePort`, exposing pure CSS Syntax Level 3 structure, lexical tokens, numeric/string/name facts, and comments lazily on demand.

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
    let provider = ryo_css::factory::new(Quiet);
    let vocabulary = provider.grammar();
    assert!(!vocabulary.kinds.0.is_empty());
}
```
