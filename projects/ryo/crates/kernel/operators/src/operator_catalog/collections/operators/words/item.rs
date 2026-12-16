//! Catalog and execution behavior for the words operator.
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::kernels::concepts::unary::interface::{UnaryIo, UnaryServicePort};
use crate::kernels::concepts::words_kernel::interface::WordsKernelServicePort;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::factory as column_access;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::schema::{
    DeclaredFieldIndex, ExtendedFields, NamedField,
};
use crate::operator_catalog::concepts::columns::schema::{InputShapes, LowOrdinal, RowNumbers};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::WordsArguments;
use instrumentation::Instruments as _;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;

/// The input steps read by this call, in written order.
fn inputs(arguments: &WordsArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &WordsArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let source = <&Shape>::try_from(InputShapes(shapes))?;
    let _text_column = <&ShapeColumn>::try_from(NamedField(source, &arguments.text))?;
    Ok(Shape::from(ExtendedFields(
        source,
        [ShapeColumn {
            name: arguments.word.clone(),
            kind: CellKind::Symbol,
        }],
    )))
}

impl<'scan, Session> WordsKernelServicePort for Session
where
    Session: UnaryServicePort<'scan>,
{
    type Arguments = WordsArguments;
    /// Emit the requested word forms for each text or path in encounter order.
    fn words(&mut self, arguments: &WordsArguments, shape: &Shape) -> Result<(), OperatorFault> {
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
                let id = ColumnNumber::try_from(DeclaredFieldIndex(shape, &arguments.text))?;
                let column = input.column(id);
                let kind = input.kind(id);
                let mut text = Vec::new();
                let mut word = String::new();
                for at in RowNumbers::try_from(input.rows())? {
                    let cell = column.at(at);
                    if u64::from(cell) == u64::MAX {
                        continue;
                    }
                    let bytes = match kind {
                        CellKind::File => resources.path(cell),
                        CellKind::Symbol => {
                            TextBytes::from(&resources.symbols()[LowOrdinal::from(cell).0.into()])
                        }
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
                            writer.project_row(access.with_field(
                                &output_columns,
                                at,
                                CellKind::Symbol,
                                word_id,
                            ));
                            word.clear();
                        }
                    }
                }
                Ok(())
            },
        )
    }
}

item!(WordsItem, Words, WordsArguments);
