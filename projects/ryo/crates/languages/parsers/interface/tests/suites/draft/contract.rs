//! External public contract checks for `ryo_parser::draft`.

use instrumentation::Off;
use ryo_parser::draft::interface::DraftServicePort as _;
use ryo_parser::draft::types::{FlattenTarget, TreeArena};
use ryo_parser::tree::interface::TreeServicePort as _;
use ryo_parser::tree::schema::SourceOffset;
use ryo_parser::tree::types::{NodeCount, ParserSource, SourceSpan};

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
    let tree_svc = ryo_parser::tree::factory::new(Off);
    let service = ryo_parser::draft::factory::new(Off, tree_svc.clone());
    let mut arena: TreeArena<Kind, Field> = service.empty_arena();
    let root = service
        .alloc(
            &mut arena,
            Kind::Root,
            Field::None,
            SourceSpan::range(SourceOffset::ZERO, SourceOffset::from(2_u32)),
            (),
        )
        .expect("root");
    let leaf = service
        .alloc(
            &mut arena,
            Kind::Leaf,
            Field::None,
            SourceSpan::range(SourceOffset::ZERO, SourceOffset::from(2_u32)),
            (),
        )
        .expect("leaf");
    service.append_child(&mut arena, root, leaf).expect("link");
    service
        .propagate_arena_spans(&mut arena, root)
        .expect("propagate");
    let mut builder = tree_svc.empty_builder();
    {
        let mut target = FlattenTarget {
            arena: &mut arena,
            builder: &mut builder,
        };
        service.flatten_arena(root, &mut target).expect("flatten");
    }
    let validated = tree_svc
        .finish_builder(&mut builder, ParserSource::from("ab"))
        .expect("validate");
    assert_eq!(validated.node_count(), NodeCount::from(2_usize));
}
