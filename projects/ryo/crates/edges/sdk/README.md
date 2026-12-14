# idiomatic-sh-ryo-sdk

The Ryo Rust SDK lets applications validate queries, collect findings and retrieve rows. It connects the registered language providers to the query engine so callers can work directly with Rust values.

## Usage example

```rust
use ryo::query::{LanguageRegistrations, QueryText, RyoQlQuery, ValidateRequest, Validator};

let validator = Validator::new(LanguageRegistrations::default());
let source = r#"let files = select path from "filesystem.file";
emit files subject "path" key("path");"#;
let request = ValidateRequest {
    text: RyoQlQuery::try_from(QueryText::from(source.to_owned())).unwrap(),
    hosted: vec![],
    observations: vec![],
    named: vec![],
};

let report = validator.validate(request).unwrap();
assert_eq!(report.relations.len(), 1);
assert_eq!(report.relations[0].as_ref(), "filesystem.file");
```

Constructors infer each handle’s implementation from the supplied dependencies. To pass a handle to a function, use `&Linter<impl LintBatch>`, `&Runner<impl RunQueries>` or `&Validator<impl ValidateQuery>`. All six names are available in `ryo::query`.
