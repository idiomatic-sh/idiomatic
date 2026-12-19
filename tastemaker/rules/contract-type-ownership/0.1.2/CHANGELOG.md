## 0.1.2

Allow edge resource contracts (`resources.rs` and `resources/**`) to expose the SDK's own shared edge vocabulary at `crate::domain::<concept>::{types,errors}`, while continuing to reject non-`{types,errors}` domain paths in resources and all `domain` paths everywhere outside `resources.rs`/`resources/**`.

## 0.1.1

Expose construction through src/factory.rs and keep implementation choices at the edge.

# contract-type-ownership 0.1.0

Check public contracts for paths into local implementation modules. Follow explicit imports and
same-file type aliases in signatures, bounds, fields and error payloads. Allow private conversions.
Check inherent methods of public owners. Keep collections, fixtures and cases internal, including
provider inbound contracts and edge-specific dispatch, outcome and output details where private.
