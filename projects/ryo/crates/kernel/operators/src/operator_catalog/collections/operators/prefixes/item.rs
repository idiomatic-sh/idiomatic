//! Catalog and execution behavior for the prefixes operator.
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort as _;
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::kernels::concepts::prefixes_kernel::interface::PrefixesKernelServicePort;
use crate::kernels::concepts::unary::interface::{UnaryIo, UnaryServicePort};
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::factory as column_access;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::schema::{DeclaredFieldIndex, ExtendedFields};
use crate::operator_catalog::concepts::columns::schema::{InputShapes, LowOrdinal, RowNumbers};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::PrefixesArguments;
use instrumentation::Instruments as _;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;

/// The input steps read by this call, in written order.
fn inputs(arguments: &PrefixesArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &PrefixesArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(Shape::from(ExtendedFields(
        <&Shape>::try_from(InputShapes(shapes))?,
        [ShapeColumn {
            name: arguments.output.clone(),
            kind: CellKind::Symbol,
        }],
    )))
}

impl<'scan, Session> PrefixesKernelServicePort for Session
where
    Session: UnaryServicePort<'scan>,
{
    type Arguments = PrefixesArguments;
    /// Write each segment prefix in the order it occurs in the spelling.
    fn prefixes(
        &mut self,
        arguments: &PrefixesArguments,
        shape: &Shape,
    ) -> Result<(), OperatorFault> {
        let owner = self.worker();
        let UnaryIo {
            source: input,
            resources,
            writer,
        } = self.active_io();
        let symbols = resources.symbols();

        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                let access = column_access::new(input);
                let output_columns = access.all_columns()?;
                let text_column = input.column(ColumnNumber::try_from(DeclaredFieldIndex(
                    shape,
                    &arguments.text,
                ))?);
                let sep = arguments.separator.as_ref().as_bytes();
                if sep.is_empty() {
                    return Err(OperatorFault::WrongBinding);
                }
                let mut text = Vec::new();

                for at in RowNumbers::try_from(input.rows())? {
                    let value = text_column.at(at);
                    if u64::from(value) == u64::MAX {
                        continue;
                    }
                    text.clear();
                    text.extend_from_slice(
                        TextBytes::from(&symbols[LowOrdinal::from(value).0.into()]).into(),
                    );
                    for prefix in text
                        .windows(sep.len())
                        .enumerate()
                        .filter(|(_, bytes)| *bytes == sep)
                        .filter_map(|(end, _)| text.get(..end))
                        .chain(std::iter::once(text.as_slice()))
                    {
                        let word_id =
                            u64::from(u32::from(owner.literals().intern(symbols, prefix.into())))
                                .into();
                        writer.project_row(access.with_field(
                            &output_columns,
                            at,
                            CellKind::Symbol,
                            word_id,
                        ));
                    }
                }
                Ok(())
            },
        )
    }
}

item!(PrefixesItem, Prefixes, PrefixesArguments);
