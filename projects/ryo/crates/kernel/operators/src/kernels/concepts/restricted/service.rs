//! Execute the selected restricted union or antijoin.
use crate::frame_owner::types::FrameLoan;
use crate::kernels::concepts::antijoin_kernel::interface::AntijoinKernelServicePort as _;
use crate::kernels::concepts::execute::schema::AntiPhase;
use crate::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort as _;
use crate::kernels::concepts::keyed::schema::{PendingAnti, RestrictedTarget};
use crate::kernels::concepts::restricted::interface::RestrictedServicePort;
use crate::kernels::concepts::union_kernel::interface::UnionKernelServicePort as _;
use crate::kernels::concepts::worker_policies::interface::WorkerPoliciesServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::operands::types::FileDomain;
use crate::operator_catalog::collections::operators::antijoin::types::AntijoinShapes;
use crate::operator_catalog::collections::operators::union::types::{UnionColumns, UnionSource};
use crate::operator_catalog::concepts::output_binding::interface::UnionOutput;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AntijoinArguments;
use crate::prepare::types::BoundNode;
use crate::run::concepts::frame_access::interface::FrameAccessServicePort;
use crate::run::concepts::frame_accounting::interface::FrameAccountingServicePort as _;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::concepts::writers::interface::WriterSessionServicePort as _;
use crate::run::concepts::writers::interface::WritersServicePort;
use crate::run::types::{FileBuffers, WriterSlot};
use crate::steps::types::PlanNodeId;
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// The active keyed worker owns the only mutable borrow of the frame.
pub(super) struct RestrictedService<'work, 'input: 'work, I, O, S: Tables + 'input> {
    /// Instrumentation chosen by the kernel owner.
    kit: &'work I,
    /// Pair execution selected before any tables are borrowed.
    owner: &'work O,
    /// Temporary tables and retained allocation state for this worker.
    buffers: &'work mut FileBuffers<S>,
    /// Ready readers lent only for this probe.
    inputs: &'work [S::Reader<'input>],
}

impl<
    'work,
    'input: 'work,
    I: Instruments,
    O: WorkerPoliciesServicePort + ObservationServicePort,
    S: Tables + 'input,
> RestrictedService<'work, 'input, I, O, S>
{
    /// Bind the worker before checking or applying a keyed restriction.
    pub(super) const fn new(
        kit: &'work I,
        owner: &'work O,
        buffers: &'work mut FileBuffers<S>,
        inputs: &'work [S::Reader<'input>],
    ) -> Self {
        Self {
            kit,
            owner,
            buffers,
            inputs,
        }
    }
}
impl<
    'input,
    I: Instruments,
    O: WorkerPoliciesServicePort + ObservationServicePort,
    S: Tables + 'input,
> RestrictedServicePort<S> for RestrictedService<'_, 'input, I, O, S>
{
    /// Complete one nested antijoin probe step and return the next `AntiPhase`.
    fn apply_anti_probe<'r>(
        &mut self,
        target: RestrictedTarget<'r, S>,
        inner_args: &'r AntijoinArguments,
        stack: &mut Vec<PendingAnti<'r, S>>,
    ) -> Result<AntiPhase<'r, S>, OperatorFault> {
        let RestrictedTarget {
            id,
            node,
            column,
            keys,
        } = target;
        let [whole] = self.inputs else {
            return Err(OperatorFault::MissingInput);
        };
        let source_rows = usize::from(whole.rows());
        if source_rows != 0 && keys.len() >= source_rows {
            return Ok(AntiPhase::Unwind { current: None });
        }
        let [left_shape, _] = node.source_shapes.as_slice() else {
            return Err(OperatorFault::MissingInput);
        };
        let left = <O::Writers as WritersServicePort>::Session::from((
            self.owner.policies().writers(),
            FrameLoan(&mut *self.buffers),
        ))
        .gather_keys(left_shape, whole, column, keys)?;
        if usize::from(self.buffers.store.read(&left).rows()) == 0 {
            self.count_run(id);
            return Ok(AntiPhase::Unwind {
                current: Some(left),
            });
        }
        stack.push(PendingAnti {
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
                    self.owner.policies().writers(),
                    FrameLoan(&mut *self.buffers),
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
        self.buffers.store.release(frame.left);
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
        let [lhs, rhs] = self.inputs else {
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
        let left = <O::Writers as WritersServicePort>::Session::from((
            self.owner.policies().writers(),
            FrameLoan(&mut *self.buffers),
        ))
        .gather_keys(left_shape, lhs, column, keys.clone())?;
        let gathered = <O::Writers as WritersServicePort>::Session::from((
            self.owner.policies().writers(),
            FrameLoan(&mut *self.buffers),
        ))
        .gather_keys(right_shape, rhs, right_column, keys);
        let result = match gathered {
            Ok(right) => {
                let slot = <O::Writers as WritersServicePort>::Session::from((
                    self.owner.policies().writers(),
                    FrameLoan(&mut *self.buffers),
                ))
                .ensure_output_slot(WriterSlot::Output(id), &node.shape);
                let state = &mut self.buffers.scratch;
                let combined = state
                    .prepared_shapes
                    .get(slot.0)
                    .ok_or(OperatorFault::NotRun)
                    .and_then(|prepared| {
                        let sources = [
                            UnionSource {
                                input: 0.into(),
                                reader: self.buffers.store.read(&left),
                            },
                            UnionSource {
                                input: 1.into(),
                                reader: self.buffers.store.read(&right),
                            },
                        ];
                        <O::Union as UnionOutput<_>>::Writer::from((
                            self.owner.output_policy(),
                            &mut self.buffers.store,
                            sources.as_slice(),
                        ))
                        .union(
                            prepared,
                            UnionColumns::Restricted(mapping),
                            &mut state.numbers,
                        )
                    });
                self.buffers.store.release(right);
                combined
            }
            Err(fault) => Err(fault),
        };
        self.buffers.store.release(left);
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
            let [right] = self.inputs else {
                return Err(OperatorFault::MissingInput);
            };
            let left_read = self.buffers.store.read(left);
            let rows = left_read.rows();
            rows_in = u64::try_from(usize::from(rows)).unwrap_or(u64::MAX);
            let mut writer = <O::Writers as WritersServicePort>::Session::from((
                self.owner.policies().writers(),
                FrameLoan(&mut *self.buffers),
            ))
            .temporary_writer(WriterSlot::Output(id), &node.shape, rows)?;
            let outcome =
                O::Pair::from((self.owner.pair_policy(), &left_read, right, [], &mut writer))
                    .antijoin(
                        args,
                        AntijoinShapes {
                            left: left_shape,
                            right: right_shape,
                        },
                        domain.into(),
                    );
            self.buffers.store.finish_output(writer, outcome)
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

impl<I, O, S: Tables> FrameAccessServicePort for RestrictedService<'_, '_, I, O, S> {
    type Store = S;
    fn frame_state(&mut self) -> &mut FileBuffers<S> {
        self.buffers
    }
}
