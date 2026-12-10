//! Verify worklist frontier updates and transition emission.
use super::schema::{Scheduled, TransitionOutput, Traversal};
use crate::operator_catalog::collections::operators::worklist::item::{
    bottom, emit, next, reach, read_lattice, start, state,
};
use crate::operator_catalog::concepts::worklist_lattice::schema::Lattice;
use crate::test_tables::{Store, TestTable};
use ryo_table::{CellKind, Shape, ShapeColumn, TableColumns as _, Tables as _};

#[test]
fn schedules_increasing_states_and_emits_transition_row() {
    let lattice_shape = Shape::from(vec![
        ShapeColumn {
            name: String::from("lo").into(),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: String::from("hi").into(),
            kind: CellKind::Number,
        },
    ]);
    let lattice_table = TestTable::from_rows(&lattice_shape, &[&[0, 1]]);
    let lattice_reader = lattice_table.reader();
    let mut lattice = Lattice::default();
    let order = read_lattice(&mut lattice, &lattice_reader, 0.into(), 1.into())
        .expect("valid lattice")
        .expect("nonempty");
    let mut traversal = Traversal::default();
    start(&mut traversal, 0.into(), 10.into(), bottom(&order));
    assert!(matches!(next(&mut traversal), Some(Scheduled::Root(_))));
    assert_eq!(
        state(&traversal, 10.into()).expect("root state"),
        bottom(&order)
    );
    let reached = reach(&mut traversal, &order, 0.into(), 20.into(), 1.into())
        .expect("valid reach")
        .expect("first transition emits");
    assert!(matches!(next(&mut traversal), Some(Scheduled::Target(_))));
    assert!(
        reach(&mut traversal, &order, 0.into(), 20.into(), 1.into())
            .expect("repeat reach")
            .is_none()
    );
    assert_ne!(reached, bottom(&order));

    let key_shape = Shape::from(vec![ShapeColumn {
        name: String::from("k").into(),
        kind: CellKind::Number,
    }]);
    let key_table = TestTable::from_rows(&key_shape, &[&[7]]);
    let reader = key_table.reader();
    let keys = [reader.column(0.into())];
    let mut store = Store::<false>::default();
    let out_shape = Shape::from(
        ["k", "root", "from", "to", "rank", "before", "after"]
            .map(|name| ShapeColumn {
                name: String::from(name).into(),
                kind: CellKind::Number,
            })
            .to_vec(),
    );
    let prepared = store.prepare(&out_shape);
    let mut writer = store.write(&prepared, 1.into());
    emit(
        &mut writer,
        &[CellKind::Number],
        0.into(),
        &keys,
        &TransitionOutput {
            origin: 10.into(),
            from: 10.into(),
            to: 20.into(),
            rank: 1.into(),
            before: 0.into(),
            reached: 1.into(),
            kinds: [CellKind::Number, CellKind::Number],
        },
    );
    let table = ryo_table::TableWrite::finish(writer);
    assert_eq!(table.rows_as_words(), vec![vec![7, 10, 10, 20, 1, 0, 1]]);
}
