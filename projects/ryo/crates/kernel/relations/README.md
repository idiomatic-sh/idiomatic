# idiomatic-sh-ryo-relations

Ryo’s relation catalog defines the columns, encodings and scope of built-in facts. The planner uses the scope to decide which facts it can query within one file and which require the whole project.

## Usage example

```rust
use ryo_relations::{
    catalog::interface::CatalogServicePort,
    catalog::{schema::Function, types::{Relation, RowScope}},
    cells::interface::RelationsItem,
    terms::interface::TermsServicePort,
    terms::types::WordBlock,
};

let catalog = ryo_relations::factory::new(instrumentation::Off);
assert_eq!(catalog.scope_of(Function::RELATION), RowScope::File);
assert_eq!(
    catalog.scope_of(Relation::PackageDependency),
    RowScope::Project
);

let terms = catalog.terms();
let declarations = terms.words_of(WordBlock::Declaration);
assert_eq!(declarations.first().copied(), Some("function".into()));
```
