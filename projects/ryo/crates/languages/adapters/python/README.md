# idiomatic-sh-ryo-python

Ryo’s Python provider reads source files and type stubs so queries can trace names to definitions and inspect imports and calls.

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
    let provider = ryo_python::linked(Quiet)?;
    let path = "api/client.pyi".into();
    assert_eq!(provider.walk().recognizes(path), Recognition::Reads);
    Ok(())
}
```
