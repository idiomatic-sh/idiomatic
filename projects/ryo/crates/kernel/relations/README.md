# idiomatic-sh-ryo-relations

Ryo’s relation catalog defines the columns, encodings and scope of built-in facts. The planner uses the scope to decide which facts it can query within one file and which require the whole project.

## Usage example

```rust
use ryo_relations::{
    CatalogService,
    catalog::interface::{Catalog, RelationsItem},
    catalog::types::{Function, Relation, RowScope},
    terms::interface::Terms,
    terms::types::WordBlock,
};

assert_eq!(CatalogService.scope_of(Function::relation()), RowScope::File);
assert_eq!(
    CatalogService.scope_of(Relation::PackageDependency),
    RowScope::Project
);

let terms = ryo_relations::factory::new(instrumentation::Off);
let declarations = terms.words_of(WordBlock::Declaration);
assert_eq!(declarations.first().copied(), Some("function".into()));
```
