//! Table storage belongs to the worker across successful and refused probes.
use super::interface::RestrictedServicePort;
use crate::kernels::concepts::execute::schema::AntiPhase;
use crate::kernels::concepts::keyed::schema::PendingAntiStack;
use crate::kernels::concepts::keyed::schema::{PendingAnti, RestrictedTarget};
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::restricted_binding::interface::RestrictedBindingServicePort;
use crate::kernels::concepts::restricted_worker::interface::RestrictedWorkerServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::operands::types::FileDomain;
use crate::operator_catalog::concepts::output_binding::interface::OutputBindingServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, OperatorName};
use crate::run::types::FileBuffers;
use crate::test_kernels::PriorTrace;
use crate::test_tables::{PORTS, PortCall, Store, TestTable};
use crate::{test_kernels, test_operations};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::Shape;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::ops::Index;
use std::sync::Arc;
use std::thread;

fn check_missing_right(
    mut service: impl RestrictedServicePort<Store<true>>,
    shape: &Shape,
    frame: PendingAnti<'_, Store<true>>,
) {
    let node = frame.id;
    let address = Arc::as_ptr(frame.left.as_ref()).addr();
    let _prior = PriorTrace(PORTS.replace(Some(Vec::new())));
    assert_eq!(
        service.unwind_anti_frame(frame),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        PORTS.take().expect("active trace"),
        vec![PortCall::Release(address)]
    );
    assert_eq!(
        service.empty_table_of(node, shape),
        Ok(TestTable::from_rows(shape, &[]))
    );
}

#[test]
fn refusing_an_unavailable_right_releases_the_left_and_keeps_the_worker_usable() {
    let anti = test_operations::workload(OperatorName::Antijoin, 3, Off).unwrap();
    let node = Index::index(anti.plan.as_ref(), anti.node);
    let OperatorCall::Antijoin(args) = &node.call else {
        panic!("expected antijoin")
    };
    let left = anti.input.tables[0].clone();
    let frame = PendingAnti {
        id: anti.node,
        node,
        args,
        left,
    };
    let kit = Recorder::default();
    let owner = test_kernels::worker(crate::kernel_fixture::symbols(Off), kit.clone());
    let mut buffers = FileBuffers::from(Store::<true>::default());
    check_missing_right(
        open(
            &crate::kernels::concepts::restricted::factory::new(kit.clone()),
            &owner,
            &mut buffers,
            &[],
        ),
        &node.shape,
        frame,
    );
    let snap = kit.snapshot().unwrap();
    let point = &snap.threads[&thread::current().id()].points["ryo_operators::kernels::concepts::restricted::service::empty_table_of"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.outcomes["Succeeded"], 1);
}

// Probe must keep the exact bound arguments. Unwind distinguishes declining the
// optimization from returning a materialized result, even when it has no rows.
impl PartialEq for AntiPhase<'_, Store> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Probe { owner, args },
                Self::Probe {
                    owner: id,
                    args: bound,
                },
            ) => owner == id && std::ptr::eq(*args, *bound),
            (Self::Unwind { current }, Self::Unwind { current: expected }) => current == expected,
            _ => false,
        }
    }
}

const FIRST: &[u64] = &[10, 0, 1, 3, 0, 1, 7, 0, 0, 10];
const SECOND: &[u64] = &[11, 0, 1, 4, 1, 1, 7, 0, 0, 11];
const THIRD: &[u64] = &[12, 0, 1, 5, 2, 1, 7, 0, 0, 12];

#[test]
fn probe_descends_only_for_a_nonempty_proper_subset() {
    let owner = test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let right = TestTable::from_rows(&test_operations::schema(), &[FIRST, SECOND]);
    check(&mut open(
        &crate::kernels::concepts::restricted::factory::new(Off),
        &owner,
        &mut buffers,
        &[right.reader()],
    ));
    assert_eq!(u64::from(buffers.scratch.counts.step_runs), 2);
}

fn check(service: &mut impl RestrictedServicePort<Store>) {
    let anti = test_operations::workload(OperatorName::Antijoin, 3, Off).unwrap();
    let id = anti.node;
    let node = Index::index(anti.plan.as_ref(), id);
    let OperatorCall::Antijoin(args) = &node.call else {
        panic!("expected antijoin")
    };
    let rows = test_operations::workload(OperatorName::Rows, 1, Off).unwrap();
    let invalid = Index::index(rows.plan.as_ref(), rows.node);
    let shape = test_operations::schema();
    let source = TestTable::from_rows(&shape, &[FIRST, THIRD]);
    let target = |producer, keys: &[&[u64]]| RestrictedTarget {
        id,
        node: producer,
        column: 3.into(),
        keys: Store::<false>::default().each_key(&TestTable::from_rows(&shape, keys), 3.into()),
    };
    let mut stack = PendingAntiStack(Vec::new());
    assert_eq!(
        service.apply_anti_probe(target(invalid, &[FIRST]), args, &mut stack),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        service.apply_anti_probe(target(node, &[FIRST, SECOND]), args, &mut stack),
        Ok(AntiPhase::Unwind { current: None })
    );
    assert_eq!(
        service.apply_anti_probe(target(node, &[THIRD]), args, &mut stack),
        Ok(AntiPhase::Unwind {
            current: Some(TestTable::from_rows(&shape, &[]))
        })
    );
    assert!(stack.0.is_empty());
    assert_eq!(
        service.apply_anti_probe(target(node, &[SECOND]), args, &mut stack),
        Ok(AntiPhase::Probe { owner: id, args })
    );
    let frame = stack.0.pop().unwrap();
    assert!(stack.0.is_empty());
    assert_eq!(frame.id, id);
    assert!(std::ptr::eq(frame.node, node));
    assert!(std::ptr::eq(frame.args, args));
    assert_eq!(frame.left, TestTable::from_rows(&shape, &[SECOND]));
    assert_eq!(
        service.unwind_anti_frame(PendingAnti {
            id,
            node: invalid,
            args,
            left: source.clone()
        }),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        service.unwind_anti_frame(frame),
        Ok(TestTable::from_rows(&shape, &[]))
    );
    assert_eq!(
        service.finish_restricted_anti(id, invalid, args, &source, FileDomain::General),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        service.finish_restricted_anti(id, node, args, &source, FileDomain::General),
        Ok(TestTable::from_rows(&shape, &[THIRD]))
    );
    assert_eq!(
        service.empty_table_of(id, &shape),
        Ok(TestTable::from_rows(&shape, &[]))
    );
}

mod union;

/// Exercise the same selected session constructor as the kernel worker.
pub(crate) fn open<'a, 'input, O, S, T>(
    policy: &'a T,
    owner: &'a O,
    buffers: &'a mut FileBuffers<S>,
    inputs: &'a [S::Reader<'input>],
) -> T::Session<'a, 'input, O, S>
where
    T: RestrictedBindingServicePort,
    'input: 'a,
    O: PairedBindingServicePort
        + OutputBindingServicePort
        + ObservationServicePort
        + RestrictedWorkerServicePort
        + 'a,
    S: Tables + 'input,
{
    T::Session::from((policy, owner, buffers, inputs))
}
