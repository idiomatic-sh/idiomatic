## 0.2.1

Place the BDD runner imports in the file header and keep feature and background counts distinct.

# provider-package 0.2.0

Remove the four unused Cargo-mirror parameters (`package`, `library`, `binary`, `distribution`). All remaining parameters (`product`, `folder`, `crate`) auto-derive from workspace/directory context so provider packages require zero manual params.

# provider-package 0.1.2

Stay open (`closed = false`) so language-owned domain/outbound/test files compose cleanly beside `idiomatic.ryo/language`.
