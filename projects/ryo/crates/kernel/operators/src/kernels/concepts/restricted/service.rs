//! Execute the selected restricted union or antijoin.
use super::types::RestrictedSession;
use crate::frame_owner::types::FrameLoan;
use crate::kernels::concepts::antijoin_kernel::interface::AntijoinKernelServicePort as _;
use crate::kernels::concepts::execute::schema::AntiPhase;
use crate::kernels::concepts::keyed::schema::{PendingAnti, PendingAntiStack, RestrictedTarget};
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::physical_bindings::interface::PhysicalBindingsServicePort as _;
use crate::kernels::concepts::restricted::interface::RestrictedServicePort;
use crate::kernels::concepts::restricted_binding::interface::RestrictedBindingServicePort;
use crate::kernels::concepts::restricted_worker::interface::RestrictedWorkerServicePort;
use crate::kernels::concepts::union_kernel::interface::UnionKernelServicePort as _;
use crate::kernels::concepts::worker_policies::interface::WorkerPoliciesServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::operands::types::FileDomain;
use crate::operator_catalog::collections::operators::antijoin::types::AntijoinShapes;
use crate::operator_catalog::collections::operators::union::types::{UnionColumns, UnionSource};
use crate::operator_catalog::concepts::output_binding::interface::OutputBindingServicePort;
use crate::operator_catalog::concepts::output_binding::interface::UnionOutputServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AntijoinArguments;
use crate::prepare::types::BoundNode;
use crate::run::concepts::frame_access::interface::FrameAccessServicePort;
use crate::run::concepts::frame_accounting::interface::FrameAccountingServicePort as _;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::concepts::writers::interface::{
    WriterGatherServicePort as _, WriterSessionServicePort as _, WritersServicePort,
};
use crate::run::types::{FileBuffers, WriterSlot};
use crate::steps::types::PlanNodeId;
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_read::interface::TableReadServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// The active keyed worker owns the only mutable borrow of the frame.
#[derive(Clone)]
pub(super) struct RestrictedService<I, R> {
    /// Instrumentation chosen by the kernel owner.
    kit: I,
    /// A frame loan is present only while the worker is executing a probe.
    session: R,
}

impl<
    'a,
    'input: 'a,
    I: Instruments,
    O: PairedBindingServicePort
        + OutputBindingServicePort
        + ObservationServicePort
        + RestrictedWorkerServicePort,
    S: Tables + 'input,
