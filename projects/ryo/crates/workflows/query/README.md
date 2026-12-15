# idiomatic-sh-ryo-query

This workflow selects repository files, runs RyoQL queries over them and turns engine results into findings or table rows. It gives callers a shared way to filter paths and limit the rows they keep.

## Usage example

```rust
use ryo_language::FilePath;
use ryo_query::outbound::path_globs::factory::globset;
use ryo_query::{Glob, GlobPathOrdinal, GlobSchema, PathGlobsOutboundPort, SortedPaths};

let paths = SortedPaths::from(vec![
    FilePath::from("README.md".to_owned()),
    FilePath::from("src/lib.rs".to_owned()),
]);
let filters = globset(instrumentation::Off);
let pattern = Glob::try_from(GlobSchema("src/*.rs".to_owned())).unwrap();
let include = filters.compile(&[pattern]).unwrap();
let exclude = filters.compile(&[]).unwrap();
let mut selected = Vec::new();
filters.select(&paths, &[&include], &exclude, &mut selected);

assert_eq!(selected, vec![GlobPathOrdinal(1)]);
```
