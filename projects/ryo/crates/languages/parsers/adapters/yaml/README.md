# idiomatic-sh-ryo-parser-yaml

Standalone, zero-Ryo-kernel-dep, pure-Rust strictly iterative O(1)-call-stack flat preorder YAML 1.2 parser implementing [`idiomatic-sh-ryo-parser`](../../interface/README.md).

## Architecture

- **Zero external parser or Ryo kernel dependencies**: depends only on `idiomatic-sh-ryo-parser` (`ryo_parser`, pure Rust `std`). Zero C-FFI, zero `unsafe`, zero recursion.
- **16-byte flat preorder AST**: emits contiguous `FlatNode<NodeKind, Field>` slices (`size_of == 16` bytes) directly in a single iterative pass, paired with parallel 1-byte `NodeFlags`, sorted `BlockScalarInfo` block-scalar geometry, and sorted `CommentSpan` `#` comment spans.
- **O(1) call stack & O(1) simple-key bookkeeping**: explicit heap continuation stack (`YamlParseFrame`) and monotonic `active_simple_keys` stack verified on a 128 KiB thread stack at depths 250 and 1,000 across flow sequences, flow mappings, JSON-adjacent mappings, block sequences, block mappings, and unclosed malformed inputs.
- **Checked spans & pre-lend validation**: every offset/index conversion uses checked `u32` arithmetic (`SourceOffset`, `NodeIndex`); every accepted parse is verified by `ryo_parser::validate_flat_tree` plus YAML block-scalar/comment UTF-8 boundary checks before returning.
- **Bounded worker-local storage reuse**: `Storage` implements `ParserStorageServicePort` with explicit retention caps (`RETAIN_NODE_CAP`, `RETAIN_SCAN_TOKEN_CAP`, `RETAIN_SCAN_STACK_CAP`, `RETAIN_PARSE_FRAME_CAP`, `RETAIN_BLOCK_SCALAR_CAP`, `RETAIN_COMMENT_CAP`) so worker RSS stays bounded across mixed file sizes.

## Usage Example

```rust
use instrumentation::Off;
use ryo_parser::tree::schema::NodeIndex;
use ryo_parser::tree::types::{FlatNode, ParserSource};
use ryo_parser::walk::concepts::visitor::interface::VisitorServicePort;
use ryo_parser::walk::interface::WalkServicePort as _;
use ryo_parser::walk::types::{Control, Interest};
use ryo_parser_yaml::{Field, NodeKind, Storage};

struct PairCounter {
    pairs: usize,
}

impl VisitorServicePort<NodeKind, Field> for PairCounter {
    type Error = ();

    fn interest(&self, kind: NodeKind) -> Interest {
        if matches!(kind, NodeKind::BlockMappingPair | NodeKind::FlowPair) {
            Interest::Visit
        } else {
            Interest::DescendOnly
        }
    }

    fn enter(
        &mut self,
        _index: NodeIndex,
        _node: FlatNode<NodeKind, Field>,
    ) -> Result<Control, Self::Error> {
        self.pairs += 1;
        Ok(Control::Descend)
    }

    fn enter_ancestor(
        &mut self,
        _index: NodeIndex,
        _kind: NodeKind,
    ) -> Result<Control, Self::Error> {
        Ok(Control::Descend)
    }

    fn visit_leaf(
        &mut self,
        _index: NodeIndex,
        _node: FlatNode<NodeKind, Field>,
    ) -> Result<(), Self::Error> {
        Ok(())
    }

    fn leave(&mut self, _index: NodeIndex) {}
}

let mut storage = Storage::empty();
let source = ParserSource::from("name: ryo\nitems: [1, 2]\n");
{
    let parsed = storage.parse(source).expect("valid YAML 1.2 parses");
    let mut counter = PairCounter { pairs: 0 };
    ryo_parser::walk::factory::new(Off, &mut counter)
        .walk(parsed.tree)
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
