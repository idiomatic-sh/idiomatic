# idiomatic-sh-ryo-sql

Ryo's canonical SQL language provider over Apache DataFusion's `sqlparser` lends live syntax trees through `SyntaxTreeProviderServicePort` and `PolicyServicePort`, exposing pure ANSI/ISO SQL AST structure, exact lexical tokens, comments, literal/name facts, and lazy CTE/table lexical scoping.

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
    let provider = ryo_sql::factory::new(Quiet);
    let vocabulary = provider.grammar();
    assert!(!vocabulary.kinds.0.is_empty());
}
```
