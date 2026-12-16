//! Proof of the sub-concept's interface role.
use super::interface::FactReaderServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::run::concepts::input_store::interface::InputStoreServicePort;
use crate::run::concepts::inputs::types::FactSource;
use crate::run::interface::RunServicePort as _;
use crate::run::types::TestFrame;
use crate::test_tables::Store;
use crate::{test_dispatch, test_operations};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use std::cell::OnceCell;

#[test]
fn refused_fill_keeps_the_slot_open_and_a_successful_retry_is_cached() {
    let mut work = test_operations::workload(OperatorName::Words, 2, Off).unwrap();
    let kit = Recorder::default();
    let TestFrame { buffers, .. } = work.worker.split_frame();
    let relation = 0.into();
    let shape = test_dispatch::numeric_shape(usize::from(work.input.tables[0].width()));
    let source = FactSource {
        program: &work.plan,
        relation,
        shape: &shape,
    };
    let slot = OnceCell::new();
    work.input.fail_next_fill = true;
    let refused = <Store as InputStoreServicePort>::Facts::from((
        &kit,
        &mut *buffers,
        &mut work.input,
        &mut work.context,
    ))
    .read_fact(source, &slot);
    assert_eq!(
        refused.err(),
        Some(OperatorFault::Fill(
            String::from("relation provider refused").into()
        ))
    );
    assert!(!buffers.scratch.fills.contains(&relation));
    assert!(slot.get().is_none());
    let retry = <Store as InputStoreServicePort>::Facts::from((
        &kit,
        &mut *buffers,
        &mut work.input,
        &mut work.context,
    ))
    .read_fact(source, &slot)
    .unwrap();
    assert_eq!(usize::from(retry.rows()), 2);
    assert!(slot.get().is_some());
    assert!(buffers.scratch.fills.contains(&relation));
    work.input.fail_next_fill = true;
    let fresh = OnceCell::new();
    let cached = <Store as InputStoreServicePort>::Facts::from((
        &kit,
        &mut *buffers,
        &mut work.input,
        &mut work.context,
    ))
    .read_fact(source, &fresh)
    .unwrap();
    assert_eq!(usize::from(cached.rows()), 2);
    assert!(work.input.fail_next_fill);
    let snapshot = kit.snapshot().expect("all fill spans closed");
    let point = &snapshot.threads[&std::thread::current().id()].points["operators.fill"];
    assert_eq!(point.calls, 2);
    assert_eq!(point.counts["rows_out"], 2);
}
