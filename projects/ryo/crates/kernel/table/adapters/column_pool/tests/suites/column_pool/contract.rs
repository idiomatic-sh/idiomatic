//! Pool behavior observed from an external caller.
use instrumentation::Off;
use ryo_table::column_pool::interface::ColumnPoolServicePort;
use ryo_table::table::types::CellWord;
use ryo_table::tables::types::WorkerShare;
#[test]
fn reuses_cleared_storage_and_charges_retained_buffers() {
    check(&ryo_column_pool::factory::new(Off));
}
#[cfg(test)]
fn check(pool: &impl ColumnPoolServicePort) {
    let share = pool.share(WorkerShare(2.into()));
    let worker = pool.for_share(&share);
    let mut batch = worker.list(1.into());
    worker.take(8.into(), 1.into(), &mut batch);
    let data = batch.0.first_mut().expect("one acquired column");
    data.push(CellWord::from(7_u64));
    let ptr = data.as_ptr();
    worker.give(batch);
    let mut reused = worker.list(1.into());
    worker.take(8.into(), 1.into(), &mut reused);
    let recycled = reused.0.first().expect("one reused column");
    assert_eq!(recycled.len(), 0, "recycled column is cleared");
    assert_eq!(ptr, recycled.as_ptr(), "storage is reused");
    worker.give(reused);
    let mut retained = worker.list(2.into());
    let charge = worker.take_retained(9.into(), 2.into(), &mut retained);
    assert_eq!(usize::from(charge), 18, "both columns are charged");
    let updated = worker.recharge_retained(charge, 22.into());
    assert_eq!(usize::from(updated), 22, "growth is charged");
    worker.give_retained(updated, retained);
}
