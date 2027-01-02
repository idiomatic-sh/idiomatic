# idiomatic-sh-ryo-parser-go

Standalone, zero-Ryo-kernel-dep pure-Rust strictly iterative O(1)-call-stack flat preorder Go 1.24 parser (`ryo_parser_go`).

## Architecture

`idiomatic-sh-ryo-parser-go` depends **only** on `idiomatic-sh-ryo-parser` (`ryo_parser`, pure Rust `std`) and produces validated 16-byte flat preorder AST arrays:

- **16-byte `FlatNode<NodeKind, Field>`**: compact 1-byte `NodeKind` (106 Go productions matching `tree-sitter-go 0.25.0`), 1-byte `Field` (36 structural field roles), `SourceOffset` byte spans, exclusive `subtree_end`, and O(1) `SiblingPosition` links.
- **Strictly iterative O(1)-call-stack execution**: explicit heap-backed continuation frames (`GoParseFrame`), value stack, and iterative `FlatTreeBuilder` preorder flattener — verified on dedicated **128 KiB** thread stacks at depths **250** and **1,000** across nested parentheses, brackets, blocks, composite literals, and deep unclosed malformed inputs.
- **O(N) precomputed delimiter pairing**: a single linear stack pass pairs every `()` / `[]` / `{}` before parsing so lookahead disambiguation (type switches, generic type parameters/arguments, conversions, indexed calls) runs in O(1) per balanced group.
- **Strict Go 1.24 lexical & syntactic fidelity**:
  - Exact automatic semicolon insertion (ASI) and UTF-8 BOM support preserving exact full-source byte offsets.
  - Exact Unicode General Category `L` (letter) and `Nd` (decimal digit) identifier tables.
  - Strict `SourceFile` phase enforcement (`PackageClause ";" { ImportDecl ";" } { TopLevelDecl ";" }`).
  - Exact index-call vs generic type-argument disambiguation (`fs[i]()` vs `f[int, string](x)`).
  - Flat-tree structural invariants verified via `FlatTreeValidatorServicePort::validate_flat_tree` (`FlatTreeValidatorService` in Ryo or `ReferenceFlatTreeValidator` in tests) before walking.
  - SWAR-accelerated lazy Go line (`//`) and block (`/*...*/`) comment scanner (`scan_comments` / `collect_comments_into`).
- **Bounded worker storage reuse**: callers allocate one `Storage` per worker thread, call `Storage::parse`, validate via `FlatTreeValidatorServicePort`, and reuse bounded scratch buffers across files.

## Usage Example

```rust
use ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort as _;
use ryo_parser::flat_tree_validator::interface_test::ReferenceFlatTreeValidator;
use ryo_parser::tree::schema::NODE_INDEX_ROOT;
use ryo_parser::tree::types::ParserSource;
use ryo_parser_go::{NodeKind, Storage};

let mut storage = Storage::empty();
let source = ParserSource::from("package demo\n\nfunc add(a, b int) int { return a + b }\n");
{
    let parsed = storage.parse(source).expect("valid Go 1.24 parses");
    ReferenceFlatTreeValidator
        .validate_flat_tree(parsed.tree, source)
        .expect("flat tree invariants hold");
    let root = parsed.tree.nodes[usize::try_from(u32::from(NODE_INDEX_ROOT)).expect("root")];
    assert_eq!(root.kind, NodeKind::SourceFile);
}

assert!(!storage.tokens().is_empty());
assert_eq!(storage.parents().len(), storage.operators().len());
storage.reset_storage();
```
