# idiomatic-sh-ryo-parser

Zero-Ryo-kernel-dependency flat preorder AST contracts, draft arena flattening, iterative preorder traversal, and invariant verification for standalone pure-Rust language parsers.

## Usage example

```rust
use ryo_parser::tree::interface::TreeServicePort as _;
use ryo_parser::tree::schema::SourceOffset;
use ryo_parser::tree::types::{NodeCount, ParserSource, SourceSpan};

#[derive(Clone, Copy)]
enum Kind {
    Root,
    Leaf,
}

#[derive(Clone, Copy)]
enum Field {
    None,
}

let tree_service = ryo_parser::tree::factory::new(instrumentation::Off);
let mut builder = tree_service.empty_builder();
let root = tree_service
    .open_node(&mut builder, Kind::Root, Field::None, SourceOffset::ZERO)
    .expect("open root");
let _leaf = tree_service
    .push_leaf(
        &mut builder,
        Kind::Leaf,
        Field::None,
        SourceSpan::range(SourceOffset::ZERO, SourceOffset::from(2_u32)),
    )
    .expect("push leaf");
let _closed = tree_service
    .close_node(&mut builder, root, SourceOffset::from(2_u32))
    .expect("close root");
let validated = tree_service
    .finish_builder(&mut builder, ParserSource::from("ab"))
    .expect("validate flat tree");
assert_eq!(validated.node_count(), NodeCount::from(2_usize));
```
