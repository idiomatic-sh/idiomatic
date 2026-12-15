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
    // The testing feature exposes production dictionary wiring for standalone examples.
    let dictionaries = ryo_language::testing::dictionaries::factory::new(kit.clone());
    let trees = ryo_language::testing::trees::factory::new(kit.clone());
    let words = dictionaries.clone();
    let lookup = ryo_language::FileTrees::lookup(&trees).clone();
    let project = kit.clone();
    let dependencies = ryo_language::factory::new(ryo_language::WalkSelection {
        instruments: kit.clone(),
        project: move || ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(project.clone()).files(),
            context: ryo_language::factory::new(project.clone()).context(),
        },
        worker: move |observer| ryo_language::TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_language::CellsService,
            source: (),
            diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
            relations: settings,
        },
    })
    .registration();
    let provider = ryo_python::factory::new(
        kit,
        dependencies,
        dictionaries,
        &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService, trees),
    )?;
    let path = "api/client.pyi".into();
    assert_eq!(provider.walk().recognizes(path), Recognition::Reads);
    Ok(())
}

```
