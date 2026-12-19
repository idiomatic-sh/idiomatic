# idiomatic-sh-ryo-programs

This crate prepares compatible rules together and binds them to each language. Workers inherit the same symbol dictionary so they can interpret values in shared plans consistently.

## Usage example

```rust
use instrumentation::Instruments;
use ryo_programs::load::concepts::assembly::interface::AssemblyServicePort;
use ryo_programs::load::concepts::catalog_parse::interface::CatalogParseServicePort;
use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::selection::interface::SelectionServicePort;

fn loader(
    parse: impl CatalogParseServicePort,
    assembly: impl AssemblyServicePort,
    kit: impl Instruments,
) -> impl LoadServicePort {
    ryo_programs::factory::new(kit.clone(), move || {
        ryo_programs::load::factory::new(parse, assembly, kit)
    })
    .loader()
}
```
