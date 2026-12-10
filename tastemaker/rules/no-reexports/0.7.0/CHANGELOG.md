# no-reexports 0.7.0

Replace the manual `signed-forwarders` allowlist with structural upward concept barrel forwarding: domain concept role files (`src/<c>/{types,interface,service,errors,schema}.rs`) may forward unrenamed, non-wildcard items from their own `concepts/`, `collections/`, sibling `errors`, local `schema.rs` `macro_rules!`, or a same-crate non-public (`mod` / `pub(crate) mod`) concept's `types`/`errors` module, while continuing to forbid cross-crate, cross-concept public-module, service, adapter, renamed, wildcard, and mixed re-exports.

# no-reexports 0.6.1

Each signed canonical vocabulary import names its original private definition. Reject mixed groups, aliases and wildcard exports.
