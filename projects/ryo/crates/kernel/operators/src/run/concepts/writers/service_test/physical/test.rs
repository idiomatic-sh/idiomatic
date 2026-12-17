//! Verify one command per fresh output, exact rollback and reuse.
use super::super::super::interface::WritersServicePort;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort as _;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::worker_output::interface::WorkerOutputServicePort as _;
use crate::test_dispatch;
use crate::test_tables::{Store, TestTable};
use instrumentation::Off;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::{CellKind, RowCount};

#[test]
fn commands_publish_independently_and_rollback_on_refusal() {
    check(&super::super::super::factory::new(Off));
}

/// Exercise each command through the supplied writer policy.
pub(crate) fn check<W>(service: &W)
where
    W: WritersServicePort,
{
    // A fresh output with the same inputs separates each command from previous writes.
    let shape = test_dispatch::numeric_shape(2);
    let room = RowCount::from(2);
    let source = TestTable::from_rows(&shape, &[&[3, 5], &[7, 11]]);
    let reader = source.reader();

    let mut blank_store = Store::<true>::default();
    let blank = W::Writer::from((service, &mut blank_store, &shape, room));
    assert_eq!(blank.finish_lazy_table(Ok(())).unwrap(), [[0; 2]; 0]);

    let mut row_store = Store::<true>::default();
    let mut row = W::Writer::from((service, &mut row_store, &shape, room));
    row.row(&[13.into(), 17.into()]);
    assert_eq!(row.finish_lazy_table(Ok(())).unwrap(), [[13, 17]]);

    let mut projected_store = Store::<true>::default();
    let mut projected = W::Writer::from((service, &mut projected_store, &shape, room));
    projected.project_row(ProjectedRow {
        kinds: [CellKind::Number, CellKind::Number].into_iter(),
        values: [37.into(), 41.into()].into_iter(),
    });
    assert_eq!(projected.finish_lazy_table(Ok(())).unwrap(), [[37, 41]]);

    let mut gathered_store = Store::<true>::default();
    let mut gathered = W::Writer::from((service, &mut gathered_store, &shape, room));
    gathered.gather(
        reader.gathered(&[1.into(), 0.into()], &[1.into(), 0.into()]),
        2_usize.into(),
    );
    assert_eq!(
        gathered.finish_lazy_table(Ok(())).unwrap(),
        [[11, 7], [5, 3]]
    );

    let mut appended_store = Store::<true>::default();
    let mut appended = W::Writer::from((service, &mut appended_store, &shape, room));
    appended.append(reader.batches(), reader.rows());
    assert_eq!(
        appended.finish_lazy_table(Ok(())).unwrap(),
        [[3, 5], [7, 11]]
    );

    let mut rejected_store = Store::<true>::default();
    let mut rejected = W::Writer::from((service, &mut rejected_store, &shape, room));
    rejected.row(&[47.into(), 53.into()]);
    assert_eq!(
        rejected.finish_lazy_table(Err(OperatorFault::DuplicateOrder)),
        Err(OperatorFault::DuplicateOrder)
    );
    assert_eq!(rejected_store.pooled_tables(), 1);

    let mut failed_projection = Store::<true>::default();
    let mut projection = W::Writer::from((service, &mut failed_projection, &shape, room));
    projection.project_row(ProjectedRow {
        kinds: [CellKind::Number, CellKind::Number].into_iter(),
        values: [67.into(), 71.into()].into_iter(),
    });
    assert_eq!(
        projection.finish_lazy_table(Err(OperatorFault::WrongBinding)),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(failed_projection.pooled_tables(), 1);

    let mut failed_gather = Store::<true>::default();
    let mut selection = W::Writer::from((service, &mut failed_gather, &shape, room));
    selection.gather(
        reader.gathered(&[0.into(), 1.into()], &[1.into(), 0.into()]),
        2_usize.into(),
    );
    assert_eq!(
        selection.finish_lazy_table(Err(OperatorFault::NotRun)),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(failed_gather.pooled_tables(), 1);

    let mut failed_append = Store::<true>::default();
    let mut copy = W::Writer::from((service, &mut failed_append, &shape, room));
    copy.append(reader.batches(), reader.rows());
    assert_eq!(
        copy.finish_lazy_table(Err(OperatorFault::DuplicateOrder)),
        Err(OperatorFault::DuplicateOrder)
    );
    assert_eq!(failed_append.pooled_tables(), 1);

    let mut retry = W::Writer::from((service, &mut rejected_store, &shape, room));
    retry.row(&[59.into(), 61.into()]);
    assert_eq!(retry.finish_lazy_table(Ok(())).unwrap(), [[59, 61]]);
    assert_eq!(rejected_store.pooled_tables(), 0);
}
