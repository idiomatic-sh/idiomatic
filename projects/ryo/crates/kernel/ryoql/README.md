# idiomatic-sh-ryo-ryoql

This crate reads RyoQL rules and links them to named fragments. It checks declarations and references before planning so errors can point back to the original source.

## Usage example

```rust
use instrumentation::Instruments;
use ryo_ryoql::{RuleProgram, RuleText, Syntax, parse::interface::ParseServicePort};

fn read_batches(
    syntax: impl Syntax,
    recorder: impl Instruments,
    batches: &[&[&RuleText]],
) -> Vec<Vec<RuleProgram>> {
    let parser = ryo_ryoql::factory::new(syntax, recorder);
    batches.iter().map(|rules| parser.rules(rules)).collect()
}
```
