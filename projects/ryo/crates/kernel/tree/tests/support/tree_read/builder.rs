//! Build and borrow the same warmed file while observing native allocations.
use ryo_tree::{FileTree, TreeRead as _, TreeText as _, TreeWrite as _};
use std::hint::black_box;

/// Write the root and its tokens with the same sequence as the historical allocation observer.
pub(crate) fn token_file(
    tree: &mut FileTree<
        instrumentation::Off,
        impl ryo_table::row_lookup::interface::RowLookupServicePort,
    >,
    n: u32,
) {
    let mut w = tree.writer(2.into());
    w.enter_node(0.into(), 0.into(), 0.into());
    for i in 1..n {
        w.token(1.into(), 0.into(), (i - 1).into(), i.into());
    }
    w.leave_node((n - 1).into());
    let _finished = w.finished();
}
/// Borrow every element through the seven calls in the pinned reference program.
pub(crate) fn read(
    tree: &FileTree<
        instrumentation::Off,
        impl ryo_table::row_lookup::interface::RowLookupServicePort,
    >,
    n: u32,
) {
    assert_eq!(
        usize::from(tree.element_count()),
        usize::try_from(n).unwrap()
    );
    for i in 0..n {
        let position = i.into();
        let kind = tree.kind_of(position);
        let _values = black_box((
            kind,
            tree.parent_of(position),
            tree.field_of(position),
            tree.span_of(position),
            tree.children_of(position),
            tree.ids_of_kind(kind),
            tree.decoded_of(position),
        ));
    }
}

use ryo_tree::tree_write::interface::{TreePublication as _, TreeWriteServicePort as _};
