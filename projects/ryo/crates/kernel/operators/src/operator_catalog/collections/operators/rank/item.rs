//! Catalog and execution behavior for the rank operator.
use crate::compare::types::PlanConstant;
use crate::operands::types::StepInputs;
use crate::run::concepts::resources::interface::Resources;

use crate::operator_catalog::types::RankArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &RankArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use super::types::{RankLayers, RankSpelling};
use crate::operator_catalog::concepts::columns::service::{append, field, first, named};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::{schema::Shape, types::CellKind};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &RankArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let source = first(shapes)?;
    let _column = named(source, &arguments.column)?;
    Ok(append(source, [field(&arguments.output, CellKind::Number)]))
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::ObservationServicePort>
    super::super::interface::RankKernelServicePort for Owner
{
    type Arguments = RankArguments;
    /// Publish rows with a known spelling and append their first matching rank.
    fn rank(
        &self,
        arguments: &RankArguments,
        ranks: &Result<RankLayers, OperatorFault>,
        input: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
        shape: &Shape,
        resources: &mut impl Resources,
        writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWriteServicePort,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                use crate::operator_catalog::concepts::columns::service::{
                    all_columns, ordinal, row_numbers,
                };

                use ryo_table::column_read::interface::ColumnReadServicePort as _;
                let output_columns = all_columns(input)?;
                let id = ordinal(shape, &arguments.column)?;
                let column = input.column(id);
                let kind = input.kind(id);
                for at in row_numbers(input.rows())? {
                    let ranks = ranks.as_ref().map_err(Clone::clone)?;
                    let cell = column.at(at);
                    if u64::from(cell) == u64::MAX {
                        continue;
                    }
                    let bytes = match kind {
                        CellKind::File => resources.path(cell),
                        CellKind::Symbol => ryo_symbols::lookup::types::TextBytes::from(
                            &resources.symbols()[u32::try_from(u64::from(cell))
                                .map_err(|_cause| OperatorFault::ShapeMismatch)?
                                .into()],
                        ),
                        CellKind::Span | CellKind::Node | CellKind::Number | CellKind::Flag => {
                            continue;
                        }
                    };
                    if let Some(&rank) = ranks.0.get(<&[u8]>::from(bytes)) {
                        crate::operator_catalog::concepts::columns::service::with_field(
                            writer,
                            input,
                            &output_columns,
                            at,
                            CellKind::Number,
                            rank,
                        );
                    }
                }
                Ok(())
            })
    }
}

item!(
    RankItem,
    Rank,
    RankArguments,
    |arguments: &RankArguments, _| {
        Ok(crate::kernels::concepts::recipe::types::BoundOperation::Ranks(ranks(&arguments.sets)))
    }
);

/// Resolve repeated layer memberships in authored order.
fn ranks(sets: &PlanConstant) -> Result<RankLayers, OperatorFault> {
    let PlanConstant::List(sets) = sets else {
        return Err(if matches!(sets, PlanConstant::Absent) {
            OperatorFault::Unbound
        } else {
            OperatorFault::WrongBinding
        });
    };
    let mut ranks = RankLayers::default();
    for (index, layer) in sets.iter().enumerate() {
        let PlanConstant::List(values) = layer else {
            return Err(OperatorFault::WrongBinding);
        };
        let rank = ryo_table::table::types::CellWord::from(
            u64::try_from(index).map_err(|_cause| OperatorFault::WrongBinding)?,
        );
        for value in values {
            let PlanConstant::Text(text) = value else {
                return Err(OperatorFault::WrongBinding);
            };
            let _first = ranks
                .0
                .entry(RankSpelling(text.as_ref().as_bytes().into()))
                .or_insert(rank);
        }
    }
    Ok(ranks)
}
