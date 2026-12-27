# idiomatic-sh-ryo-parser-json

Standalone, zero-Ryo-kernel-dependency pure-Rust strictly iterative O(1)-call-stack flat preorder JSON (RFC 8259) and JSONC parser implementing [`idiomatic-sh-ryo-parser`](../../interface/README.md).

## Architecture & Guarantees

- **Zero Ryo kernel/engine dependencies**: depends solely on `idiomatic-sh-ryo-parser` (`ryo_parser`) with pure Rust `std`/`core` — ready for standalone adoption outside Ryo.
- **16-byte flat preorder AST nodes**: emits a single contiguous `FlatTree<'_, JsonNodeKind, JsonField>` whose `FlatNode<JsonNodeKind, JsonField>` elements occupy exactly 16 bytes with precomputed O(1) `first_child`, `next_sibling`, and `SiblingPosition` links.
- **Zero-copy string escape classification**: distinguishes `JsonNodeKind::String` (verbatim UTF-8 inner slice requiring zero allocation) from `JsonNodeKind::EscapedString` (contains at least one RFC 8259 backslash escape sequence) directly in the 1-byte node kind.
- **Strictly iterative O(1) call stack**: uses an explicit reusable heap container stack inside `JsonParserStorage`, verified by `ryo_parser::check_parser_invariants` on a **128 KiB thread stack** at nesting depths **250 and 1,000** for nested arrays, nested objects, and deep unclosed malformed inputs.
- **Zero mode flags**: exposes two stateless unit-struct parsers — `JsonParser` (strict RFC 8259) and `JsoncParser` (comments, trailing commas, extra whitespace, and empty documents) — specialized at compile time with zero runtime dialect branching.
- **Bounded worker storage reuse**: `JsonParserStorage::reset_storage` clears and shrinks retained flat-node (`RETAIN_NODE_CAP = 65_536`) and container-stack (`RETAIN_STACK_CAP = 1_024`) capacities between files.

## Usage Example

```rust
use ryo_parser::{
    NodeCount, ParserServicePort as _, ParserSessionServicePort as _, ParserSource,
    ParserStorageServicePort as _,
};
use ryo_parser_json::{JsonNodeKind, JsonParser, JsonParserSession};

let mut storage = JsonParser.storage();
let source = ParserSource::from(r#"{"ok": [1, true, null, "hi"]}"#);
{
    let mut session = JsonParserSession::from((&JsonParser, &mut storage));
    let parsed = session.parse(source).expect("valid RFC 8259 JSON");
    assert_eq!(parsed.tree.node_count(), NodeCount::from(9_usize));
    assert_eq!(parsed.tree.root().expect("root").kind(), JsonNodeKind::JsonText);
}
storage.reset_storage();
```
