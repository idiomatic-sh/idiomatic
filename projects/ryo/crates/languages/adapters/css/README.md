# idiomatic-sh-ryo-css

Ryo’s CSS provider parses stylesheets so queries can find imported stylesheets and resources referenced by `url()`.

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
    let provider = ryo_css::linked(Quiet)?;
    let path = "assets/theme.css".into();
    assert_eq!(provider.walk().recognizes(path), Recognition::Reads);
    Ok(())
}
```
