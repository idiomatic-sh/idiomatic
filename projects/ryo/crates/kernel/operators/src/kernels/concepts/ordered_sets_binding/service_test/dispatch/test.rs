//! Nonempty operations share one prepared slot but publish independent, ordered answers.
use super::super::super::interface::{
    OrderedAlignedSetsServicePort as _, OrderedAntiOwnedServicePort as _,
    OrderedPairSetsServicePort as _, OrderedSetsBindingServicePort, OrderedUnionServicePort as _,
};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort as _;
use crate::kernels::concepts::ordered_sets::types::RightAccess;
use crate::kernels::types::Evaluation;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::collections::operators::base::types::BaseWriter;
use crate::operator_catalog::collections::operators::rows::types::RowsWriter;
use crate::operator_catalog::collections::operators::union::types::{UnionSource, UnionWriter};
use crate::operator_catalog::concepts::output_binding::{
    self,
    interface::{OutputBindingServicePort, OutputPolicies},
};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, OperatorName};
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::service_test::{Calls, ScanRecorder};
use crate::run::types::{NodeTable, TableHandle};
use crate::steps::types::PlanNodeId;
use crate::test_operations;
use crate::test_tables::{Store, TestTable};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::types::RowHit;
use std::cell::OnceCell;

const BIND: &str = "ryo_operators::kernels::concepts::ordered_sets_binding::service::bind_sets";
const ROWS: &str = "ryo_operators::operator_catalog::collections::operators::rows::item::run";
const UNION: &str =
    "ryo_operators::operator_catalog::collections::operators::union::item::union_many";

#[test]
fn fresh_loans_reuse_the_injected_set_and_output_workers() {
    let sets = Recorder::default();
    let writes = Recorder::default();
    check(&super::super::super::factory::new(
        ScanRecorder {
            scope: "sets",
            events: sets.clone(),
        },
        crate::run_factory::paired_columns(Off),
        crate::run::concepts::writers::factory::new(Off),
        output_binding::factory::new(
            ScanRecorder {
                scope: "outputs",
                events: writes.clone(),
            },
            BaseWriter::default(),
            RowsWriter::default(),
            UnionWriter::default(),
        ),
    ));
    assert_eq!(writes, Calls(BIND, 0));
    assert_eq!(writes, Calls(ROWS, 1));
    assert_eq!(writes, Calls(UNION, 1));
    assert_eq!(sets, Calls(ROWS, 0));
    assert_eq!(sets, Calls(UNION, 0));
}

fn check<B>(worker: &B)
where
    B: OrderedSetsBindingServicePort<
            Outputs: OutputBindingServicePort<
                OutputPolicy = OutputPolicies<ScanRecorder, BaseWriter, RowsWriter, UnionWriter>,
            >,
        > + ObservationServicePort<Kit = ScanRecorder>,
{
    let mut work = test_operations::workload(OperatorName::Rows, 4, Off).unwrap();
    let kernels = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let rows = kernels
        .prepare(
            &work.plan,
            work.node,
            &[],
            &[],
            &mut work.context.dictionary,
        )
        .unwrap();
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = super::super::prepared_frame(&mut work, &slots);
    let mark = frame.buffers.scratch.temporaries.len();
    let literal = &frame.program.as_ref()[frame.node];
    let shape = &literal.shape;
    let first = PlanNodeId::from(0);
    let merge = super::super::text_binding(OperatorName::Union, shape);
    let union = &merge.as_ref()[first];
    let merged = union.binding.as_deref().unwrap();
    let left = TestTable::from_rows(shape, &[&[3], &[1], &[4]]);
    let right = TestTable::from_rows(shape, &[&[1], &[2]]);
    let sources = [
        UnionSource {
            input: 0.into(),
            reader: left.reader(),
        },
        UnionSource {
            input: 1.into(),
            reader: right.reader(),
        },
    ];
    assert_eq!(
        worker.outputs().output_policy().observer.events,
        Calls(UNION, 0)
    );
    assert_eq!(
        B::UnionSession::from((worker.set_policy(), (&mut frame, sources.as_slice())))
            .union_many(union, &rows),
        Err(OperatorFault::Unbound)
    );
    assert!(matches!(frame.output, NodeTable::Absent));
    assert_eq!(
        B::UnionSession::from((worker.set_policy(), (&mut frame, sources.as_slice())))
            .union_many(union, merged),
        Ok(())
    );
    assert_eq!(
        worker.outputs().output_policy().observer.events,
        Calls(UNION, 1)
    );
    assert_eq!(published(&frame.output), [[3], [1], [4], [2]]);
    super::super::release_output(&mut frame, mark);
    assert_eq!(worker.operation_observer().events, Calls(BIND, 2));
    check_membership(worker, &mut frame, &rows, &left, right);
    assert_eq!(worker.operation_observer().events, Calls(BIND, 9));
    check_pairs(worker, &mut frame);
    assert_eq!(worker.operation_observer().events, Calls(BIND, 16));
    assert_eq!(
        B::Session::from((worker.set_policy(), &mut frame)).rows(merged),
        Err(OperatorFault::Unbound)
    );
    assert!(matches!(frame.output, NodeTable::Absent));
    assert_eq!(
        B::Session::from((worker.set_policy(), &mut frame)).rows(&rows),
        Ok(())
    );
    assert_eq!(published(&frame.output), [[1], [2], [3], [4]]);
    super::super::release_output(&mut frame, mark);
    assert_eq!(
        worker.outputs().output_policy().observer.events,
        Calls(ROWS, 1)
    );
    assert_eq!(worker.operation_observer().events, Calls(BIND, 18));
}

