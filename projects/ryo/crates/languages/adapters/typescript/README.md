# idiomatic-sh-ryo-typescript

Ryo’s TypeScript provider reads `.ts`, `.mts`, `.cts` and `.tsx` files so queries can trace declarations and imports. It recognizes JSX in `.tsx` files.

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
            relations: ryo_language::FlowRoles {
                keys: ryo_language::KeysService,
                flow_source: ryo_language::LosslessTreesService,
                decoded: ryo_language::factory::new(observer).decoded(),
            },
        },
    })
    .registration();
    let provider = ryo_typescript::factory::new(
        kit.clone(),
        selected,
        dictionaries,
        &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService, trees),
    )?;
    let path = "src/App.tsx".into();
    assert_eq!(provider.walk().recognizes(path), Recognition::Reads);
    Ok(())
}

```
