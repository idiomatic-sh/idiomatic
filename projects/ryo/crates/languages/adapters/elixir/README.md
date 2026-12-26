# idiomatic-sh-ryo-elixir

Ryo's canonical zero-copy Elixir language provider backed by `tree-sitter-elixir`, lending live syntax trees through `SyntaxTreeProviderServicePort` and `PolicyServicePort`. Exposes pure Elixir syntax productions, lexical tokens, numeric/string/name/alias-resolved qualified facts, lexical scopes and O(1) semantic edges (`Declaration` and `Shadowed`), and raw `#` comments lazily on demand.

## Usage example

```rust
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort as _;
use ryo_language::{Instruments, MeasurementCount, OutcomeName, PointName};

#[derive(Clone, Copy)]
struct Quiet;

impl Instruments for Quiet {
    type Start = ();

    fn enter(&self, _: PointName) {}

    fn leave(&self, _: (), _: &[MeasurementCount]) {}

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

fn main() {
    let provider = ryo_elixir::factory::new(Quiet);
    let vocabulary = provider.grammar();
    assert!(!vocabulary.kinds.0.is_empty());
}
```
