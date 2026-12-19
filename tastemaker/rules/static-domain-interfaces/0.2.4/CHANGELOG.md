## 0.2.4

Remove hardcoded Ryo seam exemptions so every `dyn` domain trait is rejected; genuine heterogeneous crossings belong at edge or adapter composition boundaries outside domain crates rather than behind suppressions.

## 0.2.3

Resolve package identities from manifests and preserve dependency checks across aliases.

## 0.2.2

- Rewrite SELECT snake()/concat() into tm 0.1.4-compatible WHERE comparisons.

# static-domain-interfaces 0.2.1

- Recognize the 5-ring language contract and adapter paths (`**/languages/interface/src/**` and `**/languages/adapters/*/src/**`) alongside the legacy `idiomatic-sh-ryo-language` paths for borrowed `TableFill` (`&mut dyn TableFill` and `&mut [&mut dyn TableFill]`), `RowWriter`, and `ManifestReader::read` (`&mut dyn Rows`) crossings.
- Scope the heterogeneous plugin-boundary trait exemptions (`WalkEngine`, `ProjectEngine`, `NumberedReader`, `FactSource`, `FileProject`, `IdentifierTest`) strictly to `**/languages/interface/src/**` and `**/languages/adapters/*/src/**` so no other domain crate may erase them behind `dyn`.
