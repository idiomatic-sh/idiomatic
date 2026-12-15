//! Catalog and execution behavior for the prefixes operator.
use crate::operands::types::StepInputs;

use crate::operator_catalog::types::PrefixesArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &PrefixesArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::concepts::columns::service::{append, field, first};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::{schema::Shape, types::CellKind};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &PrefixesArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(append(
        first(shapes)?,
        [field(&arguments.output, CellKind::Symbol)],
    ))
}

use ryo_symbols::intern::interface::InternServicePort as _;
impl<
    Owner: crate::operator_catalog::concepts::observation::interface::ObservationServicePort
        + crate::compare::concepts::select_binding::interface::SelectBindingServicePort,
> super::super::interface::PrefixesKernelServicePort for Owner
{
    type Arguments = PrefixesArguments;
    /// Write each segment prefix in the order it occurs in the spelling.
    fn prefixes(
        &self,
        arguments: &PrefixesArguments,
        input: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
        shape: &Shape,
        symbols: &mut ryo_symbols::intern::types::Dictionary,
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
                let text_column = input.column(ordinal(shape, &arguments.text)?);
                let sep = arguments.separator.as_ref().as_bytes();
                if sep.is_empty() {
                    return Err(OperatorFault::WrongBinding);
                }
                let mut text = Vec::new();

                for at in row_numbers(input.rows())? {
                    let value = text_column.at(at);
                    if u64::from(value) == u64::MAX {
                        continue;
                    }
                    text.clear();
                    text.extend_from_slice(
                        ryo_symbols::lookup::types::TextBytes::from(
                            &symbols
                                [crate::operator_catalog::concepts::columns::service::low_ordinal(
                                    value,
                                )],
                        )
                        .into(),
                    );
                    for prefix in text
                        .windows(sep.len())
                        .enumerate()
                        .filter(|(_, bytes)| *bytes == sep)
                        .filter_map(|(end, _)| text.get(..end))
                        .chain(std::iter::once(text.as_slice()))
                    {
                        let word_id =
                            u64::from(u32::from(self.literals().intern(symbols, prefix.into())))
                                .into();
                        crate::operator_catalog::concepts::columns::service::with_field(
                            writer,
                            input,
                            &output_columns,
                            at,
                            CellKind::Symbol,
                            word_id,
                        );
                    }
                }
                Ok(())
            })
    }
}

item!(PrefixesItem, Prefixes, PrefixesArguments);
