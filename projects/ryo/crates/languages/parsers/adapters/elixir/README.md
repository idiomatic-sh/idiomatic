# idiomatic-sh-ryo-parser-elixir

Standalone, zero-Ryo-kernel-dependency pure-Rust strictly iterative O(1)-call-stack flat preorder Elixir parser implementing [`idiomatic-sh-ryo-parser`](../../interface/README.md).

## Architecture & Guarantees

- **Zero Ryo kernel/engine dependencies**: depends solely on `idiomatic-sh-ryo-parser` (`ryo_parser`) with pure Rust `std`/`core` — ready for standalone adoption outside Ryo.
- **16-byte flat preorder AST nodes**: emits a contiguous `FlatTree<'_, NodeKind, Field>` whose `FlatNode<NodeKind, Field>` elements occupy exactly 16 bytes with precomputed O(1) `first_child`, `next_sibling`, and `SiblingPosition` links, paired with a 1-to-1 `Operator` side table, pre-lexed `LexToken` stream, and byte-ordered `CommentSpan` table.
- **Strictly iterative O(1) call stack**: both the single-pass lexer (supporting arbitrary `#{...}` interpolation nesting inside strings, charlists, heredocs, quoted atoms, and sigils) and the Pratt/block parser run on explicit heap stacks inside reusable `Storage`, verified by `ryo_parser::check_parser_invariants` on a **128 KiB thread stack** at nesting depths **250 and 1,000** across nested lists, tuples, maps, parentheses, pipe chains, `do..end` blocks, and deep unclosed malformed inputs.
- **O(N) precomputed delimiter pairing**: a single linear stack pass matches every `()`, `[]`, `{}`, `<<>>`, `do..end`, `fn..end`, and `#{..}` pair before parsing so stab-clause and `do`-block disambiguation runs without quadratic backtracking.
- **UTF-8 BOM and span integrity**: leading UTF-8 BOMs (`\u{FEFF}`) are skipped transparently while preserving exact full-source byte offsets across all flat nodes, tokens, comments, and syntax diagnostics; callers validate accepted trees and comment spans via `FlatTreeValidatorServicePort` (`FlatTreeValidatorService` in Ryo or `ReferenceFlatTreeValidator` in tests) before walking.
- **Bounded worker storage reuse**: `Storage::empty` starts with zero heap allocations, and `Storage::reset_storage` clears and shrinks all flat-node, operator, token, comment, draft, and stack buffers back to fixed retention caps between files.

## Usage Example

```rust
use ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort as _;
use ryo_parser::flat_tree_validator::interface_test::ReferenceFlatTreeValidator;
use ryo_parser::tree::schema::NODE_INDEX_ROOT;
use ryo_parser::tree::types::{ParserSource, SourceSpan};
use ryo_parser_elixir::{NodeKind, Storage};

let mut storage = Storage::empty();
let source = ParserSource::from("defmodule Demo do\n  def add(a, b), do: a + b\nend\n");
{
    let parsed = storage.parse(source).expect("valid Elixir parses");
    ReferenceFlatTreeValidator
        .validate_flat_tree(parsed.tree, source)
        .expect("flat tree invariants hold");
    let root = parsed.tree.nodes[usize::try_from(u32::from(NODE_INDEX_ROOT)).expect("root")];
    assert_eq!(root.kind, NodeKind::Source);
}
ReferenceFlatTreeValidator
    .validate_monotonic_spans(
        source,
        storage.comment_spans().iter().map(|c| SourceSpan {
            start: c.start,
            end: c.end,
        }),
    )
    .expect("comment spans are monotonic");

assert!(!storage.tokens().is_empty());
assert_eq!(
    storage.operators().len(),
    storage.tree().expect("parsed tree").nodes.len()
);
storage.reset_storage();
```
