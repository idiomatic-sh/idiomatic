//! Observe a provider binding through the public worker write contract.
use crate::tables::Store;
use instrumentation::{Off, recording::Recorder};
use ryo_operators::worker_write::{interface::WorkerWriteServicePort as _, types::WordBindingSlot};
use ryo_operators::write_policy::{factory, interface::WritePolicyServicePort};
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ShapeColumn, WordRenumbering};
use ryo_table::table_fill::interface::TableFillServicePort as _;

#[test]
fn recorder_follows_the_writer_across_a_reborrow() {
    let kit = Recorder::default();
    check(&factory::new(kit.clone()));
    let snapshot = kit.snapshot().expect("recorded binding");
    let event =
        &snapshot.threads[&std::thread::current().id()].points["operators.worker.bind_words"];
    assert_eq!(event.calls, 1);
    assert_eq!(event.counts["rows_in"], 2);
}

fn check<W>(policy: &W)
where
    W: WritePolicyServicePort,
{
    let mut store = Store::<false>::default();
    let mut writer = W::Writer::from((policy, &mut store));
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let prepared = writer.prepare(&shape);
    let mut fill = writer.write_filled(&prepared);
    fill.column(vec![1.into(), 0.into()]);
    let slot = FillWriterServicePort::filled(fill).expect("one column");
    assert_eq!(writer.raw(&slot).rows(), 2.into());
    let WordBindingSlot::Vacant(write) = writer.reborrow().word_slot(&slot) else {
        panic!("new slot already occupied")
    };
    let table = crate::kernel_fixture::tables(Off);
    write(table.word_map(
        WordRenumbering(&[7.into(), 11.into()]),
        table.reserved_words(CellWord::from(99)),
    ));
    assert_eq!(writer.bound(&slot).rows_as_words(), [[11], [7]]);
    assert!(matches!(writer.word_slot(&slot), WordBindingSlot::Bound));
}
