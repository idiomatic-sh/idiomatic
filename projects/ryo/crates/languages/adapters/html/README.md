# idiomatic-sh-ryo-html

Ryo’s HTML provider parses documents so queries can find anchors, links and other URL references in element attributes. This example runs in the Ryo workspace with its private test dependency `ryo_provider_fixtures`. Applications supply their own services at registration.

## Usage example

```rust
use ryo_language::{Instruments, MeasurementCount, OutcomeName, PointName, TreesServicePort};
use ryo_language::author::concepts::{
    builders, diagnostics, element_reads, files, project_context, source_trees, symbol_table, token_words,
};
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::{ProjectDependencies, SourcePath};
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::Recognition;
use ryo_language::project::types::{TextRoles, BaseRoles};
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
        let builders = builders::factory::new(
            observer, element_reads::factory::new(observer), table(observer),
        );
        TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: provider::cells(observer),
            source: source_trees::factory::new(observer, builders, |_, _, _| {}),
            diagnostics: diagnostics::factory::new(observer, words.clone(), provider::cells(observer)),
            relations: BaseRoles {
                links: ryo_language::author::concepts::targets::factory::new(observer),
                base: ryo_language::author::concepts::targets::factory::new(observer),
            },
        }
    });
    let registrar = registrar::factory::new(token_words::factory::new(table(kit), kit), trees, kit);
    let html = ryo_html::factory::new(
        selected,
        dictionaries,
        provider::cells(kit),
        provider::catalog(kit),
        provider::description(kit),
        &registrar,
    )?;
    fn owns_inputs<T: 'static>(_: &T) {}
    owns_inputs(&html);
    let path = SourcePath::from("docs/index.html");
    assert_eq!(html.as_ref().walk.recognizes(path), Recognition::Reads);
    Ok(())
}
```