fn check_membership<B, D, P, R>(
    worker: &B,
    frame: &mut Evaluation<'_, D, Store, P, R>,
    rows: &PreparedStep,
    left: &TestTable,
    right: TestTable,
) where
    B: OrderedSetsBindingServicePort,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    let mark = frame.buffers.scratch.temporaries.len();
    let literal = &frame.program.as_ref()[frame.node];
    let shape = &literal.shape;
    let first = PlanNodeId::from(0);
    let common = super::super::text_binding(OperatorName::Intersection, shape);
    let member = common.as_ref()[first].binding.as_deref().unwrap();
    let left_reader = left.reader();
    let right_reader = right.reader();
    assert_eq!(
        B::PairSession::from((
            worker.set_policy(),
            (&mut *frame, &left_reader, &right_reader)
        ))
        .membership(rows, RowHit::Hit),
        Err(OperatorFault::Unbound)
    );
    assert!(matches!(frame.output, NodeTable::Absent));
    assert_eq!(
        B::PairSession::from((
            worker.set_policy(),
            (&mut *frame, &left_reader, &right_reader)
        ))
        .membership(member, RowHit::Hit),
        Ok(())
    );
    assert_eq!(published(&frame.output), [[1]]);
    super::super::release_output(frame, mark);
    assert_eq!(
        B::PairSession::from((
            worker.set_policy(),
            (&mut *frame, &left_reader, &right_reader)
        ))
        .membership(member, RowHit::Miss),
        Ok(())
    );
    assert_eq!(published(&frame.output), [[3], [4]]);
    super::super::release_output(frame, mark);
    let anti = super::super::text_binding(OperatorName::Antijoin, shape);
    let excluded = &anti.as_ref()[first];
    let OperatorCall::Antijoin(args) = &excluded.call else {
        panic!("antijoin")
    };
    assert_eq!(
        B::PairSession::from((
            worker.set_policy(),
            (&mut *frame, &left_reader, &right_reader)
        ))
        .finish_antijoin(literal, args, RightAccess::ReaderOnly),
        Err(OperatorFault::MissingInput)
    );
    assert!(matches!(frame.output, NodeTable::Absent));
    assert_eq!(
        B::PairSession::from((
            worker.set_policy(),
            (&mut *frame, &left_reader, &right_reader)
        ))
        .finish_antijoin(excluded, args, RightAccess::ReaderOnly),
        Ok(())
    );
    assert_eq!(published(&frame.output), [[3], [4]]);
    super::super::release_output(frame, mark);
    assert_eq!(
        B::AntiOwnedSession::from((worker.set_policy(), (&mut *frame, &left_reader)))
            .finish_anti_owned(literal, args, right.clone()),
        Err(OperatorFault::MissingInput)
    );
    assert!(matches!(frame.output, NodeTable::Absent));
    assert_eq!(
        B::AntiOwnedSession::from((worker.set_policy(), (&mut *frame, &left_reader)))
            .finish_anti_owned(excluded, args, right),
        Ok(())
    );
    assert_eq!(published(&frame.output), [[3], [4]]);
    super::super::release_output(frame, mark);
}

