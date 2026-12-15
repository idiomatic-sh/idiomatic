# idiomatic-sh-ryo-rust

Ryo’s Rust provider reads source files and Cargo manifests so queries can examine Rust syntax alongside package dependencies and build targets.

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
            source: (),
            diagnostics: (),
            relations: ryo_language::ExpansionRoles {
                elements: ryo_language::ElementReadsService,
                decoded: ryo_language::factory::new(observer.clone()).decoded(),
                symbols: ryo_language::SymbolTableService,
                names: ryo_language::NamesService,
                builders: ryo_language::BuildersService,
                expansion_marks: ryo_language::ExpansionMarksService,
                shapes: ryo_language::ShapesService,
                index: ryo_language::factory::new(observer).shapes(),
            },
        },
    })
    .registration();
    let provider = ryo_rust::factory::new(
        kit.clone(),
        selected,
        dictionaries,
        &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService, trees),
    )?;
    let path = "src/lib.rs".into();
    assert_eq!(provider.walk().recognizes(path), Recognition::Reads);
    Ok(())
}

```
