//! Execute ordered depth-first, subtree and worklist traversals.
use super::interface::{TraversalServicePort, TraversalSessionServicePort};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::kernels::concepts::execute::schema::{ExtraReaders, PrimaryReader};
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::physical_bindings::interface::PhysicalBindingsServicePort;
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort;
use crate::kernels::concepts::subtree_class_kernel::interface::SubtreeClassKernelServicePort as _;
use crate::kernels::concepts::traversal_binding::types::OrderedLoan;
use crate::kernels::concepts::traversal_binding::types::QueueLoan;
use crate::kernels::concepts::worklist_kernel::interface::WorklistKernelServicePort;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::concepts::ordered_dfs_kernel::interface::OrderedDfsKernelServicePort;
use crate::run::concepts::writers::interface::WritersServicePort;

use crate::operator_catalog::concepts::paired_columns::schema::WrittenStep;

use crate::operator_catalog::concepts::ordered_dfs_execution::interface::OrderedDfsExecutionServicePort as _;
use crate::operator_catalog::concepts::worklist_execution::interface::WorklistExecutionServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::OrderedDfsArguments;
use crate::operator_catalog::types::SubtreeClassArguments;
use crate::operator_catalog::types::WorklistArguments;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::BoundNode;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::concepts::writers::interface::WriterSessionServicePort as _;
use instrumentation::Instruments;
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _,
    table_write::interface::TableWriteServicePort as _,
    worker_tables::interface::WorkerTablesServicePort as Tables,
};
/// Ordered walk implementation selected by the worker's scan bindings.
type Ordered<S> = <S as ScanBindingsServicePort>::Ordered;
/// Propagation implementation selected by the same bindings.
type Worklist<S> = <S as ScanBindingsServicePort>::Worklist;

/// Paired reader binding installed for the physical scans.
type Paired<T> = <<T as PhysicalBindingsServicePort>::Scans as ScanBindingsServicePort>::Paired;

/// A worker holds its policies between steps. Each session borrows those policies and a single frame.
#[derive(Clone)]
pub(super) struct TraversalService<I, T = (), F = (), Primary = (), Extras = ()> {
    /// Supplied instrument kit.
    kit: I,
    /// Physical scans and writers selected by this worker.
    worker: T,
    /// Exclusive evaluation state for one invocation.
    frame: F,
    /// Primary reader opened by the pull loop.
    primary: Primary,
    /// Further physical readers in pull order.
    extras: Extras,
}
impl<I: Instruments> TraversalService<I> {
    /// Retain the recorder across operations.
    pub(super) const fn new(kit: I) -> Self {
        Self {
            kit,
            worker: (),
            frame: (),
            primary: (),
            extras: (),
        }
    }
}
impl<I: Instruments> TraversalServicePort for TraversalService<I> {
    type Policy = I;
    fn walk_policy(&self) -> &Self::Policy {
        &self.kit
    }
    type Session<'a, 'p, 'r, 'frame, T, D, S, P, R>
        = TraversalService<
        &'a I,
        &'a T,
        &'a mut Evaluation<'frame, D, S, P, R>,
        PrimaryReader<'a, S::Reader<'p>>,
        ExtraReaders<S::Reader<'r>>,
    >
    where
        Self: 'a,
        'p: 'a,
        'r: 'a,
        'frame: 'a,
        T: PhysicalBindingsServicePort + 'a,
        D: 'frame,
        S: Tables + 'frame + 'p + 'r,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
}

