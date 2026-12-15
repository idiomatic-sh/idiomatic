# idiomatic-sh-ryo-query

This workflow selects repository files, runs RyoQL queries and returns findings or table rows.

## Usage example

Import `QueryFactoryServicePort` from `ryo_query::inbound::use_cases::query::interface` for the construction methods. The factory owns its inputs and returns a private implementation. Callers no longer name `factory::Query`.

For findings, use `PipelineEnv` and `PipelineParts` from `inbound::use_cases::query::types` in place of `QueryEnv` and `QueryPorts`. Supply the recorder in `PipelineParts::instruments` and call `factory::new(parts).bind_findings()`. For tables, import `RowsEnv` and `RowsPorts` from `inbound::use_cases::rows::types` and call `factory::new((ports, kit)).bind_rows()`. Both replace the earlier `bind_pipeline()` chains.

To supply a pipeline directly, use `factory::new((pipeline, kit)).query()` or `factory::new((pipeline, memory, headings, kit)).rows()`. The same use cases run with either selection.

```rust
use ryo_query::inbound::use_cases::query::interface::QueryFactoryServicePort as _;
use ryo_engine::cross_file::interface::RuleBudgetServicePort as _;
use ryo_engine::BudgetCheck;
use ryo_language::FilePath;
use ryo_operators::RuleOrdinal;
use ryo_query::outbound::memory::factory::sysinfo;
use ryo_query::{MemoryBudget, MemoryOutboundPort as _};
use ryo_query::outbound::path_globs::factory::globset;
use ryo_query::{Glob, GlobPathOrdinal, GlobSchema, PathGlobsOutboundPort, SortedPaths};

let memory = sysinfo(MemoryBudget::Unbounded, instrumentation::Off);
let limit = memory.budget().unwrap();
let guard = ryo_query::factory::new((memory, limit, instrumentation::Off)).budget();
assert_eq!(guard.check(RuleOrdinal::from(0_u32)), Ok(BudgetCheck::Fits));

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
