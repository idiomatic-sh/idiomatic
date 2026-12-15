//! Catalog and execution behavior for the prefixes operator.
use crate::kernels::concepts::unary::interface::UnaryIo;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort as _;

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
impl<'scan, Session> crate::kernels::concepts::prefixes_kernel::interface::PrefixesKernelServicePort
    for Session
where
    Session: crate::kernels::concepts::unary::interface::UnaryServicePort<'scan>,
{
    type Arguments = PrefixesArguments;
    /// Write each segment prefix in the order it occurs in the spelling.
    fn prefixes(
        &mut self,
        arguments: &PrefixesArguments,
        shape: &Shape,
    ) -> Result<(), OperatorFault> {
        use crate::compare::concepts::binding_words::interface::BindingWordsServicePort as _;

        use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
        use crate::run::concepts::resources::interface::Resources as _;
        use instrumentation::Instruments as _;
        use ryo_table::stored_read::interface::StoredReadServicePort as _;
        use ryo_table::table_columns::interface::TableColumnsServicePort as _;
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
                use crate::operator_catalog::concepts::columns::service::{ordinal, row_numbers};

                use ryo_table::column_read::interface::ColumnReadServicePort as _;
                let output_columns = input.all_columns()?;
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
                            u64::from(u32::from(owner.literals().intern(symbols, prefix.into())))
                                .into();
                        writer.append(&input.with_field(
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
