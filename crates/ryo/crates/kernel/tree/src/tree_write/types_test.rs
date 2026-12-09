//! Structured and plain workers use the same signed parser and reader methods.
use crate::{
    FileTree, KindSet, MaskWord, Presence, TreeRead as _, TreeWrite as _,
    tree_read::service::{intersects, kind_codes},
    tree_write::service::{finished, structured_writer},
};

#[test]
fn the_structured_pass_indexes_its_real_child_kinds() {
    let mut tree = FileTree::<instrumentation::Off>::default();
    let set = KindSet([
        MaskWord::from(2),
        MaskWord::default(),
        MaskWord::default(),
        MaskWord::default(),
    ]);
    let mut sink = structured_writer(&mut tree, 4.into(), &[set]);
    sink.enter_node(1.into(), 0.into(), 0.into());
    sink.token(3.into(), 0.into(), 0.into(), 1.into());
    sink.leave_node(1.into());
    let read = finished(&mut sink);
    assert_eq!(kind_codes(read), [1.into(), 3.into()]);
    assert_eq!(
        read.as_ref().columns.sets[0].child_kinds.0[0],
        MaskWord::from(8)
    );
    assert_eq!(read.as_ref().columns.topology.enclosing[0][1], 0.into());
    let matches = [3.into()].into_iter().collect();
    let absent = [2.into()].into_iter().collect();
    assert_eq!(
        intersects(read.kinds_present(), &matches),
        Presence::Present
    );
    assert_eq!(intersects(read.kinds_present(), &absent), Presence::Absent);
}
