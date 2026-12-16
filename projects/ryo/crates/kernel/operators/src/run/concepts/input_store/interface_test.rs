//! Proof of the sub-concept's interface role.
use super::interface::InputStoreServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::PreparedProgram;
use crate::run::concepts::inputs::types::FactSource;
use crate::run::types::{
    EmptyRelationMask, FactRows, FileBuffers, KnownStop, OverflowEpoch, StopEpoch,
};
use crate::stops::types::StopAnswer;
use crate::test_dispatch;
use crate::test_tables::{Store, TestTable};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use std::cell::OnceCell;

#[test]
fn refused_acquisition_can_retry_and_empty_overflow_invalidates_the_stop_memo_once() {
    let FileBuffers {
        mut store,
        mut scratch,
    } = FileBuffers::from(Store::<false>::default());
    let program = PreparedProgram::default();
    let shape = test_dispatch::numeric_shape(1);
    let source = FactSource {
        program: &program,
        relation: 64.into(),
        shape: &shape,
    };
    let slot = OnceCell::new();
    assert!(matches!(
        store.read_new_fact(
            &mut scratch,
            source,
            &slot,
            FactRows::Refused(OperatorFault::WrongBinding)
        ),
        Err(OperatorFault::WrongBinding)
    ));
    assert!(slot.get().is_none());
    assert!(scratch.fills.contains(&source.relation));
    assert_eq!(scratch.pending_loans, [source.relation]);
    scratch.known_epoch = StopEpoch(u32::MAX);
    scratch.empty_fills_overflow = OverflowEpoch(u16::MAX);
    scratch.known.push(KnownStop {
        epoch: StopEpoch(1),
        seen_empty_mask: EmptyRelationMask(0),
        seen_overflow: OverflowEpoch(0),
        answer: StopAnswer::Empty,
    });
    let empty = TestTable::from_rows(&shape, &[]);
    let reader = store
        .read_new_fact(&mut scratch, source, &slot, FactRows::Lent(empty.clone()))
        .unwrap();
    assert_eq!(usize::from(reader.rows()), 0);
    assert!(scratch.fills.contains(&source.relation));
    assert_eq!(scratch.pending_loans.len(), 0);
    assert_eq!(scratch.known[0].epoch, StopEpoch(0));
    assert_eq!(scratch.known_epoch, StopEpoch(1));
    assert_eq!(scratch.empty_fills_overflow, OverflowEpoch(0));
    let another = OnceCell::new();
    let _reader = store
        .read_new_fact(&mut scratch, source, &another, FactRows::Lent(empty))
        .unwrap();
    assert_eq!(scratch.empty_fills_overflow, OverflowEpoch(0));
}

#[test]
fn an_invalid_shape_does_not_hide_a_later_empty_relation() {
    let FileBuffers {
        mut store,
        mut scratch,
    } = FileBuffers::from(Store::<false>::default());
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
        store.read_new_fact(&mut scratch, source, &refused, FactRows::Lent(invalid)),
        Err(OperatorFault::ShapeMismatch)
    ));
    assert!(scratch.fills.contains(&source.relation));
    assert_eq!(scratch.pending_loans, [source.relation]);
    assert_eq!(scratch.empty_fills_mask.0, 0);
    // A mismatched table consumed its loan slot. The next demand owns a fresh slot.
    let next = OnceCell::new();
    let result = store
        .read_new_fact(
            &mut scratch,
            source,
            &next,
            FactRows::Lent(TestTable::from_rows(&expected, &[])),
        )
        .unwrap();
    assert_eq!(usize::from(result.rows()), 0);
    assert!(scratch.fills.contains(&source.relation));
    assert_eq!(scratch.empty_fills_mask.0, 1_u64 << 3_u32);
    assert_eq!(scratch.known_epoch, StopEpoch(1));
}
