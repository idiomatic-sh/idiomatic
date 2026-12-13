//! Arguments of the words operator.
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::cell_ordinal::interface::CellOrdinal as _;
use crate::operator_catalog::concepts::column_field::interface::ColumnField as _;
use crate::operator_catalog::concepts::input_shapes::interface::InputShapes as _;
use crate::operator_catalog::concepts::read_columns::interface::ReadColumns as _;
use crate::operator_catalog::concepts::row_numbers::interface::RowNumbers as _;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::operator_catalog::concepts::write_projection::interface::WriteProjection as _;
use crate::prepare::concepts::steps::types::StepNumber;
use crate::run::concepts::resources::interface::Resources;

/// Input text and the output column for each word.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WordsArguments {
    /// Input step furnishing the source rows.
    pub from: StepNumber,
    /// Column containing the input spelling.
    pub text: ryo_table::ColumnName,
    /// Name of the output word column.
    pub word: ryo_table::ColumnName,
}

/// The input steps read by this call, in written order.
fn inputs(arguments: &WordsArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellKind, Shape};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &WordsArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let source = shapes.primary()?;
    let _text_column = source.named(&arguments.text)?;
    Ok(source.append_fields([arguments.word.field(CellKind::Symbol)]))
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::WordsKernel for Owner
{
    type Arguments = WordsArguments;
    /// Emit the requested word forms for each text or path in encounter order.
    fn words(
        &self,
        arguments: &WordsArguments,
        input: &impl ryo_table::TableColumns,
        shape: &Shape,
        resources: &mut impl Resources,
        writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                use ryo_symbols::{Intern as _, Lookup as _};
                use ryo_table::ColumnRead as _;
                let output_columns = input.all_columns()?;
                let id = shape.ordinal(&arguments.text)?;
                let column = input.column(id);
                let kind = input.kind(id);
                let mut text = Vec::new();
                let mut word = String::new();
                for at in input.rows().row_numbers()? {
                    let cell = column.at(at);
                    if u64::from(cell) == u64::MAX {
                        continue;
                    }
                    let bytes = match kind {
                        CellKind::File => resources.path(cell),
                        CellKind::Symbol => resources.symbols().text(cell.low_ordinal()),
                        CellKind::Node | CellKind::Span | CellKind::Number | CellKind::Flag => {
                            continue;
                        }
                    };
                    text.clear();
                    text.extend_from_slice(bytes.into());
                    let symbols = resources.symbols();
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
                                u64::from(u32::from(symbols.intern(word.as_bytes().into()))).into();
                            writer.with_field(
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

item!(Words, WordsArguments);
