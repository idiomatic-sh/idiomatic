//! Execute ordered-pair and set-algebra kernels over already-opened input readers.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::antijoin_kernel::interface::AntijoinKernelServicePort as _;
use crate::kernels::concepts::as_of_kernel::interface::AsOfKernelServicePort as _;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::kernels::concepts::difference_kernel::interface::DifferenceKernelServicePort as _;
use crate::kernels::concepts::intersection_kernel::interface::IntersectionKernelServicePort as _;
use crate::kernels::concepts::ordered_match_kernel::interface::OrderedMatchKernelServicePort as _;
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort;
use crate::kernels::concepts::ordered_sets::types::RightAccess;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::concepts::rows_kernel::interface::RowsKernelServicePort as _;
use crate::kernels::concepts::union_kernel::interface::UnionKernelServicePort as _;
use crate::kernels::types::{Evaluation, PreparedStep};
use crate::operands::types::FileDomain;
use crate::operator_catalog::collections::operators::antijoin::types::AntijoinContext;
use crate::operator_catalog::collections::operators::antijoin::types::AntijoinShapes;
use crate::operator_catalog::collections::operators::base::types::BaseWriter;
use crate::operator_catalog::collections::operators::rows::types::RowsWriter;
use crate::operator_catalog::collections::operators::union::types::UnionWriter;
use crate::operator_catalog::collections::operators::union::types::{UnionColumns, UnionSource};
use crate::operator_catalog::concepts::columns::schema::DeclaredFieldIndices;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::output_binding::interface::OutputBindingServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AntijoinArguments;
use crate::operator_catalog::types::AsOfArguments;
use crate::operator_catalog::types::OperatorCall as Call;
use crate::operator_catalog::types::OrderedMatchArguments;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::BoundNode;
use crate::run::concepts::worker_output::interface::WorkerOutputServicePort as _;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::concepts::writers::interface::WritersServicePort;
use crate::run::types::RunPhase;
use instrumentation::Instruments;
use ryo_table::table::types::Count;
use ryo_table::table::types::KeyReach;
use ryo_table::table::types::RowHit;
use ryo_table::{
    table_write::interface::TableWriteServicePort as _,
    worker_tables::interface::WorkerTablesServicePort as Tables,
};

use super::interface::OrderedSetsBindingServicePort;

impl<I, B, W> OutputBindingServicePort for OrderedSetsBindingService<I, B, W>
where
    Self: ObservationServicePort,
{
    type OutputPolicy = Self;
    fn output_policy(&self) -> &Self {
        self
    }
    type Base<'a, S>
        = BaseWriter<'a, Self, S>
    where
        Self: 'a,
        S: Tables + 'a;
    type Rows<'a, Writer>
        = RowsWriter<'a, Self, Writer>
    where
        Self: 'a,
        Writer: RowWriteServicePort + 'a;
    type Union<'a, 'table, S>
        = UnionWriter<'a, 'table, Self, S>
    where
        Self: 'a,
        'table: 'a,
        S: Tables + 'table;
}
/// Share one observer between set membership, projection and publication.
#[derive(Clone)]
pub(super) struct OrderedSetsBindingService<I, B, W> {
    /// Instrument the complete operation.
    kit: I,
    /// Select columns for this factory's reader pairs.
    paired: B,
    /// Caller-selected output policy.
    writers: W,
}
impl<I: Instruments, B: PairedBindingServicePort, W: WritersServicePort>
    OrderedSetsBindingService<I, B, W>
{
    /// Keep the caller's set observer and paired-column operations.
    pub(super) const fn new(kit: I, paired: B, writers: W) -> Self {
        Self {
            kit,
            paired,
            writers,
        }
    }
}
impl<I: Instruments, B, W> ObservationServicePort for OrderedSetsBindingService<I, B, W> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.kit
    }
}
impl<I: Instruments, B: PairedBindingServicePort, W: WritersServicePort>
    OrderedSetsBindingServicePort for OrderedSetsBindingService<I, B, W>
{
    type Policy = Self;
    fn set_policy(&self) -> &Self::Policy {
        self
    }
    type Session<'scan, 'frame, D, S, P, R>
        = OrderedSetsService<'scan, 'frame, I, Self, B, W, D, S, P, R>
    where
        Self: 'scan,
        'frame: 'scan,
        D: 'frame,
        S: Tables + 'frame,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
}

