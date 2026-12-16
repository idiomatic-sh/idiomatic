//! Catalog operations and row dispatch for select.
use crate::compare::types::{
    ExpressionColumn, Function, PlanConstant, PlanExpression, PlanNumber, SourceAlias,
};
use crate::kernels::concepts::select_kernel::interface::SelectKernelServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort;
use crate::kernels::concepts::selection_scan::types::{ScanInputs, SelectSpec};
use crate::operands::types::SelectedColumns;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::columns::service as columns;
use crate::operator_catalog::errors::NoColumnNamedFault;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SelectArguments;
use instrumentation::Instruments as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

/// The input steps read by this call, in written order.
fn inputs(arguments: &SelectArguments) -> StepInputs {
    StepInputs(arguments.sources.iter().map(|source| source.step).collect())
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &SelectArguments, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
    if inputs.len() != arguments.sources.len() {
        return Err(OperatorFault::MissingInput);
    }
    let sources = arguments.sources.iter().zip(inputs);
    let bind_column = |reference: &ExpressionColumn| {
        let mut matched_source = None;
        for (source, shape) in sources.clone() {
            if !matches!(reference.alias, SourceAlias::Unwritten)
                && reference.alias != source.alias
                && !(inputs.len() == 1 && matches!(source.alias, SourceAlias::Unwritten))
            {
                continue;
            }
            matched_source = Some(*shape);
            if let Some(column) = shape
                .as_ref()
                .iter()
                .find(|column| column.name == reference.column)
            {
                return Ok(column.kind);
            }
        }
        if matches!(reference.alias, SourceAlias::Unwritten) {
            return Ok(CellKind::Symbol);
        }
        Err(match matched_source {
            Some(shape) => OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
                name: reference.column.clone(),
                shape: shape.clone(),
            })),
            None => OperatorFault::MissingInput,
        })
    };
    let projection = match &arguments.columns {
        SelectedColumns::All => {
            let mut output = Vec::new();
            for column in inputs.iter().flat_map(AsRef::as_ref) {
                if !output
                    .iter()
                    .any(|prior: &ShapeColumn| prior.name == column.name)
                {
                    output.push(column.clone());
                }
            }
            output
        }
        SelectedColumns::Items(selected) => selected
            .as_ref()
            .iter()
            .map(|item| {
                let kind = match &item.value {
                    PlanExpression::Column(reference) => bind_column(reference)?,
                    PlanExpression::Number(PlanNumber::Whole(_)) => CellKind::Number,
                    PlanExpression::Literal(PlanConstant::Text(_)) => CellKind::Symbol,
                    PlanExpression::Literal(_) | PlanExpression::Number(_) => {
                        return Err(OperatorFault::WrongBinding);
                    }
                    PlanExpression::Call(call) => {
                        match (call.function, call.arguments.as_slice()) {
                            (Function::IntegerSuccessor, _)
                            | (
                                Function::Matches,
                                [_, PlanExpression::Literal(PlanConstant::Text(_))],
                            )
                            | (
                                Function::GlobAny,
                                [
                                    _,
                                    PlanExpression::Literal(PlanConstant::Text(_))
                                    | PlanExpression::List(_),
                                ],
                            ) => CellKind::Flag,
                            _ => CellKind::Symbol,
                        }
                    }
                    PlanExpression::And(_)
                    | PlanExpression::Compare(_)
                    | PlanExpression::In(_)
                    | PlanExpression::List(_)
                    | PlanExpression::Not(_)
                    | PlanExpression::NotIn(_)
                    | PlanExpression::Or(_) => CellKind::Flag,
                };
                Ok(columns::field(&item.name, kind))
            })
            .collect::<Result<_, OperatorFault>>()?,
    };
    Ok(Shape::from(projection))
}

item!(SelectItem, Select, SelectArguments);

impl<'scan, Worker: SelectionScanServicePort<'scan>> SelectKernelServicePort<'scan> for Worker {
    fn select_rows(self, spec: SelectSpec<'_>) -> Result<(), OperatorFault> {
        self.observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                if matches!(self.empty_input(), ScanInputs::Empty(_)) {
                    return Ok(());
                }
                self.scan(spec)
            })
    }
}
