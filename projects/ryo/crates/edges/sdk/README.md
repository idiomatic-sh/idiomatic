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

## Instrumented providers

Create the registration bundle with the recorder you want to observe. The SDK uses that recorder to register providers, build worker dictionaries and trees, and run or validate queries. Clones of the recorder must share its state. Keep a clone if you need to inspect the recorded events.

This example uses the `recording` feature of `idiomatic-instrumentation`.

```rust
use instrumentation::recording::Recorder;
use ryo::query::{LanguageRegistrations, Linter, MemoryBudget, Runner, Validator, WorkerPool, cache, report};

let recorder = Recorder::default();
let languages = LanguageRegistrations::instrumented(recorder.clone());
let pool = WorkerPool::current_thread(recorder.clone());
let validator = Validator::instrumented(languages.clone());
let runner = Runner::instrumented(languages.clone(), pool.clone(), MemoryBudget::Unbounded);
let linter = Linter::instrumented(languages, pool, cache::off(), report::off());
```

To read Rust files, add the Rust provider dependency, make the bundle mutable, and call `languages.register_provider(ryo_rust::register)?` before constructing the entries.

For a custom provider, use `languages.register_walk(name, build, make_walk, make_project)`. The SDK validates the walk's vocabulary and supplies the same dictionary factory to the walk and query workers. Providers with settings can use `register_provider` with a closure that forwards the supplied kit, factory, and registrar to their registration function.

## Changelog

### Unreleased breaking changes

- Select the recorder once with `LanguageRegistrations::instrumented(kit)`. The instrumented constructors for `Linter`, `Runner`, and `Validator` now use the bundle's recorder. Remove the separate kit argument from those calls. A single bundle can no longer mix different instrument types or select a second recorder for execution.
- Pass a linked provider's registration function to `languages.register_provider`. For custom languages, pass constructors for the walk and project engine to `register_walk`. Invalid vocabulary now returns `RegistrationError::FixedNames`.
- Silent applications can continue to use `LanguageRegistrations::default()` with the `new` constructors.
