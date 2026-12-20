//! A direct store loan and both factory-selected loans obey the same contract.
use crate::run::service_test as worker_tests;
use crate::test_tables::{Store, TestTable};
use crate::test_worker;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::worker_write::interface::WorkerWriteServicePort;
use crate::write_policy::interface::WritePolicyServicePort;
use instrumentation::Off;
use ryo_table::answer_write::interface::AnswerWriteServicePort as Answer;
use ryo_table::fill_writer::interface::FillWriterServicePort as Fill;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::types::{AnswerLocation, CellKind, PackedColumn};
use ryo_table::table_fill::interface::TableFillServicePort as FillColumns;
use ryo_table::table_write::interface::TableWriteServicePort as Write;

#[test]
fn writer_loans_follow_the_selected_store() {
    let mut store = Store::default();
    check_loan(&crate::write_policy::factory::new(Off), &mut store);
    // A fresh store at either boundary would lose the previously reserved buffer.
    let shape = worker_tests::worker_shape(&[("id", CellKind::Node)]);
    let mut frame = crate::frame_owner::factory::new(store, Off, crate::write_policy::factory::new);
    let from_store = Write::finish(frame.writes().write(&shape, 0.into()));
    assert!(from_store.first_column_capacity() >= 1024);
    let from_frame = check(frame.writes());
    frame.writes().release(from_frame);

    let tree = test_worker::empty_tree();
    let driver = worker_tests::prefix_driver(test_worker::prefix(Off, &tree), Off);
    let mut worker = crate::run::factory::new(driver, frame, crate::file_run::factory::new);
    let from_worker = Write::finish(worker.writes().write(&shape, 0.into()));
    assert!(from_worker.first_column_capacity() >= 1024);
    let last = check(worker.writes());
    worker.writes().release(last);
}

fn check(mut service: impl WorkerWriteServicePort<Store = Store>) -> TestTable {
    let shape = worker_tests::worker_shape(&[("id", CellKind::Node)]);
    assert_eq!(service.prepare(&shape), shape);
    let empty = Write::finish(service.write(&shape, 0.into()));
    assert_eq!(empty.first_column_capacity(), 0);
    let mut rows = service.write(&shape, 1024.into());
    rows.row(&[7.into()]);
    rows.row(&[11.into()]);
    let written = Write::finish(rows);
    assert_eq!(written, TestTable::from_rows(&shape, &[&[7], &[11]]));
    assert_eq!(service.columns(&written).rows(), 2.into());
    assert_eq!(
        service.columns(&written).cell(1.into(), 0.into()),
        11.into()
    );
    let mut fill = service.write_filled(&shape);
    FillColumns::column(&mut fill, vec![37.into()].into());
    let (filled, _) = Fill::filled(fill).expect("complete column");
    assert_eq!(filled, TestTable::from_rows(&shape, &[&[37]]));
    assert_eq!(
        Fill::filled(service.write_filled(&shape)),
        Err(TableError::WrongColumnCount {
            filled: 0_usize.into(),
            shape: 1_usize.into()
        })
    );
    assert_eq!(
        service.population(&shape, &[&filled, &written]),
        Ok(TestTable::from_rows(&shape, &[&[37], &[7], &[11]]))
    );
    let answer = worker_tests::worker_shape(&[
        ("rule", CellKind::Number),
        ("line", CellKind::Number),
        ("column", CellKind::Number),
    ]);
    assert_eq!(
        service.population(&answer, &[&filled]),
        Err(TableError::ShapesDiffer)
    );
    assert_eq!(
        service.pack(
            &written,
            0.into(),
            [PackedColumn::Translated(vec![41.into(), 43.into()])]
        ),
        Ok(TestTable::from_rows(&shape, &[&[41], &[43]]))
    );
    assert_eq!(
        service.pack(&written, 0.into(), []),
        Err(TableError::ShapesDiffer)
    );
    assert_eq!(
        service.pack(
            &written,
            0.into(),
            [PackedColumn::Translated(vec![17.into()])]
        ),
        Err(TableError::UnequalColumnLengths)
    );
    let mut answers = service.write_answers(&answer, 1.into());
    answers.answer(
        vec![13.into()].into_boxed_slice(),
        AnswerLocation {
            line: 17.into(),
            column: 19.into(),
        },
    );
    assert_eq!(
        Answer::finish(answers),
        TestTable::from_rows(&answer, &[&[13, 17, 19]])
    );
    // A remaining handle prevents recycling. Only the last release frees the reserved column.
    let retained = written.clone();
    service.release(written);
    let fresh = Write::finish(service.write(&shape, 0.into()));
    assert_eq!(fresh.first_column_capacity(), 0);
    assert_eq!(retained, TestTable::from_rows(&shape, &[&[7], &[11]]));
    service.release(retained);
    let reused = Write::finish(service.write(&shape, 0.into()));
    assert!(reused.first_column_capacity() >= 1024);
    assert_eq!(reused, TestTable::from_rows(&shape, &[]));
    reused
}

fn check_loan<W>(owner: &W, store: &mut Store)
where
    W: WritePolicyServicePort,
{
    let direct = check(W::Writer::from((owner, &mut *store)));
    W::Writer::from((owner, store)).release(direct);
}
