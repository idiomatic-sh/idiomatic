# idiomatic-sh-ryo-parser-yaml

Standalone, zero-Ryo-kernel-dep, pure-Rust strictly iterative O(1)-call-stack flat preorder YAML 1.2 parser implementing [`idiomatic-sh-ryo-parser`](../../interface/README.md).

## Architecture

- **Zero external parser or Ryo kernel dependencies**: depends only on `idiomatic-sh-ryo-parser` (`ryo_parser`, pure Rust `std`). Zero C-FFI, zero `unsafe`, zero recursion.
- **16-byte flat preorder AST**: emits contiguous `FlatNode<NodeKind, Field>` slices (`size_of == 16` bytes) directly in a single iterative pass, paired with parallel 1-byte `NodeFlags`, sorted `BlockScalarInfo` block-scalar geometry, and sorted `CommentSpan` `#` comment spans.
- **O(1) call stack & O(1) simple-key bookkeeping**: explicit heap continuation stack (`YamlParseFrame`) and monotonic `active_simple_keys` stack verified on a 128 KiB thread stack at depths 250 and 1,000 across flow sequences, flow mappings, JSON-adjacent mappings, block sequences, block mappings, and unclosed malformed inputs.
- **Checked spans & pre-walk validation**: every offset/index conversion uses checked `u32` arithmetic (`SourceOffset`, `NodeIndex`); callers validate every accepted parse via `FlatTreeValidatorServicePort::validate_flat_tree` and `validate_monotonic_spans` (`FlatTreeValidatorService` in Ryo or `ReferenceFlatTreeValidator` in tests) before walking.
- **Bounded worker-local storage reuse**: `Storage` provides bounded worker-local reuse with explicit retention caps (`RETAIN_NODE_CAP`, `RETAIN_SCAN_TOKEN_CAP`, `RETAIN_SCAN_STACK_CAP`, `RETAIN_PARSE_FRAME_CAP`, `RETAIN_BLOCK_SCALAR_CAP`, `RETAIN_COMMENT_CAP`) so worker RSS stays bounded across mixed file sizes.

## Usage Example

```rust
use ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort as _;
use ryo_parser::flat_tree_validator::interface_test::ReferenceFlatTreeValidator;
use ryo_parser::tree::types::{ParserSource, SourceSpan};
use ryo_parser_yaml::{NodeKind, Storage};

let mut storage = Storage::empty();
let source = ParserSource::from("name: ryo\nitems: [1, 2]\n");
{
    let parsed = storage.parse(source).expect("valid YAML 1.2 parses");
    ReferenceFlatTreeValidator
        .validate_flat_tree(parsed.tree, source)
        .expect("flat tree invariants hold");
    let pairs = parsed
        .tree
        .nodes
        .iter()
        .filter(|node| matches!(node.kind, NodeKind::BlockMappingPair | NodeKind::FlowPair))
        .count();
    assert_eq!(pairs, 2);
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
// Inspect auxiliary metadata (node_flags, block_scalars, comment_spans) via storage.view()
let _view = storage.view();
storage.reset_storage();
```

## Verification

```bash
cargo fmt --manifest-path projects/ryo/Cargo.toml -p idiomatic-sh-ryo-parser-yaml -- --check
cargo clippy --no-deps --manifest-path projects/ryo/Cargo.toml -p idiomatic-sh-ryo-parser-yaml --all-targets -- -D warnings
cargo test --manifest-path projects/ryo/Cargo.toml -p idiomatic-sh-ryo-parser-yaml
```
