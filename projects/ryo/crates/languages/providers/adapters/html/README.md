# idiomatic-sh-ryo-html

Ryo's canonical zero-copy HTML5 language provider over SWC's `swc_html_parser` lends live DOM syntax trees through `SyntaxTreeProviderServicePort` and `PolicyServicePort`, exposing pure WHATWG HTML5 elements, attributes, namespaces, decoded/raw/escaped string facts, numeric attribute facts, lexical tokens, comments, and document-scoped `id`/IDREF bindings lazily on demand.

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
    let provider = ryo_html::factory::new(Quiet);
    let vocabulary = provider.grammar();
    assert!(!vocabulary.kinds.0.is_empty());
}
```
