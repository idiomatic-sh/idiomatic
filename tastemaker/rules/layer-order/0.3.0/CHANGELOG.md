# layer-order 0.3.0

- Rank packages by full relative directory path (`{*from}/Cargo.toml`) instead of only the final directory segment, so multiple crates sharing `interface/` or `adapters/` directory names (such as `crates/languages/interface` and `crates/kernel/table/interface`) are unambiguously ranked and enforced.
