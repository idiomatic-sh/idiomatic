# idiomatic-sh-ryo-parser

Pure flat preorder parser interface defining `ParserServicePort`, `ParserSessionServicePort`, compact `FlatNode`/`FlatTree` schema types, `VisitorServicePort`, and test-only invariant contract checks for standalone Ryo language parsers.

## Usage example

```rust
use ryo_parser::tree::errors::SiblingPosition;
use ryo_parser::tree::schema::{
    NODE_INDEX_ROOT, NodeIndex, SOURCE_OFFSET_ZERO, SourceOffset,
};
use ryo_parser::tree::types::{FlatNode, FlatTree};

let root = FlatNode {
    kind: 1_u16,
    field: 0_u16,
    start: SOURCE_OFFSET_ZERO,
    end: SourceOffset::from(4_u32),
    subtree_end: NodeIndex::try_from(1_u32).expect("valid index"),
    sibling_position: SiblingPosition::Only,
};
let nodes = [root];
let tree = FlatTree::from(nodes.as_slice());
assert_eq!(tree.nodes[usize::try_from(u32::from(NODE_INDEX_ROOT)).expect("root")].kind, 1_u16);
```
