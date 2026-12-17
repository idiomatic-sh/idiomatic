# idiomatic-sh-ryo-rust

Ryo’s Rust provider reads source files and Cargo manifests so queries can examine Rust syntax alongside package dependencies and build targets. This example runs in the Ryo workspace with its private test dependency `ryo_provider_fixtures`. Applications supply their own services at registration.

## Usage example

```rust
use ryo_language::{Instruments, MeasurementCount, OutcomeName, PointName, TreesServicePort};
use ryo_language::author::concepts::{
    builders, decoded, element_reads, expansion_marks, files, keys, names, project_context, shapes, symbol_table, token_words,
};
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::{ProjectDependencies, SourcePath};
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::Recognition;
use ryo_language::project::types::{TextRoles, ExpansionRoles};
use ryo_language::walk::concepts::registrar;
use ryo_provider_fixtures as provider;

#[derive(Clone, Copy)]
struct Quiet;

impl Instruments for Quiet {
    type Start = ();
    fn enter(&self, _: PointName) {}
    fn leave(&self, _: (), _: &[MeasurementCount]) {}
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

fn main() -> Result<(), FixedNamesError> {
    let kit = Quiet;
    let project = || ProjectDependencies {
        files: files::factory::new(kit),
        context: project_context::factory::new(kit),
    };
    let dictionaries = provider::dictionaries(kit);
    let trees = provider::trees(kit);
    let words = dictionaries.clone();
    let lookup = trees.lookup().clone();
    let table = |kit| symbol_table::factory::new(provider::terms(kit), kit);
    let selected = ryo_language::factory::new(kit, project, move |observer: Quiet| {
        let elements = element_reads::factory::new(observer);
        let symbols = table(observer);
        let keys = keys::factory::new(observer);
        TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: provider::cells(observer),
            source: (),
            diagnostics: (),
            relations: ExpansionRoles {
                names: names::factory::new(symbols.clone(), observer),
                builders: builders::factory::new(observer, elements.clone(), symbols.clone()),
                expansion_marks: expansion_marks::factory::new(observer, elements.clone()),
                shapes: shapes::factory::new(observer, keys.clone()),
                decoded: decoded::factory::new(observer),
                index: keys,
                elements,
                symbols,
            },
        }
    });
    let registrar = registrar::factory::new(token_words::factory::new(table(kit), kit), trees, kit);
    let rust = ryo_rust::factory::new(
        selected,
        dictionaries,
        provider::cells(kit),
        provider::catalog(kit),
        provider::description(kit),
        &registrar,
    )?;
    fn owns_inputs<T: 'static>(_: &T) {}
    owns_inputs(&rust);
    let path = SourcePath::from("src/lib.rs");
    assert_eq!(rust.as_ref().walk.recognizes(path), Recognition::Reads);
    Ok(())
}
```
