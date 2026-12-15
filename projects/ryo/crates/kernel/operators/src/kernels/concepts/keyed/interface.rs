//! Operations over keyed antijoin producers.

use super::schema::RestrictedTarget;
use super::schema::{PendingAnti, ProbeEligibility};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AntijoinArguments;
use crate::prepare::types::BoundNode;
use crate::prepare::types::PreparedProgram;
use crate::run::types::FileBuffers;
use crate::run::types::RunPhase;
use crate::steps::types::PlanNodeId;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// Evaluate restricted set operations during keyed probing.
pub(crate) trait KeyedServicePort {
    /// Decide cheaply whether `(target_id, target_col)` merits keyed pushdown for `driver_rows`.
    fn pair_probe_eligibility<S>(
        &self,
        program: &PreparedProgram,
        buffers: &FileBuffers<S>,
        phase: &RunPhase<'_>,
        target_id: PlanNodeId,
        target_col: ColumnNumber,
        driver_rows: ryo_table::table::types::RowCount,
    ) -> Result<ProbeEligibility, OperatorFault>
    where
        S: Tables;
    /// Restrict both aligned union inputs before combining their retained rows.
    fn finish_restricted_union<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        target: RestrictedTarget<'_, S>,
        mapping: &[ColumnNumber],
        lhs: &S::Reader<'_>,
        rhs: &S::Reader<'_>,
    ) -> Result<Option<S::Table>, OperatorFault>
    where
        S: Tables;
    /// Complete a nested restricted antijoin once its right reader is available.
    fn finish_restricted_anti<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        id: PlanNodeId,
        node: &BoundNode,
        args: &AntijoinArguments,
        left: &S::Table,
        right: &impl TableRead,
    ) -> Result<S::Table, OperatorFault>
    where
        S: Tables;
    /// Complete a nested restricted antijoin against an owned right table, releasing that right table.
    fn finish_restricted_anti_owned<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        id: PlanNodeId,
        node: &BoundNode,
        args: &AntijoinArguments,
        left: &S::Table,
        right: S::Table,
    ) -> Result<S::Table, OperatorFault>
    where
        S: Tables;
    /// Complete one popped antijoin frame against either an owned restricted right table or a fallback reader,
    /// releasing the frame's restricted left table and counting the producer node.
    fn unwind_anti_frame<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        frame: PendingAnti<'_, S>,
        right_owned: Option<S::Table>,
        right_fallback: Option<&S::Reader<'_>>,
    ) -> Result<S::Table, OperatorFault>
    where
        S: Tables;
    /// Complete a restricted union probe and transition into unwind.
    fn apply_union_probe<'r, S>(
        &self,
        buffers: &mut FileBuffers<S>,
        target: RestrictedTarget<'r, S>,
        mapping: &[ColumnNumber],
        lhs: &S::Reader<'_>,
        rhs: &S::Reader<'_>,
    ) -> Result<crate::kernels::concepts::execute::schema::AntiPhase<'r, S>, OperatorFault>
    where
        S: Tables;
    /// Finish an antijoin against an owned restricted right table, always releasing `owned`.
    fn finish_anti_owned<D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &BoundNode,
        args: &AntijoinArguments,
        left: &S::Reader<'_>,
        owned: S::Table,
    ) -> Result<(), OperatorFault>
    where
        S: Tables,
        P: crate::run::interface::PlanInputs<S>;
    /// Complete a restricted antijoin using `node`'s file-domain elision guarantee.
    fn finish_restricted_anti_elided<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        id: PlanNodeId,
        node: &BoundNode,
        args: &AntijoinArguments,
        left: &S::Table,
        right: &impl TableRead,
    ) -> Result<S::Table, OperatorFault>
    where
        S: Tables;
}