fn check_pairs<B, D, P, R>(worker: &B, frame: &mut Evaluation<'_, D, Store, P, R>)
where
    B: OrderedSetsBindingServicePort,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    let mark = frame.buffers.scratch.temporaries.len();
    let literal = &frame.program.as_ref()[frame.node];
    let shape = &literal.shape;
    let first = PlanNodeId::from(0);
    let near = super::super::text_binding(OperatorName::AsOf, shape);
    let matched = super::super::text_binding(OperatorName::OrderedMatch, shape);
    let earlier = &near.as_ref()[first];
    let later = &matched.as_ref()[first];
    let OperatorCall::AsOf(as_of) = &earlier.call else {
        panic!("nearest")
    };
    let OperatorCall::OrderedMatch(ordered) = &later.call else {
        panic!("ordered")
    };
    // Only key 7 has an earlier partner. Only key 9 has a later partner.
    let fields = test_operations::schema();
    let origins = TestTable::from_rows(
        &fields,
        &[
            &[0, 0, 0, 7, 10, 3, 0, 0, 0, 0],
            &[1, 0, 0, 9, 15, 1, 0, 0, 0, 1],
        ],
    );
    let partners = TestTable::from_rows(
        &fields,
        &[
            &[2, 0, 0, 7, 5, 2, 0, 0, 0, 2],
            &[3, 0, 0, 9, 20, 4, 0, 0, 0, 3],
        ],
    );
    let (origin, partner) = (origins.reader(), partners.reader());
    assert_eq!(
        B::AlignedSession::from((worker.set_policy(), (&mut *frame, &origin, &partner)))
            .as_of(literal, as_of),
        Err(OperatorFault::ShapeMismatch)
    );
    assert!(matches!(frame.output, NodeTable::Absent));
    assert_eq!(
        B::AlignedSession::from((worker.set_policy(), (&mut *frame, &origin, &partner)))
            .as_of(earlier, as_of),
        Ok(())
    );
    assert_eq!(published(&frame.output), [[3]]);
    super::super::release_output(frame, mark);
    assert_eq!(
        B::AlignedSession::from((worker.set_policy(), (&mut *frame, &origin, &partner)))
            .ordered_match(literal, ordered),
        Err(OperatorFault::ShapeMismatch)
    );
    assert!(matches!(frame.output, NodeTable::Absent));
    assert_eq!(
        B::AlignedSession::from((worker.set_policy(), (&mut *frame, &origin, &partner)))
            .ordered_match(later, ordered),
        Ok(())
    );
    assert_eq!(published(&frame.output), [[1]]);
    super::super::release_output(frame, mark);
    assert_eq!(
        B::AlignedSession::from((worker.set_policy(), (&mut *frame, &origin, &partner)))
            .run_paired(literal),
        Err(OperatorFault::WrongOperation)
    );
    assert!(matches!(frame.output, NodeTable::Absent));
    assert_eq!(
        B::AlignedSession::from((worker.set_policy(), (&mut *frame, &origin, &partner)))
            .run_paired(earlier),
        Ok(())
    );
    assert_eq!(published(&frame.output), [[3]]);
    super::super::release_output(frame, mark);
    assert_eq!(
        B::AlignedSession::from((worker.set_policy(), (&mut *frame, &origin, &partner)))
            .run_paired(later),
        Ok(())
    );
    assert_eq!(published(&frame.output), [[1]]);
    super::super::release_output(frame, mark);
}
fn published(output: &NodeTable<TableHandle<TestTable>>) -> Vec<Vec<u64>> {
    let NodeTable::Materialized(TableHandle::Owned(table)) = output else {
        panic!("ordered operation did not publish its owned table")
    };
    table.rows_as_words()
}
