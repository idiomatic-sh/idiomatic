# idiomatic-sh-ryo-parser-go

Standalone, zero-Ryo-kernel-dep pure-Rust strictly iterative O(1)-call-stack flat preorder Go 1.24 parser (`ryo_parser_go`).

## Architecture

`idiomatic-sh-ryo-parser-go` depends **only** on `idiomatic-sh-ryo-parser` (`ryo_parser`, pure Rust `std`) and produces validated 16-byte flat preorder AST arrays:

- **16-byte `FlatNode<GoNodeKind, GoField>`**: compact 1-byte `GoNodeKind` (106 Go productions matching `tree-sitter-go 0.25.0`), 1-byte `GoField` (36 structural field roles), `SourceOffset` byte spans, exclusive `subtree_end`, and O(1) `SiblingPosition` links.
- **Strictly iterative O(1)-call-stack execution**: explicit heap-backed continuation frames (`GoParseFrame`), value stack, and iterative `FlatTreeBuilder` preorder flattener — verified on dedicated **128 KiB** thread stacks at depths **250** and **1,000** across nested parentheses, brackets, blocks, composite literals, and deep unclosed malformed inputs.
- **O(N) precomputed delimiter pairing**: a single linear stack pass pairs every `()` / `[]` / `{}` before parsing so lookahead disambiguation (type switches, generic type parameters/arguments, conversions, indexed calls) runs in O(1) per balanced group.
- **Strict Go 1.24 lexical & syntactic fidelity**:
  - Exact automatic semicolon insertion (ASI) and UTF-8 BOM support preserving exact full-source byte offsets.
  - Exact Unicode General Category `L` (letter) and `Nd` (decimal digit) identifier tables.
  - Strict `SourceFile` phase enforcement (`PackageClause ";" { ImportDecl ";" } { TopLevelDecl ";" }`).
  - Exact index-call vs generic type-argument disambiguation (`fs[i]()` vs `f[int, string](x)`).
  - Pre-lend `ryo_parser::validate_flat_tree` verification on every accepted parse.
  - SWAR-accelerated lazy Go line (`//`) and block (`/*...*/`) comment scanner (`scan_comments` / `collect_comments_into`).
- **Stateless `ParserServicePort` with bounded worker reuse**: callers allocate one `GoParserStorage` per worker thread, bind `GoParserSession::from((&GoParser, &mut storage))`, and reuse bounded scratch buffers across files.

## Usage Example

```rust
use ryo_parser::{
    NodeIndex, ParserServicePort as _, ParserSessionServicePort as _, ParserSource,
    ParserStorageServicePort as _,
};
use ryo_parser_go::{GoNodeKind, GoParser, GoParserSession};

let parser = GoParser;
let mut storage = parser.storage();
let source = ParserSource::from("package demo\n\nfunc add(a, b int) int { return a + b }\n");

{
    let mut session = GoParserSession::from((&parser, &mut storage));
    let parsed = session.parse(source).expect("valid Go 1.24 parses");
    let root = parsed.tree.root().expect("non-empty flat tree");
    assert_eq!(root.kind(), GoNodeKind::SourceFile);
    assert_eq!(parsed.tree.get_node(NodeIndex::ROOT), Ok(root));
}

assert!(!storage.tokens().is_empty());
assert_eq!(storage.parents().len(), storage.operators().len());
storage.reset_storage();
```
