//! A refused column mapping leaves both readers available to a later probe.
use super::super::{FIRST, SECOND, THIRD};
use crate::kernels::concepts::execute::schema::AntiPhase;
use crate::kernels::concepts::keyed::schema::RestrictedTarget;
use crate::kernels::concepts::restricted::interface::RestrictedServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::run::types::FileBuffers;
use crate::test_tables::{Store, TestTable};
use crate::{test_kernels, test_operations};
use instrumentation::Off;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::ops::Index;

#[test]
fn restricted_union_deduplicates_overlap_and_keeps_the_second_input() {
    let owner = test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let shape = test_operations::schema();
    let left = TestTable::from_rows(&shape, &[FIRST, SECOND]);
    let right = TestTable::from_rows(&shape, &[SECOND, THIRD]);
    check(
        &mut crate::kernels::concepts::restricted::service_test::open(
            &crate::kernels::concepts::restricted::factory::new(Off),
            &owner,
            &mut buffers,
            &[left.reader(), right.reader()],
        ),
    );
    assert_eq!(u64::from(buffers.scratch.counts.step_runs), 1);
}

fn check(service: &mut impl RestrictedServicePort<Store>) {
    let union = test_operations::workload(OperatorName::Union, 2, Off).unwrap();
    let id = union.node;
    let node = Index::index(union.plan.as_ref(), id);
    let shape = test_operations::schema();
    let requested = TestTable::from_rows(&shape, &[SECOND, THIRD]);
    let target = || RestrictedTarget {
        id,
        node,
        column: 3.into(),
        keys: Store::<false>::default().each_key(&requested, 3.into()),
    };
    let mapping = (0..10_u32).map(ColumnNumber::from).collect::<Vec<_>>();
    assert_eq!(
        service.apply_union_probe(target(), &mapping[..3]),
        Err(OperatorFault::ShapeMismatch)
    );
    assert_eq!(
        service.apply_union_probe(target(), &mapping),
        Ok(AntiPhase::Unwind {
            current: Some(TestTable::from_rows(&shape, &[SECOND, THIRD]))
        })
    );
}
