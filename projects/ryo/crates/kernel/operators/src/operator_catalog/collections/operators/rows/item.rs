//! Catalog and execution behavior for the rows operator.
use super::super::interface::OperatorsItem;
use super::types::RowsWriter;
use crate::kernels::concepts::rows_kernel::interface::RowsKernelServicePort;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::operator_bindings::types::SelectedRecipe;
use crate::operator_catalog::concepts::output_binding::interface::{OutputPolicies, RowsOutput};
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorName, SharedRows};
use instrumentation::Instruments;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

/// A literal table has no upstream relation and obtains its symbols once during binding.
#[derive(Clone, Debug)]
pub(super) struct RowsItem<'a>(pub(super) &'a SharedRows);
impl OperatorsItem for RowsItem<'_> {
    const NAME: OperatorName = OperatorName::Rows;
    fn name(&self) -> OperatorName {
        Self::NAME
    }
    fn inputs(&self) -> StepInputs {
        StepInputs(Vec::new())
    }
    fn shape(&self, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        if !inputs.is_empty() {
            return Err(OperatorFault::ShapeMismatch);
        }
        let rows = self.0.as_ref();
        Ok(rows
            .columns
            .iter()
            .map(|name| ShapeColumn {
                name: name.clone(),
                kind: CellKind::Symbol,
            })
            .collect::<Vec<_>>()
            .into())
    }
    fn prepare(&self, inputs: &[&Shape]) -> Result<SelectedRecipe, OperatorFault> {
        if !inputs.is_empty() {
            return Err(OperatorFault::ShapeMismatch);
        }
        Ok(SelectedRecipe::Rows(self.0.clone()))
    }
}

impl<I: Instruments, B, U> RowsOutput<OutputPolicies<I, B, RowsWriter, U>> for RowsWriter {
    type Writer<'a, Writer>
        = RowsWriter<&'a OutputPolicies<I, B, RowsWriter, U>, &'a mut Writer>
    where
        OutputPolicies<I, B, RowsWriter, U>: 'a,
        Writer: RowWriteServicePort + 'a;
}

impl<I, B, U, Writer> RowsKernelServicePort
    for RowsWriter<&OutputPolicies<I, B, RowsWriter, U>, &mut Writer>
where
    I: Instruments,
    Writer: RowWriteServicePort,
{
    /// Write a bound table of symbol literals.
    fn write_rows(self, rows: &[Box<[TextId]>]) {
        let Self(policies, out) = self;
        let instruments = &policies.observer;
        instruments.measure(concat!(module_path!(), stringify!(::run)).into(), || {
            for row in rows {
                out.project_row(ProjectedRow {
                    kinds: row.iter().map(|_| CellKind::Symbol),
                    values: row.iter().map(|id| u64::from(u32::from(*id)).into()),
                });
            }
        });
    }
}

impl<'a, Worker, Writer> From<(&'a Worker, &'a mut Writer)>
    for RowsWriter<&'a Worker, &'a mut Writer>
{
    fn from((worker, writer): (&'a Worker, &'a mut Writer)) -> Self {
        Self(worker, writer)
    }
}
