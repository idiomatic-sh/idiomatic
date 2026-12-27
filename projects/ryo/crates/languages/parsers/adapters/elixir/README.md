# idiomatic-sh-ryo-parser-elixir

Standalone, zero-Ryo-kernel-dependency pure-Rust strictly iterative O(1)-call-stack flat preorder Elixir parser implementing [`idiomatic-sh-ryo-parser`](../../interface/README.md).

## Architecture & Guarantees

- **Zero Ryo kernel/engine dependencies**: depends solely on `idiomatic-sh-ryo-parser` (`ryo_parser`) with pure Rust `std`/`core` — ready for standalone adoption outside Ryo.
- **16-byte flat preorder AST nodes**: emits a contiguous `FlatTree<'_, ElixirNodeKind, ElixirField>` whose `FlatNode<ElixirNodeKind, ElixirField>` elements occupy exactly 16 bytes with precomputed O(1) `first_child`, `next_sibling`, and `SiblingPosition` links, paired with a 1-to-1 `ElixirOperator` side table, pre-lexed `ElixirLexToken` stream, and byte-ordered `ElixirCommentSpan` table.
- **Strictly iterative O(1) call stack**: both the single-pass lexer (supporting arbitrary `#{...}` interpolation nesting inside strings, charlists, heredocs, quoted atoms, and sigils) and the Pratt/block parser run on explicit heap stacks inside reusable `ElixirParserStorage`, verified by `ryo_parser::check_parser_invariants` on a **128 KiB thread stack** at nesting depths **250 and 1,000** across nested lists, tuples, maps, parentheses, pipe chains, `do..end` blocks, and deep unclosed malformed inputs.
- **O(N) precomputed delimiter pairing**: a single linear stack pass matches every `()`, `[]`, `{}`, `<<>>`, `do..end`, `fn..end`, and `#{..}` pair before parsing so stab-clause and `do`-block disambiguation runs without quadratic backtracking.
- **UTF-8 BOM and span integrity**: leading UTF-8 BOMs (`\u{FEFF}`) are skipped transparently while preserving exact full-source byte offsets across all flat nodes, tokens, comments, and syntax diagnostics; every accepted tree passes `ryo_parser::validate_flat_tree` before lending.
- **Bounded worker storage reuse**: `ElixirParserStorage::empty` starts with zero heap allocations, and `ElixirParserStorage::reset_storage` clears and shrinks all flat-node, operator, token, comment, draft, and stack buffers back to fixed retention caps between files.

## Usage Example

```rust
use ryo_parser::{
    NodeIndex, ParserServicePort as _, ParserSessionServicePort as _, ParserSource,
    ParserStorageServicePort as _,
};
use ryo_parser_elixir::{ElixirNodeKind, ElixirParser, ElixirParserSession};

let parser = ElixirParser;
let mut storage = parser.storage();
let source = ParserSource::from("defmodule Demo do\n  def add(a, b), do: a + b\nend\n");

{
    let mut session = ElixirParserSession::from((&parser, &mut storage));
    let parsed = session.parse(source).expect("valid Elixir parses");
    let root = parsed.tree.root().expect("non-empty flat tree");
    assert_eq!(root.kind(), ElixirNodeKind::Source);
    assert_eq!(parsed.tree.get_node(NodeIndex::ROOT), Ok(root));
}

assert!(!storage.tokens().is_empty());
assert_eq!(
    storage.operators().len(),
    usize::from(storage.tree().expect("parsed tree").node_count())
);
storage.reset_storage();
```
