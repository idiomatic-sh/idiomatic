# idiomatic-sh-ryo-query

This workflow runs RyoQL query batches and tabular row projections over repository corpora with warm findings caching, `.ryopack` rule caching, memory-budget checks, and session reporting.

## Usage example

```rust
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, MaxRows, QueryConfig, RunReport, RunRequest, SessionReportOutput,
};
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use std::path::PathBuf;

fn run_rows_preview(
    query_workflow: &impl QueryUseCase,
    root: PathBuf,
    queries: Vec<RyoQlQuery>,
) -> Result<(RunReport, SessionReportOutput), QueryError> {
    let report = query_workflow.rows(RunRequest {
        root,
        queries,
        limit: MaxRows::default(),
    })?;
    Ok((report, query_workflow.session_report()))
}

let _default_config = QueryConfig::default();
let _run_batch: fn(&BatchQueryRequest) = |_req| {};
```
