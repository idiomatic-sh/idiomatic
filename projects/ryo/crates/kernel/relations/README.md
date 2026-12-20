# idiomatic-sh-ryo-relations

Ryo’s relation catalog defines the columns, encodings and scope of built-in facts. The planner uses the scope to decide which facts it can query within one file and which require the whole project.

## Usage example

```rust
use instrumentation::Off;
use ryo_relations::{
    terms::collections::vocabularies,
    catalog::interface::CatalogServicePort,
    catalog::{schema::Function, types::{Relation, RowScope}},
    cells::interface::RelationsItem,
    terms::interface::TermsServicePort,
    terms::types::WordBlock,
};

let description = ryo_relations::description::factory::new(Off);
let terms = ryo_relations::terms::factory::new(
    Off,
    vocabularies::declaration_kind::factory::new(Off),
    vocabularies::parameter_kind::factory::new(Off),
    vocabularies::value_kind::factory::new(Off),
    vocabularies::mapping_kind::factory::new(Off),
    vocabularies::dependency_kind::factory::new(Off),
    vocabularies::dependency_origin::factory::new(Off),
);
let cells = ryo_relations::cells::factory::new(Off);
let writer = ryo_relations::row_writer::factory::new(Off);
let form = ryo_relations::form::factory::new(cells.clone(), writer.clone(), Off);
let catalog = ryo_relations::factory::new(description, terms, cells, writer, form, Off);
assert_eq!(catalog.scope_of(Function::RELATION), RowScope::File);
assert_eq!(
    catalog.scope_of(Relation::PackageDependency),
    RowScope::Project
);

let terms = catalog.terms();
let declarations = terms.words_of(WordBlock::Declaration);
assert_eq!(declarations.0.first().copied(), Some("function".into()));
```
