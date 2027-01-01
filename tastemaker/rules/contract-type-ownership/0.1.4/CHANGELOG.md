# contract-type-ownership 0.1.4

- Recognize the 2-zone SDK layout (`src/public.rs`, `src/public/**`): block `internal` references from public contracts and allow shared SDK `crate::domain::<concept>::{types,errors}` vocabulary from `src/public/**`.

# contract-type-ownership 0.1.3

- Inspect public trait implementations (`impl Trait for PublicType`, including borrowed receivers like `for &PublicType`, and `impl PublicTrait for ForeignOrGeneric`) and their associated items (`type`, `fn`, `const`), catching `impl From/TryFrom/AsRef/AsMut/Extend<InternalOrPrivate> for PublicType` while ignoring sealed/private trait implementations and private owners.
- Report same-file non-`pub` nominal types and traits (`struct`, `enum`, `union`, `trait`) referenced anywhere in a public contract signature or public trait implementation, while continuing to allow private storage fields on opaque public structs.

# contract-type-ownership 0.1.2

- Allow SDK resource modules (`src/resources.rs` and `src/resources/**`) to reference and reexport the SDK's own shared `crate::domain::<concept>::{types,errors}` edge vocabulary while continuing to reject other `crate::domain::*` paths in SDK resources and all `crate::domain::*` paths in non-resource contracts (such as `nu-hex` inbound use cases).

# contract-type-ownership 0.1.1

- Keep `domain`, `application`, `outbound`, `service`, `use_case`, `concepts`, `adapters`, `collections`, `fixtures`, `cases`, provider `inbound`, and edge `edge`/`outcome`/`output` out of public contract signatures, fields, variants, aliases, and reexports.

# contract-type-ownership 0.1.0

- Initial release.
