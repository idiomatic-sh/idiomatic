# idiomatic-sh-ryo-html

Ryo’s HTML provider parses documents so queries can find anchors, links and other URL references in element attributes.

## Usage example

```rust
use ryo_language::{
    FixedNamesError, Instruments, MeasurementCount, OutcomeName, PointName, Recognition,
};

#[derive(Clone)]
struct Quiet;

impl Instruments for Quiet {
    type Start = ();
    fn enter(&self, _: PointName) {}
    fn leave(&self, _: (), _: &[MeasurementCount]) {}
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

fn main() -> Result<(), FixedNamesError> {
    let provider = ryo_html::linked(Quiet)?;
    let path = "docs/index.html".into();
    assert_eq!(provider.walk().recognizes(path), Recognition::Reads);
    Ok(())
}
```
