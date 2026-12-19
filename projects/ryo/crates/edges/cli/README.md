# idiomatic-sh-ryo

The `ryo` command lets developers validate RyoQL queries and run them against a repository from a shell. Rust callers can capture the same output and exit status in memory. Replace `CliRunner::new` with `ryo_cli::factory::new` and import `CliRunnerServicePort`. The returned runner accepts repeated commands. Its `cli.runner` timing includes parsing, command execution and output, so adding its child timings would count that work twice.

## Usage example

```rust
use ryo_cli::resources::{CliRunnerServicePort as _, CommandLine};
use ryo_language::author::types::RootPath;
use ryo_query::inbound::use_cases::query::types::QueryWorkers;
use std::process::ExitCode;

let runner = ryo_cli::factory::new(
    RootPath::from(".".to_owned()),
    QueryWorkers::from(1_u32),
    instrumentation::Off,
);
let query = r#"let files = select path from "filesystem.file";
emit files subject "path" key("path");"#;
let args = ["ryo", "query", "validate", "--text", query];
let (status, output) =
    runner.run_captured(CommandLine(args.into_iter().map(Into::into).collect()));

assert_eq!(status, ExitCode::SUCCESS);
assert!(!output.is_empty());
```