impl<
    'scan,
    'frame,
    I: Instruments,
    B: PairedBindingServicePort,
    W: WritersServicePort,
    D,
    S: Tables,
    P,
    R,
>
    From<(
        &'scan OrderedSetsBindingService<I, B, W>,
        &'scan mut Evaluation<'frame, D, S, P, R>,
    )>
    for OrderedSetsService<'scan, 'frame, I, OrderedSetsBindingService<I, B, W>, B, W, D, S, P, R>
{
    fn from(
        (binding, frame): (
            &'scan OrderedSetsBindingService<I, B, W>,
            &'scan mut Evaluation<'frame, D, S, P, R>,
        ),
    ) -> Self {
        let kit = binding.operation_observer();
        kit.measure_leaf(
            concat!(module_path!(), stringify!(::bind_sets)).into(),
            || Self::new(kit, binding, &binding.paired, &binding.writers, frame),
        )
    }
}
/// Borrow the selected collaborators and the exclusive frame for one operation.
pub(super) struct OrderedSetsService<'scan, 'frame, I, O, B, W, D, S: Tables, P, R> {
    /// Instrument the complete paired operation on the worker's recorder.
    kit: &'scan I,
    /// Observer for writes and group matches.
    owner: &'scan O,
    /// Paired implementation chosen with this set binder.
    paired: &'scan B,
    /// Output policy supplied by the ordered-set binder.
    writers: &'scan W,
    /// The frame entered by the caller.
    frame: &'scan mut Evaluation<'frame, D, S, P, R>,
}
impl<'scan, 'frame, I: Instruments, O, B, W, D, S: Tables, P, R>
    OrderedSetsService<'scan, 'frame, I, O, B, W, D, S, P, R>
{
    /// Retain the active frame until publication completes.
    pub(super) const fn new(
        kit: &'scan I,
        owner: &'scan O,
        paired: &'scan B,
        writers: &'scan W,
        frame: &'scan mut Evaluation<'frame, D, S, P, R>,
    ) -> Self {
        Self {
            kit,
            owner,
            paired,
            writers,
            frame,
        }
    }
}
impl<'scan, 'frame, I: Instruments, O, B, W, D, S, P, R> OrderedSetsServicePort<'scan, 'frame, S>
    for OrderedSetsService<'scan, 'frame, I, O, B, W, D, S, P, R>