impl<'a, 'p, 'r, 'frame, I: Instruments, T, D, S, P, R>
    From<(
        &'a I,
        &'a T,
        &'a mut Evaluation<'frame, D, S, P, R>,
        Option<&'a S::Reader<'p>>,
        [Option<S::Reader<'r>>; 3],
    )>
    for TraversalService<
        &'a I,
        &'a T,
        &'a mut Evaluation<'frame, D, S, P, R>,
        PrimaryReader<'a, S::Reader<'p>>,
        ExtraReaders<S::Reader<'r>>,
    >
where
    'p: 'a,
    'r: 'a,
    'frame: 'a,
    T: PhysicalBindingsServicePort + 'a,
    D: 'frame,
    S: Tables + 'frame + 'p + 'r,
    P: PlanInputsServicePort<S> + 'frame,
    R: FileResourcesServicePort + 'frame,
{
    fn from(
        (policy, worker, frame, primary, extras): (
            &'a I,
            &'a T,
            &'a mut Evaluation<'frame, D, S, P, R>,
            Option<&'a S::Reader<'p>>,
            [Option<S::Reader<'r>>; 3],
        ),
    ) -> Self {
        Self {
            kit: policy,
            worker,
            frame,
            primary: PrimaryReader(primary),
            extras: ExtraReaders(extras),
        }
    }
}

impl<'a, 'p, 'r, 'frame, I: Instruments, T, D, S, P, R> TraversalSessionServicePort
    for TraversalService<
        &'a I,
        &'a T,
        &'a mut Evaluation<'frame, D, S, P, R>,
        PrimaryReader<'a, S::Reader<'p>>,
        ExtraReaders<S::Reader<'r>>,
    >
where
    'p: 'a,
    'r: 'a,
    'frame: 'a,
    T: PhysicalBindingsServicePort + 'a,
    D: 'frame,
    S: Tables + 'frame + 'p + 'r,
    P: PlanInputsServicePort<S> + 'frame,
    R: FileResourcesServicePort + 'frame,
{
    fn traverse(self, node: &BoundNode) -> Result<(), OperatorFault> {
        if let OperatorCall::OrderedDfs(args) = &node.call {
            self.ordered_dfs(node, args)
        } else if let OperatorCall::SubtreeClass(args) = &node.call {
            self.subtree_class(node, args)
        } else if let OperatorCall::Worklist(args) = &node.call {
            self.worklist(node, args)
        } else {
            Err(OperatorFault::WrongBinding)
        }
    }
}
impl<'a, 'p, 'r, 'frame, I: Instruments, T, D, S, P, R>
    TraversalService<
        &'a I,
        &'a T,
        &'a mut Evaluation<'frame, D, S, P, R>,
        PrimaryReader<'a, S::Reader<'p>>,
        ExtraReaders<S::Reader<'r>>,
    >
where
    'p: 'a,
    'r: 'a,
    'frame: 'a,
    T: PhysicalBindingsServicePort + 'a,
    D: 'frame,
    S: Tables + 'frame + 'p + 'r,
    P: PlanInputsServicePort<S> + 'frame,
    R: FileResourcesServicePort + 'frame,
{
    /// Enumerate the live subtrees and their equivalence classes over already-opened readers.
    fn subtree_class(
        self,
        node: &BoundNode,
        arguments: &SubtreeClassArguments,
    ) -> Result<(), OperatorFault> {
        let Some(input) = self.primary.0 else {
            return Err(OperatorFault::MissingInput);
        };
        let rest = match &self.extras.0 {
            [None, None, None] => None,
            [Some(edges), Some(nodes), Some(leaves)] => Some([edges, nodes, leaves]),
            _ => return Err(OperatorFault::MissingInput),
        };
        let worker = self.worker;
        let run = self.frame;
        let shapes = &node.source_shapes;
        let result = {
            let mut out = <T::Writers as WritersServicePort>::Session::from((
                worker.writers(),
                FrameLoan(&mut *run.buffers),
            ))
            .writer(run.node, input.rows())?;
            if let Some([edges, nodes, leaves]) = rest {
                <Paired<T> as PairedBindingServicePort>::Pair::from((
                    worker.scans().paired_columns().pair_policy(),
                    input,
                    edges,
                    [nodes, leaves],
                    &mut out,
                ))
                .write_subtree_class(arguments, shapes)?;
            }
            out.finish()
        };
        run.output = run.buffers.store.publish_output(
            crate::run::concepts::worker_output::types::WrittenTable::Materialized(result),
        );
        Ok(())
    }

    /// Visit the ordered depth-first frontier over already-opened readers.
    fn ordered_dfs(
        self,
        node: &BoundNode,
        arguments: &OrderedDfsArguments,
    ) -> Result<(), OperatorFault> {
        let worker = self.worker;
        let run = self.frame;
        let (Some(roots), [Some(edges), None, None]) = (self.primary.0, &self.extras.0) else {
            return Err(OperatorFault::MissingInput);
        };
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::ordered_dfs)).into(),
            || {
                let shapes = &node.source_shapes;
                let result = {
                    let mut out = <T::Writers as WritersServicePort>::Session::from((
                        worker.writers(),
                        FrameLoan(&mut *run.buffers),
                    ))
                    .writer(run.node, roots.rows())?;
                    {
                        let columns = <Paired<T> as PairedBindingServicePort>::Pair::from((
                            worker.scans().paired_columns().pair_policy(),
                            roots,
                            edges,
                            [],
                            &mut out,
                        ));
                        let loan =
                            OrderedLoan::from((columns, &mut run.buffers.scratch.ordered_walk));
                        let policy = worker.scans().ordered();
                        let mut traversal =
                            <Ordered<T::Scans> as OrderedDfsKernelServicePort>::Session::from((
                                policy, loan,
                            ));
                        traversal.run_ordered_dfs(
                            arguments,
                            shapes.first().ok_or(OperatorFault::MissingInput)?,
                            shapes.get(1).ok_or(OperatorFault::MissingInput)?,
                        )?;
                    }
                    out.finish()
                };
                run.output = run.buffers.store.publish_output(
                    crate::run::concepts::worker_output::types::WrittenTable::Materialized(result),
                );
                Ok(())
            },
        )
    }

    /// Propagate changes through the lattice until its work queue is empty.
    fn worklist(
        self,
        node: &BoundNode,
        arguments: &WorklistArguments,
    ) -> Result<(), OperatorFault> {
        let worker = self.worker;
        let run = self.frame;
        let shapes = &node.source_shapes;
        let positions = [
            WrittenStep::try_from((&arguments.written_inputs, arguments.from))?.ordinal,
            WrittenStep::try_from((&arguments.written_inputs, arguments.edges))?.ordinal,
            WrittenStep::try_from((&arguments.written_inputs, arguments.lattice))?.ordinal,
        ];
        let [Some(edges), Some(lattice), Some(roots)] = &self.extras.0 else {
            return Err(OperatorFault::MissingInput);
        };
        let result = {
            let mut out = <T::Writers as WritersServicePort>::Session::from((
                worker.writers(),
                FrameLoan(&mut *run.buffers),
            ))
            .writer(run.node, roots.rows())?;
            {
                let queue = &mut run.buffers.scratch.worklist;
                let columns = <Paired<T> as PairedBindingServicePort>::Pair::from((
                    worker.scans().paired_columns().pair_policy(),
                    roots,
                    edges,
                    [],
                    &mut out,
                ));
                let loan = QueueLoan::from((columns, lattice, queue));
                let policy = worker.scans().worklist().propagation_policy();
                let mut propagation =
                    <Worklist<T::Scans> as WorklistKernelServicePort>::Session::from((
                        policy, loan,
                    ));
                propagation.run_worklist(arguments, shapes, positions)?;
            }
            out.finish()
        };
        run.output = run.buffers.store.publish_output(
            crate::run::concepts::worker_output::types::WrittenTable::Materialized(result),
        );
        Ok(())
    }
}
