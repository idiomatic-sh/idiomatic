//! File results shadow the request memo only while the file is open.
use super::{schema, service, types::NodeTable};
use crate::{
    StepScope, test_dispatch,
    test_tables::{Store, TestTable},
};

#[test]
fn file_empty_shadows_a_nonempty_constant_until_ended() {
    let mut worker = schema::worker(Store::<false>::default());
    let node = 4.into();
    let constant = TestTable::from_rows(&test_dispatch::numeric_shape(1), &[&[7]]);
    assert!(matches!(schema::stored(&worker, node), NodeTable::Absent));
    schema::install(
        &mut worker,
        node,
        NodeTable::Materialized(super::types::TableHandle::Owned(constant)),
        StepScope::CrossFile,
    );
    schema::install(&mut worker, node, NodeTable::Empty, StepScope::PerFile);
    assert!(matches!(schema::stored(&worker, node), NodeTable::Empty));
    service::ended(&mut worker);
    let NodeTable::Materialized(restored) = schema::stored(&worker, node) else {
        panic!("missing constant")
    };
    assert_eq!(restored.as_ref().rows_as_words(), [[7]]);
    service::request_ended(&mut worker);
    assert!(matches!(schema::stored(&worker, node), NodeTable::Absent));
}
