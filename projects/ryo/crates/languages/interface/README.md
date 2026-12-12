# idiomatic-sh-ryo-language

Language contract, author helper library, numbered walk engine, and manifest project engine for Ryo.

## Domains

### author

Per-file element tables, symbol tables, decoded values, flow, keys, names, notes, shapes, targets, and tree helpers for language authors.

`Keys::intern_key` now returns `InternedKey`. A failed reservation has no valid representative. On `InternedKey::Refused` or `KeyWordPush::IndexPartial`, withhold all classes from the file, report the incomplete relation, and call `clear_keys` before reusing the index.

### connection

Language connections, vocabularies, filler writers, project rows, measuring points, and the linked `LanguagePort`.

### project

Manifest project use-case contract, `reads!` macro, and linked project engine.

### walk

Single-parse file walk use-case contract, `fills!` macros, and numbered walk engine.
