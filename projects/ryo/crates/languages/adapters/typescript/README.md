# idiomatic-sh-ryo-typescript

Ryo’s TypeScript provider reads `.ts`, `.mts`, `.cts` and `.tsx` files so queries can trace declarations and imports. It recognizes JSX in `.tsx` files.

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
    let provider = ryo_typescript::linked(Quiet)?;
    let path = "src/App.tsx".into();
    assert_eq!(provider.walk().recognizes(path), Recognition::Reads);
    Ok(())
}
```
