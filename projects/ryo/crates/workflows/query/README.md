# idiomatic-sh-ryo-query

This workflow selects repository files, runs RyoQL queries and returns findings or table rows. When upgrading, replace the `Port` suffix on the nine outbound traits with `OutboundPort` in imports, bounds and implementations. For example, `PathGlobsPort` becomes `PathGlobsOutboundPort`. The old names have no aliases. Use `ryo_query::factory::new(parts).bind_findings()` for findings or `ryo_query::factory::new((ports, kit)).bind_rows()` for tables. To supply your own `PipelineServicePort`, call `ryo_query::factory::new((pipeline, kit)).query()` or `ryo_query::factory::new((pipeline, memory, headings, kit)).rows()`. To select the row and file policies directly, build the pipeline with `ryo_query::factory::new((parts, row_keeping, unclaimed_policy)).pipeline()`. Replace `ResidentBudget::new` with `ryo_query::factory::new((memory, limit, instruments)).budget()` and `SchedulerCrossFileSpread::new` with `ryo_query::factory::new((scheduler, instruments)).spread()`.

## Usage example

```rust
use ryo_query::inbound::use_cases::query::interface::QueryFactoryServicePort as _;
use ryo_engine::{BudgetCheck, RuleBudget as _};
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
