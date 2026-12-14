# idiomatic-sh-ryo-python

Ryo’s Python provider reads source files and type stubs so queries can trace names to definitions and inspect imports and calls.

## Usage example

```rust
use ryo_language::{
    FixedNamesError, Instruments, MeasurementCount, OutcomeName, PointName, Recognition,
};
use ryo_python::settings::parser_settings::value::PythonParserSettings;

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
    let settings = PythonParserSettings::default();
    let files = ryo_language::author::concepts::files::factory::new(kit.clone());
    let dictionaries = ryo_language::DictionaryFactory::new(kit.clone());
    let provider = ryo_python::factory::new(
        kit,
        (settings, files),
        dictionaries,
        &mut ryo_language::OrdinaryRegistration,
    )?;
    let path = "api/client.pyi".into();
    assert_eq!(provider.walk().recognizes(path), Recognition::Reads);
    Ok(())
}
```
