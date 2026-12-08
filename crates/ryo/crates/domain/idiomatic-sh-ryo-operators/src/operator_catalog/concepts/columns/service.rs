//! Resolve authored column names and output schemas without depending on catalog dispatch.
use crate::operator_catalog::concepts::arguments::types::{OutputColumn, Side, StepInputs};
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::steps::types::StepNumber;
use ryo_table::table::service::columns;
use ryo_table::{CellKind, ColumnName, Shape, ShapeColumn};

/// Read the primary input without manufacturing a schema for an unbound call.
pub(crate) fn first<'a>(inputs: &[&'a Shape]) -> Result<&'a Shape, OperatorFault> {
    inputs.first().copied().ok_or(OperatorFault::MissingInput)
}
/// Resolve a named step against its original written input ordering.
pub(crate) fn by_step<'a>(
    steps: &StepInputs,
    shapes: &[&'a Shape],
    step: StepNumber,
) -> Result<&'a Shape, OperatorFault> {
    shapes
        .get(usize::from(position(steps, step)?))
        .copied()
        .ok_or(OperatorFault::MissingInput)
}
/// Look up a column by its spelling, preserving the first duplicate and error payload.
pub(crate) fn named<'a>(
    source: &'a Shape,
    name: &ColumnName,
) -> Result<&'a ShapeColumn, OperatorFault> {
    columns(source)
        .iter()
        .find(|column| &column.name == name)
        .ok_or_else(|| OperatorFault::NoColumnNamed {
            name: name.clone(),
            shape: source.clone(),
        })
}
/// Copy only the names and kinds requested by the projection.
pub(crate) fn pick(
    source: &Shape,
    names: &[ColumnName],
) -> Result<Vec<ShapeColumn>, OperatorFault> {
    names
        .iter()
        .map(|name| named(source, name).cloned())
        .collect()
}
/// Attach a planned column name to its resolved kind.
pub(crate) fn field(name: &ColumnName, kind: CellKind) -> ShapeColumn {
    ShapeColumn {
        name: name.clone(),
        kind,
    }
}
/// Retain input columns in order before adding synthesized columns.
pub(crate) fn append(source: &Shape, extra: impl IntoIterator<Item = ShapeColumn>) -> Shape {
    columns(source)
        .iter()
        .cloned()
        .chain(extra)
        .collect::<Vec<_>>()
        .into()
}
/// Resolve the requested output from exactly the specified side.
pub(crate) fn sided(inputs: &[&Shape], output: &[OutputColumn]) -> Result<Shape, OperatorFault> {
    let [left, right] = inputs else {
        return Err(OperatorFault::MissingInput);
    };
    let selected: Result<Vec<_>, _> = output
        .iter()
        .map(|item| {
            let shape = match item.side {
                Side::Left => left,
                Side::Right => right,
            };
            named(shape, &item.column).map(|column| field(&item.name, column.kind))
        })
        .collect();
    selected.map(Shape::from)
}

/// Find the authored input position of a referenced step.
pub(crate) fn position(
    inputs: &StepInputs,
    step: StepNumber,
) -> Result<SourceOrdinal, OperatorFault> {
    inputs
        .0
        .iter()
        .position(|input| *input == step)
        .map(SourceOrdinal::from)
        .ok_or(OperatorFault::MissingInput)
}
