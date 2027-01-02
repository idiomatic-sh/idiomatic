# idiomatic-sh-ryo-parser-haskell

Standalone, zero-Ryo-kernel-dep pure-Rust strictly iterative O(1)-call-stack flat preorder Haskell 2010 + GHC parser (`ryo_parser_haskell`).

## Architecture

`idiomatic-sh-ryo-parser-haskell` depends **only** on `idiomatic-sh-ryo-parser` (`ryo_parser`, pure Rust `std`) and produces validated 16-byte flat preorder AST arrays:

- **16-byte `FlatNode<NodeKind, Field>`**: compact 1-byte `NodeKind` (170 Haskell 2010 + GHC productions), 1-byte `Field` (85 structural field roles), `SourceOffset` byte spans, exclusive `subtree_end`, and O(1) `SiblingPosition` links.
- **Strictly iterative O(1)-call-stack execution**: explicit heap-backed continuation frames (`HsParseFrame`), explicit offside-rule/explicit-brace layout stack (`HsLayoutEntry`), bottom-up iterative span propagation, and iterative `FlatTreeBuilder` preorder flattener — verified on dedicated **128 KiB** thread stacks at depths **250** and **1,000** across nested parentheses, lists, tuples, `let..in`, `case..of`, `do`, nested block comments `{- {- ... -} -}`, and deep unclosed malformed inputs.
- **O(N) precomputed delimiter pairing**: a single linear stack pass pairs every `()` / `[]` / `{}` / `(# #)` before parsing so lookahead disambiguation runs in O(1) per balanced group.
- **Haskell 2010 + GHC lexical & syntactic fidelity**:
  - Full Haskell 2010 §10.3 offside layout rule (tab expansion to 8-column stops, implicit & explicit blocks) and UTF-8 BOM + `#!` shebang + CPP directive handling.
  - String gaps (`\ ... \`), GHC 9.10 multiline strings (`"""..."""`), `MagicHash` (`#`/`##`), Unicode operators/identifiers, Template Haskell quotes (`[|...|]`, `[||...||]`), quasiquotes (`[q|...|]`), and nested block comments (`{- {- ... -} -}`) + GHC pragmas (`{-# ... #-}`).
  - Flat-tree and monotonic UTF-8 comment-span invariants verified via `FlatTreeValidatorServicePort` (`FlatTreeValidatorService` in Ryo or `ReferenceFlatTreeValidator` in tests) before walking.
- **Bounded worker storage reuse**: callers allocate one `Storage` per worker thread, call `Storage::parse`, validate via `FlatTreeValidatorServicePort`, and reuse bounded scratch buffers across files.

## Usage Example

```rust
use ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort as _;
use ryo_parser::flat_tree_validator::interface_test::ReferenceFlatTreeValidator;
use ryo_parser::tree::schema::NODE_INDEX_ROOT;
use ryo_parser::tree::types::{ParserSource, SourceSpan};
use ryo_parser_haskell::{NodeKind, Storage};

let mut storage = Storage::empty();
let source = ParserSource::from("module Demo where\n\nadd :: Int -> Int -> Int\nadd a b = a + b\n");
{
    let parsed = storage.parse(source).expect("valid Haskell parses");
    ReferenceFlatTreeValidator
        .validate_flat_tree(parsed.tree, source)
        .expect("flat tree invariants hold");
    let root = parsed.tree.nodes[usize::try_from(u32::from(NODE_INDEX_ROOT)).expect("root")];
    assert_eq!(root.kind, NodeKind::Haskell);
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
storage.reset_storage();
```
