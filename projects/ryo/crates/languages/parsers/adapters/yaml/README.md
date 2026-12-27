# idiomatic-sh-ryo-parser-yaml

Standalone, zero-Ryo-kernel-dep, pure-Rust strictly iterative O(1)-call-stack flat preorder YAML 1.2 parser implementing [`idiomatic-sh-ryo-parser`](../../interface/README.md).

## Architecture

- **Zero external parser or Ryo kernel dependencies**: depends only on `idiomatic-sh-ryo-parser` (`ryo_parser`, pure Rust `std`). Zero C-FFI, zero `unsafe`, zero recursion.
- **16-byte flat preorder AST**: emits contiguous `FlatNode<YamlNodeKind, YamlField>` slices (`size_of == 16` bytes) directly in a single iterative pass, paired with parallel 1-byte `YamlNodeFlags`, sorted `YamlBlockScalarInfo` block-scalar geometry, and sorted `YamlCommentSpan` `#` comment spans.
- **O(1) call stack & O(1) simple-key bookkeeping**: explicit heap continuation stack (`YamlParseFrame`) and monotonic `active_simple_keys` stack verified on a 128 KiB thread stack at depths 250 and 1,000 across flow sequences, flow mappings, JSON-adjacent mappings, block sequences, block mappings, and unclosed malformed inputs.
- **Checked spans & pre-lend validation**: every offset/index conversion uses checked `u32` arithmetic (`SourceOffset`, `NodeIndex`); every accepted parse is verified by `ryo_parser::validate_flat_tree` plus YAML block-scalar/comment UTF-8 boundary checks before returning.
- **Bounded worker-local storage reuse**: `YamlStorage` implements `ParserStorageServicePort` with explicit retention caps (`RETAIN_NODE_CAP`, `RETAIN_SCAN_TOKEN_CAP`, `RETAIN_SCAN_STACK_CAP`, `RETAIN_PARSE_FRAME_CAP`, `RETAIN_BLOCK_SCALAR_CAP`, `RETAIN_COMMENT_CAP`) so worker RSS stays bounded across mixed file sizes.

## Usage Example

```rust
use ryo_parser::{
    FlatNode, FlatPreorderWalk, FlatVisitorServicePort, NodeIndex, ParserServicePort as _,
    ParserSessionServicePort as _, ParserSource, ParserStorageServicePort as _, WalkControl,
    WalkInterest,
};
use ryo_parser_yaml::{YamlField, YamlNodeKind, YamlParser, YamlSession};

struct PairCounter {
    pairs: usize,
}

impl FlatVisitorServicePort<YamlNodeKind, YamlField> for PairCounter {
    type Error = ();

    fn interest(&self, kind: YamlNodeKind) -> WalkInterest {
        if matches!(kind, YamlNodeKind::BlockMappingPair | YamlNodeKind::FlowPair) {
            WalkInterest::Visit
        } else {
            WalkInterest::DescendOnly
        }
    }

    fn enter(
        &mut self,
        _index: NodeIndex,
        _node: FlatNode<YamlNodeKind, YamlField>,
    ) -> Result<WalkControl, Self::Error> {
        self.pairs += 1;
        Ok(WalkControl::Descend)
    }

    fn enter_ancestor(
        &mut self,
        _index: NodeIndex,
        _kind: YamlNodeKind,
    ) -> Result<WalkControl, Self::Error> {
        Ok(WalkControl::Descend)
    }

    fn visit_leaf(
        &mut self,
        _index: NodeIndex,
        _node: FlatNode<YamlNodeKind, YamlField>,
    ) -> Result<(), Self::Error> {
        Ok(())
    }

    fn leave(&mut self, _index: NodeIndex) {}
}

let parser = YamlParser;
let mut storage = parser.storage();
let source = ParserSource::from("name: ryo\nitems: [1, 2]\n");
{
    let mut session = YamlSession::from((&parser, &mut storage));
    let parsed = session.parse(source).expect("valid YAML 1.2 parses");
    let mut counter = PairCounter { pairs: 0 };
    FlatPreorderWalk::new(parsed.tree, &mut counter)
        .run()
        .expect("iterative preorder walk succeeds");
    assert_eq!(counter.pairs, 2);
}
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
