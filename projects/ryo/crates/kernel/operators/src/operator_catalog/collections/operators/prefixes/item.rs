//! Arguments of the prefixes operator.
use crate::compare::types::LiteralText;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::prepare::concepts::steps::types::StepNumber;
use crate::run::concepts::resources::interface::Resources;

/// `prefixes`: each input row once for every dotted prefix of a text column: the text itself and each
/// part of it that ends before a separator.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PrefixesArguments {
    /// The rows.
    pub from: StepNumber,
    /// The text column.
    pub text: ryo_table::ColumnName,
    /// The separator.
    pub separator: LiteralText,
    /// The column each prefix is written to.
    pub output: ryo_table::ColumnName,
}

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &PrefixesArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::concepts::columns::service::{append, field, first};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellKind, Shape};
/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(
    arguments: &PrefixesArguments,
    shapes: &[&Shape],
) -> Result<Shape, OperatorFault> {
    Ok(append(
        first(shapes)?,
        [field(&arguments.output, CellKind::Symbol)],
    ))
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::PrefixesKernel for Owner
{
    type Arguments = PrefixesArguments;
    /// Write each segment prefix in the order it occurs in the spelling.
    fn prefixes(
        &self,
        arguments: &PrefixesArguments,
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
                use ryo_symbols::{Intern as _, Lookup as _};
                use ryo_table::ColumnRead as _;
                let output_columns = all_columns(input)?;
                let text_column = input.column(ordinal(shape, &arguments.text)?);
                let sep = arguments.separator.as_ref().as_bytes();
                if sep.is_empty() {
                    return Err(OperatorFault::WrongBinding);
                }
                let mut text = Vec::new();
                let symbols = resources.symbols();
                for at in row_numbers(input.rows())? {
                    let value = text_column.at(at);
                    if u64::from(value) == u64::MAX {
                        continue;
                    }
                    text.clear();
                    text.extend_from_slice(
                        symbols
                            .text(
                                crate::operator_catalog::concepts::columns::service::low_ordinal(
                                    value,
                                ),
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
                        let word_id = u64::from(u32::from(symbols.intern(prefix.into()))).into();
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

item!(Prefixes, PrefixesArguments);
