# idiomatic-sh-ryo-typescript

Ryo’s TypeScript provider streams grammar events for TypeScript and JavaScript files, including JSX and TSX. It resolves binding, control-flow and regular-expression facts only for surviving matches. This workspace example uses the private development dependency `ryo_provider_fixtures`. Applications select the services at registration.

## Usage example

```rust
use ryo_language::{Instruments, MeasurementCount, OutcomeName, PointName, TreesServicePort};
use ryo_language::author::concepts::{
    builders, decoded, flow, keys, diagnostics, element_reads, files, project_context, source_trees, symbol_table, token_words,
};
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::{ProjectDependencies, SourcePath};
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::{FillDemand, Recognition};
use ryo_language::Relation;
use ryo_language::project::types::{FlowRoles, TextRoles};
use ryo_language::walk::concepts::registrar;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::walk::concepts::syntax_stream::interface::SyntaxStreamServicePort;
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
        let build = || builders::factory::new(
            observer, element_reads::factory::new(observer), table(observer),
        );
        TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: provider::cells(observer),
            source: source_trees::factory::new(observer, build(), |_, _, _| {}),
            diagnostics: diagnostics::factory::new(observer, words.clone(), provider::cells(observer)),
            relations: FlowRoles {
                keys: keys::factory::new(observer),
                flow_source: source_trees::factory::new(observer, build(), |_, _, _| {}),
                decoded: decoded::factory::new(observer),
                flow_words: flow::factory::new(observer),
                terms: provider::terms(observer),
            },
        }
    });
    let registrar = registrar::factory::new(token_words::factory::new(table(kit), kit), trees, kit);
    let typescript = ryo_typescript::factory::new(
        selected,
        dictionaries,
        provider::cells(kit),
        provider::catalog(kit),
        provider::description(kit),
        &registrar,
    )?;
    // Project inputs are borrowed only until registration finishes.
    fn owns_inputs<T: 'static>(_: &T) {}
    owns_inputs(&typescript);
    let path = SourcePath::from("src/App.tsx");
    assert_eq!(typescript.as_ref().walk.recognizes(path), Recognition::Reads);
    let walk = typescript.as_ref().walk.as_ref();
    let worker = walk.try_worker().expect("registered grammar");
    assert!(worker.contextual().contains(&ryo_language::SyntaxProperty::BindingId));
    assert_eq!(walk.fill_demand(Relation::Function), FillDemand::Unwanted);
    assert_eq!(walk.fill_demand(Relation::FlowEdge), FillDemand::Wanted);
    Ok(())
}
```
