# domain 0.2.0

Place each domain concept directly under `src/`. A concept uses the roles it
needs. Schema definitions and scalar conversions live beside their respective
proofs. Only declared collections may contain named entries.

Keep named data and transparent representation conversions in `types.rs`.
Domain operations are module functions or trait methods, including operations
implemented in `service.rs` and `schema.rs`.

Declare domain traits in `interface.rs`. This release drops
`env-beside-struct`, whose earlier convention placed an environment trait
beside its service implementation. Service modules can implement traits
declared in an interface or supplied by another crate.
