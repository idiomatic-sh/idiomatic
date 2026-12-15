//! Catalog and execution behavior for the words operator.
use crate::operands::types::StepInputs;
use crate::run::concepts::resources::interface::Resources;

use crate::operator_catalog::types::WordsArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &WordsArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::concepts::columns::service::{append, field, first, named};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::{schema::Shape, types::CellKind};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &WordsArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let source = first(shapes)?;
    let _text_column = named(source, &arguments.text)?;
    Ok(append(source, [field(&arguments.word, CellKind::Symbol)]))
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::ObservationServicePort>
    super::super::interface::WordsKernelServicePort for Owner
{
    type Arguments = WordsArguments;
    /// Emit the requested word forms for each text or path in encounter order.
    fn words(
        &self,
        arguments: &WordsArguments,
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
                let id = ordinal(shape, &arguments.text)?;
                let column = input.column(id);
                let kind = input.kind(id);
                let mut text = Vec::new();
                let mut word = String::new();
                for at in row_numbers(input.rows())? {
                    let cell = column.at(at);
                    if u64::from(cell) == u64::MAX {
                        continue;
                    }
                    let bytes = match kind {
                        CellKind::File => resources.path(cell),
                        CellKind::Symbol => ryo_symbols::lookup::types::TextBytes::from(
                            &resources.symbols()
                                [crate::operator_catalog::concepts::columns::service::low_ordinal(
                                    cell,
                                )],
                        ),
                        CellKind::Node | CellKind::Span | CellKind::Number | CellKind::Flag => {
                            continue;
                        }
                    };
                    text.clear();
                    text.extend_from_slice(bytes.into());

                    let mut chars = std::str::from_utf8(&text)
                        .map_err(|_cause| OperatorFault::SourceNotText)?
                        .chars()
                        .peekable();
                    while let Some(current) = chars.next() {
                        if !current.is_alphanumeric() {
                            continue;
                        }
                        word.extend(current.to_lowercase());
                        let next_word = chars.peek().is_none_or(|next| {
                            !next.is_alphanumeric()
                                || (current.is_lowercase() || current.is_ascii_digit())
                                    && next.is_uppercase()
                        });
                        if next_word {
                            let word_id =
                                u64::from(u32::from(resources.intern_word(word.as_bytes().into())))
                                    .into();
                            crate::operator_catalog::concepts::columns::service::with_field(
                                writer,
                                input,
                                &output_columns,
                                at,
                                CellKind::Symbol,
                                word_id,
                            );
                            word.clear();
                        }
                    }
                }
                Ok(())
            })
    }
}

item!(WordsItem, Words, WordsArguments);
