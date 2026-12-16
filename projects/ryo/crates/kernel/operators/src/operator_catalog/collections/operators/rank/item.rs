//! Catalog and execution behavior for the rank operator.
use super::types::{RankLayers, RankSpelling};
use crate::compare::types::PlanConstant;
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::kernels::concepts::rank_kernel::interface::RankKernelServicePort;
use crate::kernels::concepts::unary::interface::{UnaryIo, UnaryServicePort};
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::factory as column_access;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::schema::{
    DeclaredFieldIndex, ExtendedFields, NamedField,
};
use crate::operator_catalog::concepts::columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::RankArguments;
use instrumentation::Instruments as _;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;

/// The input steps read by this call, in written order.
fn inputs(arguments: &RankArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &RankArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let source = <&Shape>::try_from(InputShapes(shapes))?;
    let _column = <&ShapeColumn>::try_from(NamedField(source, &arguments.column))?;
    Ok(Shape::from(ExtendedFields(
        source,
        [ShapeColumn {
            name: arguments.output.clone(),
            kind: CellKind::Number,
        }],
    )))
}

impl<'scan, Session> RankKernelServicePort for Session
where
    Session: UnaryServicePort<'scan>,
{
    type Arguments = RankArguments;
    /// Publish rows with a known spelling and append their first matching rank.
    fn rank(
        &mut self,
        arguments: &RankArguments,
        ranks: &Result<RankLayers, OperatorFault>,
        shape: &Shape,
    ) -> Result<(), OperatorFault> {
        let owner = self.worker();
        let UnaryIo {
            source: input,
            resources,
            writer,
        } = self.active_io();

        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                let access = column_access::new(input);
                let output_columns = access.all_columns()?;
                let id = ColumnNumber::try_from(DeclaredFieldIndex(shape, &arguments.column))?;
                let column = input.column(id);
                let kind = input.kind(id);
                for at in RowNumbers::try_from(input.rows())? {
                    let ranks = ranks.as_ref().map_err(Clone::clone)?;
                    let cell = column.at(at);
                    if u64::from(cell) == u64::MAX {
                        continue;
                    }
                    let bytes = match kind {
                        CellKind::File => resources.path(cell),
                        CellKind::Symbol => TextBytes::from(
                            &resources.symbols()[u32::try_from(u64::from(cell))
                                .map_err(|_cause| OperatorFault::ShapeMismatch)?
                                .into()],
                        ),
                        CellKind::Span | CellKind::Node | CellKind::Number | CellKind::Flag => {
                            continue;
                        }
                    };
                    if let Some(&rank) = ranks.0.get(<&[u8]>::from(bytes)) {
                        writer.project_row(access.with_field(
                            &output_columns,
                            at,
                            CellKind::Number,
                            rank,
                        ));
                    }
                }
                Ok(())
            },
        )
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
        let rank =
            CellWord::from(u64::try_from(index).map_err(|_cause| OperatorFault::WrongBinding)?);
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
