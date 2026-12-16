//! Primary reads count each open once, even across multiple readiness checks.
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::kernel_inputs::interface::KernelInputsServicePort;
use crate::kernels::service_test;
use crate::operator_catalog::errors::OperatorFault;
use crate::test_tables::Store;
use instrumentation::Off;
use ryo_table::stored_read::interface::StoredReadServicePort;
use std::cell::OnceCell;

#[test]
fn count_once_and_consume_once() {
    let mut work = super::super::projection(&[&[3], &[8], &[3]]);
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = super::super::evaluation(&mut work, &slots);
    let owner = service_test::worker(ryo_symbols::factory::new(Off), Off);
    check(&mut super::super::super::factory::new(&owner, &mut frame));
}

fn check<'scope, 'r>(
    service: &mut (
             impl KernelExecutionServicePort<'scope, 'r, Store = Store>
             + KernelInputsServicePort<'r, Store, Off>
         ),
) {
    let node = service.frame().node;
    let mut state = super::super::pending();
    assert_eq!(service.frame().rows_in, 0_u64.into());
    assert_eq!(
        service.ensure_primary(node, 1.into(), &mut state),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        service.ensure_nonempty_primary(node, 1.into(), &mut state),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(service.ensure_primary(node, 0.into(), &mut state), Ok(None));
    assert_eq!(
        service.ensure_nonempty_primary(node, 0.into(), &mut state),
        Ok(None)
    );
    assert_eq!(service.frame().rows_in, 3_u64.into());
    assert_eq!(
        service.take_primary().map(|reader| reader.rows()),
        Ok(3_usize.into())
    );
    assert_eq!(
        service.take_primary().map(|reader| reader.rows()),
        Err(OperatorFault::MissingInput)
    );
    let slot = OnceCell::new();
    assert_eq!(
        service
            .pull_ready(node, 1.into(), &slot)
            .map(|reader| reader.rows()),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        service
            .pull_ready(node, 0.into(), &slot)
            .map(|reader| reader.rows()),
        Ok(3_usize.into())
    );
    assert_eq!(service.frame().rows_in, 6_u64.into());
    assert_eq!(
        slot.get().unwrap().rows_as_words(),
        [vec![3], vec![8], vec![3]]
    );
    let slots = [const { OnceCell::new() }; 2];
    assert_eq!(
        service.pull_all(node, &slots[..1]).map(|readers| readers
            .iter()
            .map(StoredReadServicePort::rows)
            .collect::<Vec<_>>()),
        Ok(vec![3_usize.into()])
    );
    assert_eq!(service.frame().rows_in, 9_u64.into());
    let extra = [const { OnceCell::new() }; 2];
    assert_eq!(
        service.pull_all(node, &extra).unwrap_err(),
        OperatorFault::MissingInput
    );
    // Reading the first input succeeded and counts toward work performed.
    // The missing second input must not be filled or counted.
    assert_eq!(service.frame().rows_in, 12_u64.into());
    assert_eq!(
        extra[0].get().unwrap().rows_as_words(),
        [vec![3], vec![8], vec![3]]
    );
    assert!(extra[1].get().is_none());
}
