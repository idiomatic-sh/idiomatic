# idiomatic-sh-ryo-provider-fixtures

Provider tests and benchmarks use this development dependency to assemble Ryo host services with their selected recorder. The collector keeps emitted rows and partial reports separate from the expected answers owned by each provider.

## Usage example

```rust
use instrumentation::Off;
use ryo_provider_fixtures::collect;

let observed = collect(Off);
assert!(observed.rows().is_empty());
assert!(observed.partials().is_empty());
```
