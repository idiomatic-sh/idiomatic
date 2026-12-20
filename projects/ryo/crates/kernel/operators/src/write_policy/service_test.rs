//! A lazy fill must charge the chosen recorder exactly once.
use super::interface::WritePolicyServicePort;
use crate::fact_selection::interface::FactSelectionServicePort as _;
use crate::run::service_test::Calls;
use crate::test_tables::Store;
use crate::worker_write::interface::WorkerWriteServicePort as _;
use crate::worker_write::types::WordBindingSlot;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::types::{CellKind, CellWord, WordRenumbering};
use ryo_table::table_fill::interface::TableFillServicePort as _;

#[test]
fn first_binding_records_the_selected_worker_and_extent() {
    let kit = Recorder::default();
    check(&super::factory::new(kit.clone()));
    assert_eq!(kit, Calls("operators.worker.bind_words", 1));
    let snapshot = kit.snapshot().expect("word binding completed");
    let point =
        &snapshot.threads[&std::thread::current().id()].points["operators.worker.bind_words"];
    assert_eq!(point.counts["rows_in"], 3);
}
fn check<W>(service: &W)
where
    W: WritePolicyServicePort<Kit = Recorder>,
{
    let mut store = Store::<false>::default();
    let mut writer = W::Writer::from((service, &mut store));
    let shape = crate::run::service_test::worker_shape(&[("name", CellKind::Symbol)]);
    let layout = writer.prepare(&shape);
    let mut fill = writer.write_filled(&layout);
    fill.column(vec![1.into(), 0.into(), 1.into()].into());
    let slot = FillWriterServicePort::filled(fill).expect("one column");
    assert_eq!(writer.raw(&slot).rows(), 3.into());
    assert!(matches!(
        writer.reborrow().word_slot(&slot),
        WordBindingSlot::Vacant(_)
    ));
    assert_eq!(service.observer(), &Calls("operators.worker.bind_words", 0));
    let WordBindingSlot::Vacant(write) = writer.reborrow().word_slot(&slot) else {
        panic!("abandoned loan must not consume the slot")
    };
    let table = crate::kernel_fixture::tables(Off);
    write(table.word_map(
        WordRenumbering(&[29.into(), 53.into()]),
        table.reserved_words(CellWord::from(99)),
    ));
    assert!(matches!(
        writer.reborrow().word_slot(&slot),
        WordBindingSlot::Bound
    ));
    assert_eq!(writer.bound(&slot).rows_as_words(), [[53], [29], [53]]);
}

#[test]
fn lazy_fill_charges_the_provider_policy_even_when_the_frame_observer_differs() {
    let frame = Recorder::default();
    let nested = Recorder::default();
    let owner = crate::frame_owner::factory::new(
        Store::<false>::default(),
        frame.clone(),
        super::factory::new,
    );
    let facts = crate::fact_selection::factory::new(nested.clone(), super::factory::new);
    check(facts.writes());
    assert_eq!(nested, Calls("operators.worker.bind_words", 1));
    assert_eq!(frame, Calls("operators.worker.bind_words", 0));
    drop(owner);
}
