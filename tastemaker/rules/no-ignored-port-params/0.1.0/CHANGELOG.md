# no-ignored-port-params 0.1.0

The first release. Reports `_`-prefixed (`_param`, `mut _param`) and wildcard (`_`) parameters in production `impl <Trait> for <Type>` methods where `<Trait>` is a workspace interface trait declared in `**/interface.rs`. External/standard traits, inherent methods, and test/fixture/bench files are untouched. Placed on production Rust code by `idiomatic-rust`.
