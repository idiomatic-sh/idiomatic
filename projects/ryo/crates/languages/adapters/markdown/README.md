# idiomatic-sh-ryo-markdown

Ryo’s Markdown provider parses CommonMark and GitHub extensions so queries can distinguish code and HTML comments from prose.

## Usage example

```rust
// This example uses development fixtures. Production callers select their storage and catalog.
use ryo_language::{Instruments, MeasurementCount, OutcomeName, PointName, TreesServicePort};
use ryo_language::author::concepts::{
    builders, diagnostics, element_reads, files, project_context, source_trees, symbol_table, token_words,
};
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::{ProjectDependencies, SourcePath};
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::Recognition;
use ryo_language::project::types::TextRoles;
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
    let project = move || ProjectDependencies {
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
            relations: ryo_language::author::concepts::targets::factory::new(observer),
        }
    });
    let registrar = registrar::factory::new(token_words::factory::new(table(kit), kit), trees, kit);
    let markdown = ryo_markdown::factory::new(
        selected,
        dictionaries,
        provider::cells(kit),
        provider::catalog(kit),
        provider::description(kit),
        &registrar,
    )?;
    let path = SourcePath::from("docs/guide.md");
    assert_eq!(markdown.as_ref().walk.recognizes(path), Recognition::Reads);
    Ok(())
}
```