> RestrictedServicePort<S> for RestrictedService<&'a I, RestrictedSession<'a, 'input, O, S>>
{
    /// Complete one nested antijoin probe step and return the next `AntiPhase`.
    fn apply_anti_probe<'r>(
        &mut self,
        target: RestrictedTarget<'r, S>,
        inner_args: &'r AntijoinArguments,
        stack: &mut PendingAntiStack<PendingAnti<'r, S>>,
    ) -> Result<AntiPhase<'r, S>, OperatorFault> {
        let RestrictedTarget {
            id,
            node,
            column,
            keys,
        } = target;
        let [whole] = self.session.inputs else {
            return Err(OperatorFault::MissingInput);
        };
        let source_rows = usize::from(whole.rows());
        if source_rows != 0 && keys.len() >= source_rows {
            return Ok(AntiPhase::Unwind { current: None });
        }
        let [left_shape, _] = node.source_shapes.as_slice() else {
            return Err(OperatorFault::MissingInput);
        };
        let left = <O::Writers as WritersServicePort>::Gather::from((
            self.session.owner.writers(),
            FrameLoan(&mut *self.session.buffers),
            whole,
        ))
        .gather_keys(left_shape, column, keys)?;
        if usize::from(self.session.buffers.store.read(&left).rows()) == 0 {
            self.count_run(id);
            return Ok(AntiPhase::Unwind {
                current: Some(left),
            });
        }
        stack.0.push(PendingAnti {
            id,
            node,
            args: inner_args,
            left,
        });
        Ok(AntiPhase::Probe {
            owner: id,
            args: inner_args,
        })
    }
    /// Materialize a fresh empty temporary table with `shape` for `id` without touching memo slots.
    fn empty_table_of(&mut self, id: PlanNodeId, shape: &Shape) -> Result<S::Table, OperatorFault> {
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::empty_table_of)).into(),
            || {
                Ok(<O::Writers as WritersServicePort>::Session::from((
                    self.session.owner.writers(),
                    FrameLoan(&mut *self.session.buffers),
                ))
                .temporary_writer(WriterSlot::Output(id), shape, 0.into())?
                .finish())
            },
        )
    }

    /// Complete one popped antijoin frame against the bound right input,
    /// releasing the frame's restricted left table and counting the producer node.
    fn unwind_anti_frame(&mut self, frame: PendingAnti<'_, S>) -> Result<S::Table, OperatorFault> {
        let next = self.finish_restricted_anti(
            frame.id,
            frame.node,
            frame.args,
            &frame.left,
            FileDomain::General,
        );
        self.session.buffers.store.release(frame.left);
        let table = next?;
        self.count_run(frame.id);
        Ok(table)
    }
    /// Complete a restricted union probe and transition into unwind.
    fn apply_union_probe<'r>(
        &mut self,
        target: RestrictedTarget<'r, S>,
        mapping: &[ColumnNumber],
    ) -> Result<AntiPhase<'r, S>, OperatorFault> {
        let RestrictedTarget {
            id,
            node,
            column,
            keys,
        } = target;
        let [lhs, rhs] = self.session.inputs else {
            return Err(OperatorFault::MissingInput);
        };
        let source_rows = usize::from(lhs.rows()).saturating_add(usize::from(rhs.rows()));
        if source_rows != 0 && keys.len() >= source_rows {
            return Ok(AntiPhase::Unwind { current: None });
        }
        let [left_shape, right_shape] = node.source_shapes.as_slice() else {
            return Err(OperatorFault::MissingInput);
        };
        let Some(&right_column) = mapping.get(
            usize::try_from(u32::from(column)).map_err(|_overflow| OperatorFault::ShapeMismatch)?,
        ) else {
            return Err(OperatorFault::ShapeMismatch);
        };
        let left = <O::Writers as WritersServicePort>::Gather::from((
            self.session.owner.writers(),
            FrameLoan(&mut *self.session.buffers),
            lhs,
        ))
        .gather_keys(left_shape, column, keys.clone())?;
        let gathered = <O::Writers as WritersServicePort>::Gather::from((
            self.session.owner.writers(),
            FrameLoan(&mut *self.session.buffers),
            rhs,
        ))
        .gather_keys(right_shape, right_column, keys);
        let result = match gathered {
            Ok(right) => {
                let slot = <O::Writers as WritersServicePort>::Session::from((
                    self.session.owner.writers(),
                    FrameLoan(&mut *self.session.buffers),
                ))
                .ensure_output_slot(WriterSlot::Output(id), &node.shape);
                let state = &mut self.session.buffers.scratch;
                let combined = state
                    .prepared_shapes
                    .get(slot.0)
                    .ok_or(OperatorFault::NotRun)
                    .and_then(|prepared| {
                        let sources = [
                            UnionSource {
                                input: 0.into(),
                                reader: self.session.buffers.store.read(&left),
                            },
                            UnionSource {
                                input: 1.into(),
                                reader: self.session.buffers.store.read(&right),
                            },
                        ];
                        <O::Union as UnionOutputServicePort<_>>::Writer::from((
                            self.session.owner.output_policy(),
                            &mut self.session.buffers.store,
                            sources.as_slice(),
                        ))
                        .union(
                            prepared,
                            UnionColumns::Restricted(mapping),
                            &mut state.numbers,
                        )
                    });
                self.session.buffers.store.release(right);
                combined
            }
            Err(fault) => Err(fault),
        };
        self.session.buffers.store.release(left);
        let table = result?;
        self.count_run(id);
        Ok(AntiPhase::Unwind {
            current: Some(table),
        })
    }
    /// Complete a nested restricted antijoin once its right reader is available.
    fn finish_restricted_anti(
        &mut self,
        id: PlanNodeId,
        node: &BoundNode,
        args: &AntijoinArguments,
        left: &S::Table,
        domain: FileDomain,
    ) -> Result<S::Table, OperatorFault> {
        let point = concat!(module_path!(), stringify!(::finish_restricted_anti)).into();
        let start = self.kit.enter(point);
        let mut rows_in = 0;
        let result = (|| {
            let [left_shape, right_shape] = node.source_shapes.as_slice() else {
                return Err(OperatorFault::MissingInput);
            };
            let [right] = self.session.inputs else {
                return Err(OperatorFault::MissingInput);
            };
            let left_read = self.session.buffers.store.read(left);
            let rows = left_read.rows();
            rows_in = u64::try_from(usize::from(rows)).unwrap_or(u64::MAX);
            let mut writer = <O::Writers as WritersServicePort>::Session::from((
                self.session.owner.writers(),
                FrameLoan(&mut *self.session.buffers),
            ))
            .temporary_writer(WriterSlot::Output(id), &node.shape, rows)?;
            let outcome = RestrictedService {
                kit: self.session.owner,
                session: (&left_read, right, &mut writer),
            }
            .run_pair_antijoin(
                args,
                AntijoinShapes {
                    left: left_shape,
                    right: right_shape,
                },
                domain,
            );
            self.session
                .buffers
                .store
                .finish_output(writer.finish(), outcome)
        })();
        self.kit.outcome(
            point,
            if result.is_ok() {
                stringify!(Succeeded)
            } else {
                stringify!(Failed)
            }
            .into(),
        );
        self.kit.leave(
            start,
            &[MeasurementCount {
                name: crate::run::constants::ROWS_IN.into(),
                value: rows_in.into(),
            }],
        );
        result
    }
}