where
    O: ObservationServicePort<Kit = I> + OutputBindingServicePort,
    B: PairedBindingServicePort,
    W: WritersServicePort,
    S: Tables + 'frame,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    /// Execute `AsOf` or `OrderedMatch` over paired frame-slot readers sharing lifetime `'a`.
    fn run_paired<'a>(
        &mut self,
        node: &BoundNode,
        left: &S::Reader<'a>,
        right: &S::Reader<'a>,
    ) -> Result<(), OperatorFault> {
        match &node.call {
            Call::AsOf(args) => self.as_of(node, args, left, right),
            Call::OrderedMatch(args) => self.ordered_match(node, args, left, right),
            Call::Base(_)
            | Call::Rows(_)
            | Call::Select(_)
            | Call::Antijoin(_)
            | Call::Union(_)
            | Call::Intersection(_)
            | Call::Difference(_)
            | Call::SubtreeClass(_)
            | Call::OrderedDfs(_)
            | Call::Worklist(_)
            | Call::Axis(_)
            | Call::Capture(_)
            | Call::Closure(_)
            | Call::Cycles(_)
            | Call::Extend(_)
            | Call::FitsRendered(_)
            | Call::Follow(_)
            | Call::GroupCount(_)
            | Call::GroupDigest(_)
            | Call::GroupMax(_)
            | Call::GroupMin(_)
            | Call::GroupOrdinal(_)
            | Call::Order(_)
            | Call::Prefixes(_)
            | Call::Project(_)
            | Call::Rank(_)
            | Call::RenderSyntax(_)
            | Call::Replace(_)
            | Call::SourceMatches(_)
            | Call::SpanBetween(_)
            | Call::SpanBounds(_)
            | Call::Words(_) => Err(OperatorFault::WrongOperation),
        }
    }

    /// Pair rows at their nearest eligible positions.
    fn as_of<'a>(
        &mut self,
        node: &BoundNode,
        arguments: &AsOfArguments,
        left: &S::Reader<'a>,
        right: &S::Reader<'a>,
    ) -> Result<(), OperatorFault> {
        let run = &mut *self.frame;
        self.kit
            .measure_result(concat!(module_path!(), stringify!(::as_of)).into(), || {
                let [left_shape, right_shape] = node.source_shapes.as_slice() else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                let result = {
                    let prepared = run
                        .buffers
                        .store
                        .prepared_shape(&run.buffers.scratch, run.node)?;
                    let mut out =
                        W::Writer::from((self.writers, &mut run.buffers.store, prepared, 0.into()));
                    let outcome =
                        B::Pair::from((self.paired.pair_policy(), left, right, [], &mut out))
                            .write_as_of(arguments, left_shape, right_shape, run.excluded);
                    out.finish_lazy(outcome)?.into()
                };
                run.output = run.buffers.store.publish_output(result);
                Ok(())
            })
    }

    /// Publish consumed pairs of ordered input rows.
    fn ordered_match<'a>(
        &mut self,
        node: &BoundNode,
        arguments: &OrderedMatchArguments,
        left: &S::Reader<'a>,
        right: &S::Reader<'a>,
    ) -> Result<(), OperatorFault> {
        let run = &mut *self.frame;
        let [left_shape, right_shape] = node.source_shapes.as_slice() else {
            return Err(OperatorFault::ShapeMismatch);
        };
        let result = {
            let prepared = run
                .buffers
                .store
                .prepared_shape(&run.buffers.scratch, run.node)?;
            let mut out =
                W::Writer::from((self.writers, &mut run.buffers.store, prepared, 0.into()));
            let outcome = B::Pair::from((self.paired.pair_policy(), left, right, [], &mut out))
                .write_ordered_match(arguments, left_shape, right_shape, run.resources.symbols());
            out.finish_lazy(outcome)?.into()
        };
        run.output = run.buffers.store.publish_output(result);
        Ok(())
    }

    /// Write the rows encoded in the shared literal recipe.
    fn rows(&mut self, step: &PreparedStep) -> Result<(), OperatorFault> {
        let worker = self.owner;
        let run = &mut *self.frame;
        let result = {
            let BoundOperation::Rows(rows) = &step.as_ref().data else {
                return Err(OperatorFault::Unbound);
            };
            let mut out =
                run.buffers
                    .store
                    .writer(&mut run.buffers.scratch, run.node, rows.len().into())?;
            O::Rows::from((worker.output_policy(), &mut out)).write_rows(rows);
            out.finish()
        };
        run.output = run.buffers.store.publish_output(Some(result));
        Ok(())
    }

    /// Test left rows for whole-row membership on the right.
    fn membership(
        &mut self,
        step: &PreparedStep,
        left: &S::Reader<'_>,
        right: &S::Reader<'_>,
        expected: RowHit,
    ) -> Result<(), OperatorFault> {
        let run = &mut *self.frame;
        let BoundOperation::Columns(order) = &step.as_ref().data else {
            return Err(OperatorFault::Unbound);
        };
        let result = {
            let prepared = run
                .buffers
                .store
                .prepared_shape(&run.buffers.scratch, run.node)?;
            let mut out =
                W::Writer::from((self.writers, &mut run.buffers.store, prepared, 0.into()));
            let outcome = {
                let mut pair =
                    B::Pair::from((self.paired.pair_policy(), left, right, [], &mut out));
                match expected {
                    RowHit::Miss => pair.difference(order),
                    RowHit::Hit => pair.intersection(order),
                }
            };
            out.finish_lazy(outcome)?.into()
        };
        run.output = run.buffers.store.publish_output(result);
        Ok(())
    }

    /// Combine two or more non-empty inputs with aligned column names in a single deduplicating pass.
    fn union_many(
        &mut self,
        node: &BoundNode,
        step: &PreparedStep,
        sources: &[UnionSource<S::Reader<'_>>],
    ) -> Result<(), OperatorFault> {
        let worker = self.owner;
        let run = &mut *self.frame;
        let BoundOperation::Columns(columns) = &step.as_ref().data else {
            return Err(OperatorFault::Unbound);
        };
        let width = Count::from(node.shape.as_ref().len());
        let state = &mut run.buffers.scratch;
        let &slot = state.prepared.get(&run.node).ok_or(OperatorFault::NotRun)?;
        let Some(prepared) = state.prepared_shapes.get(slot.0) else {
            return Err(OperatorFault::NotRun);
        };
        let result = O::Union::from((worker.output_policy(), &mut run.buffers.store, sources))
            .union(
                prepared,
                UnionColumns::Authored { width, columns },
                &mut state.numbers,
            )?;
        run.output = run.buffers.store.publish_output(Some(result));
        Ok(())
    }
    /// Finish an antijoin once both left and right readers are available.
    fn finish_antijoin(
        &mut self,
        node: &BoundNode,
        arguments: &AntijoinArguments,
        left: &S::Reader<'_>,
        right: &S::Reader<'_>,
        access: RightAccess<'_, S::Table>,
    ) -> Result<(), OperatorFault> {
        let run = &mut *self.frame;
        let [left_shape, right_shape] = node.source_shapes.as_slice() else {
            return Err(OperatorFault::MissingInput);
        };
        let (file_domain, phase) = match run.inputs.phase() {
            RunPhase::File(_) => {
                if node.profile.file_domain == FileDomain::SingleFileClean {
                    (FileDomain::SingleFileClean, PairPhase::SingleFileClean)
                } else {
                    (FileDomain::General, PairPhase::SingleFile)
                }
            }
            RunPhase::AfterLastFile(_) => (FileDomain::General, PairPhase::CrossFile),
        };
        if arguments.left_on.len() != arguments.right_on.len() {
            return Err(OperatorFault::ShapeMismatch);
        }
        let right_reaches: Vec<KeyReach> = if phase == PairPhase::CrossFile
            && let RightAccess::Table(tbl) = access
            && let Ok(ords) =
                DeclaredFieldIndices::try_from((right_shape, arguments.right_on.as_slice()))
                    .map(Vec::from)
        {
            let store = &run.buffers.store;
            ords.into_iter().map(|col| store.reach(tbl, col)).collect()
        } else {
            Vec::new()
        };
        let prepared = run
            .buffers
            .store
            .prepared_shape(&run.buffers.scratch, run.node)?;
        let mut out = W::Writer::from((self.writers, &mut run.buffers.store, prepared, 0.into()));
        let answer = B::Pair::from((self.paired.pair_policy(), left, right, [], &mut out))
            .antijoin(
                arguments,
                AntijoinShapes {
                    left: left_shape,
                    right: right_shape,
                },
                AntijoinContext {
                    file_domain,
                    phase,
                    right_reaches: &right_reaches,
                },
            );
        let result = out.finish_lazy(answer)?.into();
        run.output = run.buffers.store.publish_output(result);
        Ok(())
    }
    /// Finish an antijoin against an owned restricted right table, always releasing `owned`.
    fn finish_anti_owned(
        &mut self,
        node: &BoundNode,
        args: &AntijoinArguments,
        left: &S::Reader<'_>,
        owned: S::Table,
    ) -> Result<(), OperatorFault> {
        let outcome = {
            let right = self.frame.buffers.store.read(&owned);
            self.finish_antijoin(node, args, left, &right, RightAccess::Table(&owned))
        };
        self.frame.buffers.store.release(owned);
        outcome
    }
}
