//! Operations over one materialized input.

use super::types::UnaryContext;
use super::types::UnaryScratch;
use crate::kernels::concepts::recipe::types::StepRecipe;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall as Call;
use crate::run::concepts::resources::interface::Resources;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// Dispatch bound operations over one open input.
pub(crate) trait UnaryServicePort {
    /// Write an eager columnar unary result into the open store writer.
    fn execute_eager_unary<R>(
        &self,
        ctx: &mut UnaryContext<'_, R>,
        operation: &Call,
        step: &StepRecipe,
        source: &impl ryo_table::table_read::interface::TableReadServicePort,
        shape: &ryo_table::table::schema::Shape,
        out: &mut impl ryo_table::table_write::interface::TableWriteServicePort,
    ) -> Result<(), OperatorFault>
    where
        R: Resources;
    /// Evaluate a row-emitting unary operator against its borrowed input.
    fn execute_unary<S, R>(
        &self,
        ctx: &mut UnaryContext<'_, R>,
        scratch: &mut UnaryScratch<'_>,
        operation: &Call,
        step: &StepRecipe,
        source: &S::Reader<'_>,
        out: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>
    where
        S: Tables,
        R: Resources;
    /// Use the worker’s project scratch for the bound source columns.
    fn project_bound(
        &self,
        source: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
        step: &StepRecipe,
        scratch: &mut UnaryScratch<'_>,
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>;
    /// Evaluate row-emitting unary field and spelling transforms against their borrowed input.
    fn transform<R>(
        &self,
        ctx: &mut UnaryContext<'_, R>,
        operation: &Call,
        step: &StepRecipe,
        source: &impl ryo_table::table_read::interface::TableReadServicePort,
        shape: &ryo_table::table::schema::Shape,
        out: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>
    where
        R: Resources;
    /// Run `RenderSyntax` over an already-opened source reader and publish its finished table.
    fn run_render<D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &crate::prepare::types::BoundNode,
        args: &crate::operator_catalog::types::RenderSyntaxArguments,
        source: &S::Reader<'_>,
    ) -> Result<(), OperatorFault>
    where
        S: Tables,
        R: Resources;
}
