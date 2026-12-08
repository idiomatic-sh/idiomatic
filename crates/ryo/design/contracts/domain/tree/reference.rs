//! Build-139 writer allocation control, run by the tree work order in an isolated reference package.
use ryo_language::domain::node_table::service::{
    builder, children_of, decoded_of, element_count, enter_node, field_of, finished, ids_of_kind,
    kind_of, leave_node, parent_of, span_of, token,
};
use ryo_language::domain::node_table::types::{FieldCode, NodeTable};
use ryo_relations::domain::relations::types::{Count, KindBits, Offset, Position};
use std::hint::black_box;

/// Count all allocation requests through the same allocator as the candidate test.
#[global_allocator]
static ALLOCATOR: dhat::Alloc = dhat::Alloc;

/// Write one root and its one-byte tokens, then read each position through the seven ordinary calls.
fn file(tree: &mut NodeTable, size: u32) {
    let mut writer = builder(tree, Count(2));
    enter_node(&mut writer, KindBits(0), FieldCode(0), Offset(0));
    for i in 1..size {
        token(&mut writer, KindBits(1), FieldCode(0), Offset(i - 1), Offset(i));
    }
    leave_node(&mut writer, Offset(size - 1));
    let read = finished(&mut writer);
    assert_eq!(element_count(read).0, usize::try_from(size).unwrap());
    for i in 0..size {
        let at = Position(i);
        let kind = kind_of(read, at);
        let _ = black_box((kind, parent_of(read, at), field_of(read, at), span_of(read, at),
            children_of(read, at), ids_of_kind(read, kind), decoded_of(read, at)));
    }
}

/// Measure only complete file calls and print the two deltas after both windows have closed.
fn main() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let mut tree = NodeTable::default();
    file(&mut tree, 1024);
    let counts = [256, 1024].map(|size| {
        let before = dhat::HeapStats::get().total_blocks;
        file(&mut tree, size);
        dhat::HeapStats::get().total_blocks - before
    });
    assert!(counts.iter().all(|count| *count > 0));
    println!("[[samples]]\nelements = 256\nallocation_requests = {}\n\n[[samples]]\nelements = 1024\nallocation_requests = {}", counts[0], counts[1]);
}
