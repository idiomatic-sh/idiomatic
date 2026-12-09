# provider-package 0.1.2

- Set `closed = false` so `provider-package` composes cleanly beside `idiomatic.ryo/language` without rejecting language-owned files (`src/domain/*`, `src/outbound/*`, `tests/*`).
- Remove the duplicate `idiomatic.arch/collection-members@0.2.0` placement with hardcoded `item-trait = []`, which conflicted with the workspace placement declaring external `item-trait` mappings for language collections (`relations`, `manifests`, `links`).
