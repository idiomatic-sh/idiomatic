//! Materialized hierarchy traversal over table readers.
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AxisArguments;
use crate::run::interface::PlanInputs;
use ryo_table::{
    table::schema::Shape, worker_tables::interface::WorkerTablesServicePort as Tables,
};

/// Walk edges without materializing an intermediate graph.
pub(crate) trait AxisServicePort {
    /// Execute an axis kernel over a materialized edge relation reader.
    fn run_filled<S, P>(
        &self,
        args: &AxisArguments,
        shapes: &[Shape],
        source: &S::Reader<'_>,
        domain: &S::Reader<'_>,
        edge_rows: S::Reader<'_>,
        out: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>
    where
        S: Tables,
        P: PlanInputs<S>;
}
