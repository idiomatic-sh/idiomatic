//! Proof of the sub-concept's interface role.
use super::interface::FactReaderServicePort as _;
use crate::fact_reader::types::FactSource;
use crate::fact_selection::interface::FactSelectionServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::run::interface::RunServicePort as _;
use crate::run::types::TestFrame;
use crate::{test_dispatch, test_operations};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use std::cell::OnceCell;

#[test]
fn refused_fill_keeps_the_slot_open_and_a_successful_retry_is_cached() {
    check(&crate::fact_selection::factory::new(
        Recorder::default(),
        crate::write_policy::factory::new,
    ));
}
fn check<F>(selection: &F)
where
    F: FactSelectionServicePort<Kit = Recorder>,
{
    let mut work = test_operations::workload(OperatorName::Words, 2, Off).unwrap();
    let kit = selection.observer();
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
    let refused = F::Session::from((
        selection,
        FrameLoan(&mut *buffers),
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
    assert!(!buffers.scratch.fills.0.contains(&relation));
    assert!(slot.get().is_none());
    let retry = F::Session::from((
        selection,
        FrameLoan(&mut *buffers),
        &mut work.input,
        &mut work.context,
    ))
    .read_fact(source, &slot)
    .unwrap();
    assert_eq!(usize::from(retry.rows()), 2);
    assert!(slot.get().is_some());
    assert!(buffers.scratch.fills.0.contains(&relation));
    work.input.fail_next_fill = true;
    let fresh = OnceCell::new();
    let cached = F::Session::from((
        selection,
        FrameLoan(&mut *buffers),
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
