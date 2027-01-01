//! External public contract checks for `ryo_parser::tree`.

use instrumentation::Off;
use ryo_parser::tree::errors::InvariantError;
use ryo_parser::tree::interface::TreeServicePort as _;
use ryo_parser::tree::schema::SourceOffset;
use ryo_parser::tree::types::{FlatNode, FlatTree, NodeCount, ParserSource, SourceSpan};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Kind {
    Root,
    Leaf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Field {
    None,
}

#[test]
fn public_contract() {
    let service = ryo_parser::tree::factory::new(Off);
    let source = ParserSource::from("ab");
    let empty: [FlatNode<Kind, Field>; 0] = [];
    assert_eq!(
        service.validate_flat_tree(FlatTree::from(empty.as_slice()), source),
        Err(InvariantError::EmptyTree)
    );

    let mut builder = service.empty_builder();
    let root = service
        .open_node(&mut builder, Kind::Root, Field::None, SourceOffset::ZERO)
        .expect("open root");
    let _leaf = service
        .push_leaf(
            &mut builder,
            Kind::Leaf,
            Field::None,
            SourceSpan::range(SourceOffset::ZERO, SourceOffset::from(2_u32)),
        )
        .expect("push leaf");
    let _closed = service
        .close_node(&mut builder, root, SourceOffset::from(2_u32))
        .expect("close root");
    let validated = service
        .finish_builder(&mut builder, source)
        .expect("finish_builder");
    assert_eq!(validated.node_count(), NodeCount::from(2_usize));
    assert_eq!(
        service.validate_monotonic_spans(
            [SourceSpan::range(
                SourceOffset::ZERO,
                SourceOffset::from(2_u32),
            )],
            source
        ),
        Ok(())
    );
}
