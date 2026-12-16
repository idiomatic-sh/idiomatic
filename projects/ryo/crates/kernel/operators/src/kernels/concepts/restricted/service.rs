//! Execute the selected restricted union or antijoin.
use crate::kernels::concepts::antijoin_kernel::interface::AntijoinKernelServicePort as _;
use crate::kernels::concepts::execute::schema::AntiPhase;
use crate::kernels::concepts::keyed::schema::{AntiStep, PendingAnti, RestrictedTarget};
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::restricted::interface::RestrictedServicePort;
use crate::kernels::concepts::union_kernel::interface::UnionKernelServicePort as _;
use crate::operands::types::FileDomain;
use crate::operator_catalog::collections::operators::antijoin::types::AntijoinShapes;
use crate::operator_catalog::collections::operators::union::types::{UnionColumns, UnionSource};

use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AntijoinArguments;
use crate::prepare::types::BoundNode;
use crate::run::concepts::frame_accounting::interface::FrameAccountingServicePort as _;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::types::{FileBuffers, WriterSlot};
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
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
    O: PairedBindingServicePort + ObservationServicePort,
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
    /// Gather the restricted left table for a nested antijoin if keys are smaller than `whole`.
    fn gather_anti_left(
        &mut self,
        node: &BoundNode,
        column: ColumnNumber,
        keys: S::DistinctKeys,
    ) -> Result<Option<S::Table>, OperatorFault> {
        let [whole] = self.inputs else {
            return Err(OperatorFault::MissingInput);
        };
        let source_rows = usize::from(whole.rows());
        if source_rows != 0 && keys.len() >= source_rows {
            return Ok(None);
        }
        let [left_shape, _] = node.source_shapes.as_slice() else {
            return Err(OperatorFault::MissingInput);
        };
        let left = self.buffers.store.gather_keys(
            &mut self.buffers.scratch,
            left_shape,
            whole,
            column,
            keys,
        )?;
        Ok(Some(left))
    }

    /// Gather a nested antijoin's restricted left input and push it onto `stack` when non-empty.
    fn push_anti_frame<'a>(
        &mut self,
        target: RestrictedTarget<'a, S>,
        inner_args: &'a AntijoinArguments,
        stack: &mut Vec<PendingAnti<'a, S>>,
    ) -> Result<AntiStep<S::Table>, OperatorFault> {
        let RestrictedTarget {
            id,
            node,
            column,
            keys,
        } = target;
        let Some(inner_left) = self.gather_anti_left(node, column, keys)? else {
            return Ok(AntiStep::Fallback);
        };
        if usize::from(self.buffers.store.read(&inner_left).rows()) == 0 {
            self.buffers.store.count_run(&mut self.buffers.scratch, id);
            return Ok(AntiStep::Empty(inner_left));
        }
        stack.push(PendingAnti {
            id,
            node,
            args: inner_args,
            left: inner_left,
        });
        Ok(AntiStep::Pushed)
    }

    /// Restrict both aligned union inputs before combining their retained rows.
    fn finish_restricted_union(
        &mut self,
        target: RestrictedTarget<'_, S>,
        mapping: &[ColumnNumber],
    ) -> Result<Option<S::Table>, OperatorFault> {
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
            return Ok(None);
        }
        let [left_shape, right_shape] = node.source_shapes.as_slice() else {
            return Err(OperatorFault::MissingInput);
        };
        let Some(&right_column) = mapping.get(
            usize::try_from(u32::from(column)).map_err(|_overflow| OperatorFault::ShapeMismatch)?,
        ) else {
            return Err(OperatorFault::ShapeMismatch);
        };
        let left = self.buffers.store.gather_keys(
            &mut self.buffers.scratch,
            left_shape,
            lhs,
            column,
            keys.clone(),
        )?;
        let result = match self.buffers.store.gather_keys(
            &mut self.buffers.scratch,
            right_shape,
            rhs,
            right_column,
            keys,
        ) {
            Ok(right) => {
                let state = &mut self.buffers.scratch;
                let slot = self.buffers.store.ensure_output_slot(
                    state,
                    WriterSlot::Output(id),
                    &node.shape,
                );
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
                        self.owner.union(
                            &mut self.buffers.store,
                            prepared,
                            &sources,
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
        result.map(Some)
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
        let [left_shape, right_shape] = node.source_shapes.as_slice() else {
            return Err(OperatorFault::MissingInput);
        };
        let [right] = self.inputs else {
            return Err(OperatorFault::MissingInput);
        };
        let left_read = self.buffers.store.read(left);
        let mut writer = self.buffers.store.temporary_writer(
            &mut self.buffers.scratch,
            WriterSlot::Output(id),
            &node.shape,
            left_read.rows(),
        )?;
        let outcome = self
            .owner
            .paired(&left_read, right, [], &mut writer)
            .antijoin(
                args,
                AntijoinShapes {
                    left: left_shape,
                    right: right_shape,
                },
                domain.into(),
            );
        self.buffers.store.finish_output(writer, outcome)
    }
}
impl<
    'input,
    I: Instruments,
    O: PairedBindingServicePort + ObservationServicePort,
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
        let id = target.id;
        Ok(match self.push_anti_frame(target, inner_args, stack)? {
            AntiStep::Fallback => AntiPhase::Unwind { current: None },
            AntiStep::Empty(empty) => AntiPhase::Unwind {
                current: Some(empty),
            },
            AntiStep::Pushed => AntiPhase::Probe {
                owner: id,
                args: inner_args,
            },
        })
    }

    /// Materialize a fresh empty temporary table with `shape` for `id` without touching memo slots.
    fn empty_table_of(&mut self, id: PlanNodeId, shape: &Shape) -> Result<S::Table, OperatorFault> {
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::empty_table_of)).into(),
            || {
                Ok(self
                    .buffers
                    .store
                    .temporary_writer(
                        &mut self.buffers.scratch,
                        WriterSlot::Output(id),
                        shape,
                        0.into(),
                    )?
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
        self.buffers
            .store
            .count_run(&mut self.buffers.scratch, frame.id);
        Ok(table)
    }
    /// Complete a restricted union probe and transition into unwind.
    fn apply_union_probe<'r>(
        &mut self,
        target: RestrictedTarget<'r, S>,
        mapping: &[ColumnNumber],
    ) -> Result<AntiPhase<'r, S>, OperatorFault> {
        let id = target.id;
        let ans = self.finish_restricted_union(target, mapping)?;
        if ans.is_some() {
            self.buffers.store.count_run(&mut self.buffers.scratch, id);
        }
        Ok(AntiPhase::Unwind { current: ans })
    }
    /// Complete a restricted antijoin using `node`'s file-domain elision guarantee.
    fn finish_restricted_anti_elided(
        &mut self,
        id: PlanNodeId,
        node: &BoundNode,
        args: &AntijoinArguments,
        left: &S::Table,
    ) -> Result<S::Table, OperatorFault> {
        self.finish_restricted_anti(id, node, args, left, node.profile.file_domain)
    }
}
