# idiomatic-sh-ryo-json

Ryo’s JSON provider reads both standard JSON and JSON with comments so queries can inspect object members and array elements across configuration files.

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
    let dependencies = || ryo_language::ProjectDependencies {
        files: ryo_language::factory::new(kit.clone()).files(),
        context: ryo_language::factory::new(kit.clone()).context(),
    };
    // The testing feature exposes production dictionary wiring for standalone examples.
    let dictionaries = ryo_language::testing::dictionaries::factory::new(kit.clone());
    let trees = ryo_language::testing::trees::factory::new(kit.clone());
    let words = dictionaries.clone();
    let lookup = ryo_language::FileTrees::lookup(&trees).clone();
    let selected = ryo_language::factory::new(ryo_language::WalkSelection {
        instruments: kit.clone(),
        project: dependencies,
        worker: move |observer: Quiet| ryo_language::TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_language::CellsService,
            source: ryo_language::SourceTextService::owned(observer.clone()),
            diagnostics: ryo_language::DiagnosticRowsService::new(observer.clone(), words.clone()),
            relations: ryo_language::factory::new(observer).decoded(),
        },
    })
    .registration();
    let provider = ryo_json::factory::new(
        kit.clone(),
        selected,
        dictionaries,
        &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService, trees),
    )?;
    let path = "settings.jsonc".into();
    assert_eq!(provider.walk().recognizes(path), Recognition::Reads);
    Ok(())
}

```
