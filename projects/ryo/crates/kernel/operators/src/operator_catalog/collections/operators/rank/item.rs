//! Arguments of the rank operator.
use crate::compare::types::PlanConstant;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::prepare::concepts::steps::types::StepNumber;
use crate::run::concepts::resources::interface::Resources;

/// Input ranking sets and the output rank column.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RankArguments {
    /// Input step furnishing the source rows.
    pub from: StepNumber,
    /// Column to read on this input.
    pub column: ryo_table::ColumnName,
    /// Groups of values in rank order.
    pub sets: PlanConstant,
    /// Name of the resulting column.
    pub output: ryo_table::ColumnName,
}

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &RankArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use super::types::{RankLayers, RankSpelling};
use crate::operator_catalog::concepts::columns::service::{append, field, first, named};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellKind, Shape};
/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(arguments: &RankArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let source = first(shapes)?;
    let _column = named(source, &arguments.column)?;
    Ok(append(source, [field(&arguments.output, CellKind::Number)]))
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::RankKernel for Owner
{
    type Arguments = RankArguments;
    /// Publish rows with a known spelling and append their first matching rank.
    fn rank(
        &self,
        arguments: &RankArguments,
        ranks: &Result<RankLayers, OperatorFault>,
        input: &impl ryo_table::TableColumns,
        shape: &Shape,
        resources: &mut impl Resources,
        writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                use crate::operator_catalog::concepts::columns::service::{
                    all_columns, ordinal, row_numbers,
                };
                use ryo_symbols::Lookup as _;
                use ryo_table::ColumnRead as _;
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
                        CellKind::Symbol => resources.symbols().text(
                            u32::try_from(u64::from(cell))
                                .map_err(|_cause| OperatorFault::ShapeMismatch)?
                                .into(),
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

item!(Rank, RankArguments, |arguments: &RankArguments, _, _| {
    Ok(crate::kernels::concepts::recipe::types::BoundOperation::Ranks(ranks(&arguments.sets)))
});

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
        let rank = ryo_table::CellWord::from(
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