impl<'p, O, L, R, W> RestrictedService<&'p O, (&'p L, &'p R, &'p mut W)>
where
    O: PairedBindingServicePort + 'p,
    L: TableColumnsServicePort + 'p,
    R: TableReadServicePort + 'p,
    W: RowWriteServicePort + 'p,
{
    /// Run a paired antijoin with named reader parameters for GAT outlives checking.
    fn run_pair_antijoin(
        self,
        args: &AntijoinArguments,
        shapes: AntijoinShapes<'_>,
        domain: FileDomain,
    ) -> Result<(), OperatorFault> {
        let (left, right, writer) = self.session;
        O::Pair::from((self.kit.pair_policy(), left, right, [], writer)).antijoin(
            args,
            shapes,
            domain.into(),
        )
    }
}

impl<I, O, S: Tables> FrameAccessServicePort
    for RestrictedService<I, RestrictedSession<'_, '_, O, S>>
{
    type Store = S;
    fn frame_state(&mut self) -> &mut FileBuffers<S> {
        self.session.buffers
    }
}

impl<I: Instruments> RestrictedService<I, ()> {
    /// Retain the selected instrumentation for subsequent loans.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit, session: () }
    }
}
impl<I: Instruments> RestrictedBindingServicePort for RestrictedService<I, ()> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.kit
    }
    type Session<'a, 'input, O, S>
        = RestrictedService<&'a I, RestrictedSession<'a, 'input, O, S>>
    where
        Self: 'a,
        'input: 'a,
        O: PairedBindingServicePort
            + OutputBindingServicePort
            + ObservationServicePort
            + RestrictedWorkerServicePort
            + 'a,
        S: Tables + 'input;
}
impl<'a, 'input, I: Instruments, B: RestrictedBindingServicePort<Kit = I>, O, S>
    From<(
        &'a B,
        &'a O,
        &'a mut FileBuffers<S>,
        &'a [S::Reader<'input>],
    )> for RestrictedService<&'a I, RestrictedSession<'a, 'input, O, S>>
where
    'input: 'a,
    O: PairedBindingServicePort
        + OutputBindingServicePort
        + ObservationServicePort
        + RestrictedWorkerServicePort
        + 'a,
    S: Tables + 'input,
{
    fn from(
        (binding, owner, buffers, inputs): (
            &'a B,
            &'a O,
            &'a mut FileBuffers<S>,
            &'a [S::Reader<'input>],
        ),
    ) -> Self {
        Self {
            kit: binding.observer(),
            session: RestrictedSession {
                owner,
                buffers,
                inputs,
            },
        }
    }
}

impl<O: WorkerPoliciesServicePort> RestrictedWorkerServicePort for O {
    type Writers = O::Writers;
    fn writers(&self) -> &Self::Writers {
        self.policies().writers()
    }
}
