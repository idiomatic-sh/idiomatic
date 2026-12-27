# idiomatic-sh-ryo-parser-haskell

Standalone, zero-Ryo-kernel-dep pure-Rust strictly iterative O(1)-call-stack flat preorder Haskell 2010 + GHC parser (`ryo_parser_haskell`).

## Architecture

`idiomatic-sh-ryo-parser-haskell` depends **only** on `idiomatic-sh-ryo-parser` (`ryo_parser`, pure Rust `std`) and produces validated 16-byte flat preorder AST arrays:

- **16-byte `FlatNode<HaskellNodeKind, HaskellField>`**: compact 1-byte `HaskellNodeKind` (170 Haskell 2010 + GHC productions), 1-byte `HaskellField` (85 structural field roles), `SourceOffset` byte spans, exclusive `subtree_end`, and O(1) `SiblingPosition` links.
- **Strictly iterative O(1)-call-stack execution**: explicit heap-backed continuation frames (`HsParseFrame`), explicit offside-rule/explicit-brace layout stack (`HsLayoutEntry`), bottom-up iterative span propagation, and iterative `FlatTreeBuilder` preorder flattener — verified on dedicated **128 KiB** thread stacks at depths **250** and **1,000** across nested parentheses, lists, tuples, `let..in`, `case..of`, `do`, nested block comments `{- {- ... -} -}`, and deep unclosed malformed inputs.
- **O(N) precomputed delimiter pairing**: a single linear stack pass pairs every `()` / `[]` / `{}` / `(# #)` before parsing so lookahead disambiguation runs in O(1) per balanced group.
- **Haskell 2010 + GHC lexical & syntactic fidelity**:
  - Full Haskell 2010 §10.3 offside layout rule (tab expansion to 8-column stops, implicit & explicit blocks) and UTF-8 BOM + `#!` shebang + CPP directive handling.
  - String gaps (`\ ... \`), GHC 9.10 multiline strings (`"""..."""`), `MagicHash` (`#`/`##`), Unicode operators/identifiers, Template Haskell quotes (`[|...|]`, `[||...||]`), quasiquotes (`[q|...|]`), and nested block comments (`{- {- ... -} -}`) + GHC pragmas (`{-# ... #-}`).
  - Pre-lend `ryo_parser::validate_flat_tree` verification on every accepted parse plus monotonic UTF-8 comment span validation.
- **Stateless `ParserServicePort` with bounded worker reuse**: callers allocate one `HaskellParserStorage` per worker thread, bind `HaskellParserSession::from((&HaskellParser, &mut storage))`, and reuse bounded scratch buffers across files.

## Usage Example

```rust
use ryo_parser::{
    NodeIndex, ParserServicePort as _, ParserSessionServicePort as _, ParserSource,
    ParserStorageServicePort as _,
};
use ryo_parser_haskell::{HaskellNodeKind, HaskellParser, HaskellParserSession};

let parser = HaskellParser;
let mut storage = parser.storage();
let source = ParserSource::from("module Demo where\n\nadd :: Int -> Int -> Int\nadd a b = a + b\n");

{
    let mut session = HaskellParserSession::from((&parser, &mut storage));
    let parsed = session.parse(source).expect("valid Haskell parses");
    let root = parsed.tree.root().expect("non-empty flat tree");
    assert_eq!(root.kind(), HaskellNodeKind::Haskell);
    assert_eq!(parsed.tree.get_node(NodeIndex::ROOT), Ok(root));
}

assert!(!storage.tokens().is_empty());
storage.reset_storage();
```
