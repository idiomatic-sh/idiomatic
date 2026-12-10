# idiomatic-sh-ryo-sdk

Public Rust SDK composing Ryo query execution, tabular runs, and query validation.

## Usage

Register languages, construct a `Linter` with a worker pool and cache, and run or validate RyoQL queries.

```rust
use ryo::query::{
    InstrumentsOff, LanguageRegistrations, Linter, QueryText, RyoQlQuery, ValidateRequest,
    Validator, WorkerPool, cache,
};

let languages = LanguageRegistrations::default();
let pool = WorkerPool::current_thread(InstrumentsOff);
let linter = Linter::new(languages.clone(), pool, cache::off());
assert!(linter.lint(Vec::new()).is_empty());

let query = RyoQlQuery::try_from(QueryText::from(String::from(
    "let files = select path from \"filesystem.file\";\nemit files subject \"path\" key(\"path\");",
)))
.expect("valid RyoQL");
let validator = Validator::new(languages);
let report = validator
    .validate(ValidateRequest {
        text: query,
        hosted: Vec::new(),
        observations: Vec::new(),
        named: Vec::new(),
    })
    .expect("query validates");
assert!(u64::from(report.steps) >= 1);
```
