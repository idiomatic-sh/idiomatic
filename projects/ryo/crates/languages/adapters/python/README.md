# idiomatic-sh-ryo-python

Ryo’s Python provider reads source files and type stubs so queries can trace names to definitions and inspect imports and calls.

## Usage example

```rust
use ryo_language::ProjectInputsServicePort as _;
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
    let kit = Quiet;
    let settings = ryo_python::settings::Settings::default();
    let dependencies = ryo_language::ProjectDependencies {
        files: ryo_language::factory::new(kit.clone()).files(),
        context: ryo_language::factory::new(kit.clone()).context(),
    };
    // The testing feature exposes production dictionary wiring for standalone examples.
    let dictionaries = ryo_language::testing::dictionaries::factory::new(kit.clone());
    let trees = ryo_language::testing::trees::factory::new(kit.clone());
    let provider = ryo_python::factory::new(
        kit,
        dependencies,
        dictionaries,
        &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService, trees),
        settings,
    )?;
    let path = "api/client.pyi".into();
    assert_eq!(provider.walk().recognizes(path), Recognition::Reads);
    Ok(())
}
```
