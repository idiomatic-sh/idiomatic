//! First-read retries and invalidation belong to the frame.
use super::interface::FillAccountingServicePort as _;
use crate::fact_reader::types::FactSource;
use crate::fact_selection::service::FactSelectionService;
use crate::frame_owner::types::FrameLoan;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::prepare::types::PreparedProgram;
use crate::run::types::{
    EmptyRelationMask, FactRows, FileBuffers, KnownStop, OverflowEpoch, StopEpoch,
};
use crate::stops::types::StopAnswer;
use crate::test_dispatch;
use crate::test_operations;
use crate::test_tables::{Store, TestTable};
use instrumentation::Off;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use std::cell::OnceCell;

#[test]
fn refused_acquisition_can_retry_and_empty_overflow_invalidates_the_stop_memo_once() {
    let mut work = test_operations::workload(OperatorName::Words, 2, Off).unwrap();
    let mut frame = FileBuffers::from(Store::<false>::default());
    let program = PreparedProgram::default();
    let shape = test_dispatch::numeric_shape(1);
    let source = FactSource {
        program: &program,
        relation: 64.into(),
        shape: &shape,
    };
    let slot = OnceCell::new();
    assert!(matches!(
        FactSelectionService::from((
            &crate::fact_selection::factory::new(Off, crate::write_policy::factory::new),
            FrameLoan(&mut frame),
            &mut work.input,
            &mut work.context
        ))
        .read_new_fact(
            source,
            &slot,
            FactRows::Refused(OperatorFault::WrongBinding)
        ),
        Err(OperatorFault::WrongBinding)
    ));
    assert!(slot.get().is_none());
    assert!(frame.scratch.fills.0.contains(&source.relation));
    assert_eq!(frame.scratch.pending_loans, [source.relation]);
    frame.scratch.known_epoch = StopEpoch(u32::MAX);
    frame.scratch.empty_fills_overflow = OverflowEpoch(u16::MAX);
    frame.scratch.known.push(KnownStop {
        epoch: StopEpoch(1),
        seen_empty_mask: EmptyRelationMask(0),
        seen_overflow: OverflowEpoch(0),
        answer: StopAnswer::Empty,
    });
    let empty = TestTable::from_rows(&shape, &[]);
    let reader = FactSelectionService::from((
        &crate::fact_selection::factory::new(Off, crate::write_policy::factory::new),
        FrameLoan(&mut frame),
        &mut work.input,
        &mut work.context,
    ))
    .read_new_fact(source, &slot, FactRows::Lent(empty.clone()))
    .unwrap();
    assert_eq!(usize::from(reader.rows()), 0);
    assert!(frame.scratch.fills.0.contains(&source.relation));
    assert_eq!(frame.scratch.pending_loans.len(), 0);
    assert_eq!(frame.scratch.known[0].epoch, StopEpoch(0));
    assert_eq!(frame.scratch.known_epoch, StopEpoch(1));
    assert_eq!(frame.scratch.empty_fills_overflow, OverflowEpoch(0));
    let another = OnceCell::new();
    let _reader = FactSelectionService::from((
        &crate::fact_selection::factory::new(Off, crate::write_policy::factory::new),
        FrameLoan(&mut frame),
        &mut work.input,
        &mut work.context,
    ))
    .read_new_fact(source, &another, FactRows::Lent(empty))
    .unwrap();
    assert_eq!(frame.scratch.empty_fills_overflow, OverflowEpoch(0));
}

#[test]
fn an_invalid_shape_does_not_hide_a_later_empty_relation() {
    let mut work = test_operations::workload(OperatorName::Words, 2, Off).unwrap();
    let mut frame = FileBuffers::from(Store::<false>::default());
    let program = PreparedProgram::default();
    let expected = test_dispatch::numeric_shape(1);
    let source = FactSource {
        program: &program,
        relation: 3.into(),
        shape: &expected,
    };
    let invalid = TestTable::from_rows(&test_dispatch::numeric_shape(2), &[]);
    let refused = OnceCell::new();
    assert!(matches!(
        FactSelectionService::from((
            &crate::fact_selection::factory::new(Off, crate::write_policy::factory::new),
            FrameLoan(&mut frame),
            &mut work.input,
            &mut work.context
        ))
        .read_new_fact(source, &refused, FactRows::Lent(invalid)),
        Err(OperatorFault::ShapeMismatch)
    ));
    assert!(frame.scratch.fills.0.contains(&source.relation));
    assert_eq!(frame.scratch.pending_loans, [source.relation]);
    assert_eq!(frame.scratch.empty_fills_mask.0, 0);
    // A mismatched table consumed its loan slot. The next demand owns a fresh slot.
    let next = OnceCell::new();
    let result = FactSelectionService::from((
        &crate::fact_selection::factory::new(Off, crate::write_policy::factory::new),
        FrameLoan(&mut frame),
        &mut work.input,
        &mut work.context,
    ))
    .read_new_fact(
        source,
        &next,
        FactRows::Lent(TestTable::from_rows(&expected, &[])),
    )
    .unwrap();
    assert_eq!(usize::from(result.rows()), 0);
    assert!(frame.scratch.fills.0.contains(&source.relation));
    assert_eq!(frame.scratch.empty_fills_mask.0, 1_u64 << 3_u32);
    assert_eq!(frame.scratch.known_epoch, StopEpoch(1));
}
